//! Each capture gets a private working directory. Commands never go through a shell.
use crate::config::Settings;
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::PathBuf,
    process::{Command, Stdio},
};

fn random_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

pub struct Shot {
    pub path: PathBuf,
}
impl Drop for Shot {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        if let Some(dir) = self.path.parent() {
            let _ = fs::remove_dir(dir);
        }
    }
}

impl Shot {
    fn new() -> Result<Self, String> {
        let dir = PathBuf::from("/tmp").join(format!("image-share-{}", random_id()?));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            path: dir.join("capture.png"),
        })
    }

    pub fn from_png(bytes: &[u8]) -> Result<Self, String> {
        let shot = Self::new()?;
        fs::write(&shot.path, bytes).map_err(|e| e.to_string())?;
        Ok(shot)
    }

    pub fn capture(fullscreen: bool) -> Result<Option<Self>, String> {
        let shot = Self::new()?;
        let status = Command::new("/usr/bin/spectacle")
            .args([
                "--new-instance",
                "--background",
                "--nonotify",
                if fullscreen {
                    "--fullscreen"
                } else {
                    "--region"
                },
                "--output",
            ])
            .arg(&shot.path)
            .status()
            .map_err(|e| format!("Spectacle konnte nicht starten. {e}"))?;
        if !status.success() || !shot.path.is_file() {
            return Ok(None);
        }
        let mut signature = [0u8; 8];
        File::open(&shot.path)
            .and_then(|mut f| f.read_exact(&mut signature))
            .map_err(|e| e.to_string())?;
        if &signature != b"\x89PNG\r\n\x1a\n" {
            return Err("Spectacle hat kein PNG erzeugt.".into());
        }
        Ok(Some(shot))
    }
}

fn describe_failure(stderr: &[u8]) -> String {
    let msg = String::from_utf8_lossy(stderr);
    if msg.contains("Host key verification failed")
        || msg.contains("HOST IDENTIFICATION HAS CHANGED")
    {
        return "SSH-Hostschlüssel unbekannt oder geändert. Fingerabdruck unabhängig prüfen und den Server zuerst per SFTP bestätigen.".into();
    }
    if msg.contains("Permission denied") {
        return "Zugriff verweigert. Anmeldedaten und Rechte im Zielordner prüfen.".into();
    }
    if msg.contains("No such file") {
        return "Der SFTP-Ordner wurde nicht gefunden. Prüfe den Pfad aus Sicht des SFTP-Benutzers.".into();
    }
    if msg.contains("Could not resolve") {
        return "Servername unbekannt. DNS oder SSH-Alias prüfen.".into();
    }
    "SFTP fehlgeschlagen. Server, Verbindung und Zielordner prüfen.".into()
}

fn run(mut command: Command, batch: &str) -> Result<std::process::Output, String> {
    let mut child = command
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("SFTP konnte nicht starten. {e}"))?;
    let write = child.stdin.take().unwrap().write_all(batch.as_bytes());
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    write.map_err(|e| e.to_string())?;
    Ok(result)
}

fn client(cfg: &Settings) -> Result<Command, String> {
    let mut cmd = Command::new("/usr/bin/sftp");
    // OpenSSH keeps the first value. Pass BatchMode before -b, which also sets it.
    if cfg.password {
        cmd.env("SSH_ASKPASS", "/usr/bin/ksshaskpass")
            .env("SSH_ASKPASS_REQUIRE", "force")
            .args([
                "-oBatchMode=no",
                "-oPreferredAuthentications=password",
                "-oPasswordAuthentication=yes",
                "-oNumberOfPasswordPrompts=1",
                "-oControlPath=none",
            ]);
    } else if let Some(key) = cfg.identity_file()? {
        // Use OpenSSH's own prompt for an encrypted key. No account password
        // fallback or reuse of a session established with a different key.
        cmd.env("SSH_ASKPASS", "/usr/bin/ksshaskpass")
            .env("SSH_ASKPASS_REQUIRE", "force")
            .args([
                "-oBatchMode=no",
                "-oPreferredAuthentications=publickey",
                "-oPubkeyAuthentication=yes",
                "-oIdentitiesOnly=yes",
                "-oControlPath=none",
                "-i",
            ])
            .arg(key);
    } else {
        cmd.arg("-oBatchMode=yes");
    }
    if let Some(port) = cfg.port {
        cmd.arg("-P").arg(port.to_string());
    }
    cmd.args([
        "-oStrictHostKeyChecking=yes",
        "-oConnectTimeout=12",
        "-oServerAliveInterval=10",
        "-oServerAliveCountMax=2",
        "-oClearAllForwardings=yes",
        "-b",
        "-",
        &cfg.destination,
    ]);
    Ok(cmd)
}

fn transfer_commands(
    cfg: &Settings,
    shot: &Shot,
    name: &str,
    probe: bool,
) -> Result<String, String> {
    cfg.validate()?;
    // The local parent directory is private. The remote umask still applies.
    fs::set_permissions(&shot.path, fs::Permissions::from_mode(0o644))
        .map_err(|e| e.to_string())?;
    let prefix = if probe { "-" } else { "" };
    Ok(format!(
        "@cd \"{}\"\n{prefix}put \"{}\" .{name}.part\n{prefix}rename .{name}.part {name}\n",
        cfg.directory,
        shot.path.display()
    ))
}

fn send(cfg: &Settings, shot: &Shot, cmd: Command) -> Result<String, String> {
    let name = format!("{}.png", random_id()?);
    let input = transfer_commands(cfg, shot, &name, false)?;
    let result = run(cmd, &input)?;
    if !result.status.success() {
        return Err(describe_failure(&result.stderr));
    }
    Ok(name)
}

// One SFTP session, including cleanup. Only the probe's two randomly generated
// names are ever removed. There is no dependency on shell access to the server.
fn probe(cfg: &Settings, cmd: Command) -> Result<(), String> {
    let token = random_id()?;
    let name = format!("image-share-test-{token}.png");
    let surface =
        cairo::ImageSurface::create(cairo::Format::Rgb24, 2, 2).map_err(|e| e.to_string())?;
    let context = cairo::Context::new(&surface).map_err(|e| e.to_string())?;
    let rgb = u32::from_str_radix(&token[..6], 16).map_err(|e| e.to_string())?;
    context.set_source_rgb(
        (rgb >> 16) as f64 / 255.,
        ((rgb >> 8) & 255) as f64 / 255.,
        (rgb & 255) as f64 / 255.,
    );
    context.paint().map_err(|e| e.to_string())?;
    let mut png = Vec::new();
    surface.write_to_png(&mut png).map_err(|e| e.to_string())?;
    let source = Shot::from_png(&png)?;
    let copy = Shot::new()?;
    // Keep 'cd' mandatory. Continue on other errors to remove partial files.
    // The final rm is mandatory. A successful rename leaves no .part to remove.
    let mut input = transfer_commands(cfg, &source, &name, true)?;
    input.push_str(&format!(
        "-get {name} \"{}\"\n-rm .{name}.part\nrm {name}\n",
        copy.path.display()
    ));
    let output = run(cmd, &input)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let matches = fs::read(&copy.path).is_ok_and(|bytes| bytes == png);
    let write_error = stderr
        .lines()
        .any(|line| line.starts_with("dest open ") || line.starts_with("write remote "));
    if !output.status.success() {
        if !stdout.contains("-put ") {
            return Err(describe_failure(&output.stderr));
        }
        let step = if matches {
            "Löschen"
        } else if write_error {
            "Schreiben"
        } else if stderr.contains("remote rename") {
            "Umbenennen"
        } else {
            "Dateiübertragung oder Löschen"
        };
        return Err(format!("{step} fehlgeschlagen. Prüfe die Rechte und mögliche Testreste im Zielordner ({name} oder .{name}.part)."));
    }
    // The final rm can succeed even if the server created a zero-byte file
    // and refused the actual write. Check both the diagnostics and the bytes.
    if write_error {
        return Err("Schreiben fehlgeschlagen. Testdatei gelöscht. Bitte Schreibrechte und freien Speicher prüfen.".into());
    }
    if !matches {
        return Err("Zurücklesen oder Inhaltsvergleich fehlgeschlagen. Testdatei gelöscht. Lese- und Schreibrechte prüfen.".into());
    }
    Ok(())
}

pub fn test_connection(cfg: &Settings) -> Result<(), String> {
    probe(cfg, client(cfg)?)
}
pub fn upload(cfg: &Settings, shot: &Shot) -> Result<String, String> {
    send(cfg, shot, client(cfg)?)
}

pub fn valid_name(name: &str) -> bool {
    name.strip_suffix(".png").is_some_and(|id| {
        id.len() == 32
            && id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

pub fn remove(cfg: &Settings, name: &str) -> Result<(), String> {
    remove_with(cfg, name, client(cfg)?)
}

fn remove_with(cfg: &Settings, name: &str, cmd: Command) -> Result<(), String> {
    cfg.validate()?;
    if !valid_name(name) {
        return Err("Ungültiger Image-Share-Dateiname.".into());
    }
    // Both steps are mandatory. Never run rm if the directory change failed.
    let result = run(cmd, &format!("@cd \"{}\"\nrm {name}\n", cfg.directory))?;
    if result.status.success() {
        return Ok(());
    }
    if String::from_utf8_lossy(&result.stderr).contains("No such file") {
        return Err("Datei oder Ordner auf dem Server nicht gefunden.".into());
    }
    Err(describe_failure(&result.stderr))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_unique_and_deleted() {
        let a = Shot::new().unwrap();
        let b = Shot::new().unwrap();
        assert_ne!(a.path, b.path);
        let dir = a.path.parent().unwrap().to_owned();
        assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        fs::write(&a.path, b"private").unwrap();
        drop(a);
        assert!(!dir.exists());
    }
    #[test]
    fn password_dialog() {
        let cmd = client(&Settings {
            password: true,
            port: Some(2222),
            ..Default::default()
        })
        .unwrap();
        let args = cmd
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(args[0], "-oBatchMode=no");
        assert!(args.contains(&"-oStrictHostKeyChecking=yes"));
        assert!(args.contains(&"-oPreferredAuthentications=password"));
        assert!(args.contains(&"2222"));
        assert!(cmd.get_envs().any(|(key, value)| key == "SSH_ASKPASS"
            && value == Some(std::ffi::OsStr::new("/usr/bin/ksshaskpass"))));
    }
    #[test]
    fn explicit_identity_keeps_path_as_one_argument() {
        let dir = Shot::new().unwrap();
        let file = dir.path.with_file_name("Mein Schlüssel");
        fs::write(&file, b"placeholder").unwrap();
        let mut cfg = Settings {
            identity: file.to_string_lossy().to_string(),
            ..Settings::default()
        };
        let cmd = client(&cfg).unwrap();
        let args = cmd
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect::<Vec<_>>();
        assert!(args.windows(2).any(|s| s == ["-i", cfg.identity.as_str()]));
        for opt in [
            "-oIdentitiesOnly=yes",
            "-oStrictHostKeyChecking=yes",
            "-oPreferredAuthentications=publickey",
            "-oControlPath=none",
        ] {
            assert!(args.contains(&opt));
        }
        cfg.password = true;
        assert!(!client(&cfg).unwrap().get_args().any(|a| a == "-i"));
        fs::remove_file(file).unwrap();
        cfg.password = false;
        assert!(client(&cfg).is_err());
    }
    #[test]
    fn strict_ssh() {
        let args = client(&Settings::default())
            .unwrap()
            .get_args()
            .map(|s| s.to_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert!(args.contains(&"-oStrictHostKeyChecking=yes".to_owned()));
        assert!(args.contains(&"-oBatchMode=yes".to_owned()));
    }
    #[test]
    #[ignore = "requires Debian openssh-sftp-server"]
    fn probe_reports_denied_operations_and_preserves_existing_files() {
        let dir = Shot::new().unwrap();
        let remote = dir.path.parent().unwrap();
        fs::write(&dir.path, b"existing").unwrap();
        let cfg = Settings {
            destination: "localhost".into(),
            directory: remote.display().to_string(),
            base: "https://img.example.org".into(),
            ..Default::default()
        };
        for (denied, expected) in [
            ("open", "Schreiben"),
            ("write", "Schreiben"),
            ("rename,posix-rename", "Umbenennen"),
            ("read", "Zurücklesen"),
            ("remove", "Löschen"),
        ] {
            let mut cmd = Command::new("/usr/bin/sftp");
            cmd.arg("-D")
                .arg(format!("/usr/lib/openssh/sftp-server -P {denied}"))
                .args(["-b", "-", "localhost"]);
            let message = probe(&cfg, cmd).unwrap_err();
            assert!(message.contains(expected), "{denied}: {message}");
            assert_eq!(fs::read(&dir.path).unwrap(), b"existing");
            let leftovers = fs::read_dir(remote)
                .unwrap()
                .map(|f| f.unwrap().path())
                .filter(|p| p != &dir.path)
                .collect::<Vec<_>>();
            if denied == "remove" {
                assert_eq!(leftovers.len(), 1);
                let name = leftovers[0].file_name().unwrap().to_str().unwrap();
                assert!(name.starts_with("image-share-test-") && message.contains(name));
                fs::remove_file(&leftovers[0]).unwrap();
            } else {
                assert!(leftovers.is_empty(), "{denied}: {leftovers:?}");
            }
        }
    }

    #[test]
    #[ignore = "requires Debian openssh-sftp-server"]
    fn local_sftp() {
        fn direct() -> Command {
            let mut cmd = Command::new("/usr/bin/sftp");
            cmd.args(["-D", "/usr/lib/openssh/sftp-server", "-b", "-", "localhost"]);
            cmd
        }
        let shot = Shot::new().unwrap();
        use crate::editor::{Document, Tool};
        let source = cairo::ImageSurface::create(cairo::Format::ARgb32, 24, 16).unwrap();
        let context = cairo::Context::new(&source).unwrap();
        context.set_source_rgb(1., 1., 1.);
        context.paint().unwrap();
        source
            .write_to_png(&mut File::create(&shot.path).unwrap())
            .unwrap();
        let mut doc = Document::open(shot.path.clone()).unwrap();
        doc.begin(doc.size(), (0., 0.), Tool::Black, (0., 0., 0.), 1.);
        doc.update(doc.size(), (10., 10.), true);
        let png = doc.save().unwrap();
        let edited = Shot::from_png(&png).unwrap();
        let remote = shot.path.parent().unwrap().join("remote dir");
        fs::create_dir(&remote).unwrap();
        let cfg = Settings {
            destination: "localhost".into(),
            directory: remote.display().to_string(),
            base: "https://img.example.org/i".into(),
            ..Default::default()
        };
        probe(&cfg, direct()).unwrap();
        assert_eq!(fs::read_dir(&remote).unwrap().count(), 0);
        let url = cfg.link(&send(&cfg, &edited, direct()).unwrap());
        let name = url.strip_prefix("https://img.example.org/i/").unwrap();
        assert_eq!(name.strip_suffix(".png").unwrap().len(), 32);
        let received = fs::read(remote.join(name)).unwrap();
        assert_eq!(received, png);
        let image = cairo::ImageSurface::create_from_png(&mut received.as_slice()).unwrap();
        image
            .with_data(|bytes| {
                assert_eq!(
                    u32::from_ne_bytes(bytes[..4].try_into().unwrap()),
                    0xff000000
                );
                assert_eq!(
                    u32::from_ne_bytes(bytes[60..64].try_into().unwrap()),
                    0xffffffff
                );
            })
            .unwrap();
        assert_eq!(fs::read_dir(&remote).unwrap().count(), 1);
        let other = remote.join("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.png");
        fs::write(&other, b"keep").unwrap();
        let mut denied = Command::new("/usr/bin/sftp");
        denied.args([
            "-D",
            "/usr/lib/openssh/sftp-server -P remove",
            "-b",
            "-",
            "localhost",
        ]);
        assert!(remove_with(&cfg, name, denied).is_err());
        assert_eq!(fs::read(remote.join(name)).unwrap(), png);
        assert!(remove_with(&cfg, "*.png", direct()).is_err());
        remove_with(&cfg, name, direct()).unwrap();
        assert!(!remote.join(name).exists());
        assert!(remove_with(&cfg, name, direct()).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"keep");
        fs::remove_file(other).unwrap();
        fs::remove_dir(remote).unwrap();
        assert!(send(&cfg, &shot, direct()).is_err());
    }
}
