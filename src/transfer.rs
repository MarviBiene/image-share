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

    pub fn capture() -> Result<Option<Self>, String> {
        let shot = Self::new()?;
        let status = Command::new("/usr/bin/spectacle")
            .args([
                "--new-instance",
                "--background",
                "--nonotify",
                "--region",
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
        return "Zugriff verweigert. SSH-Schlüssel, SSH-Agent und Rechte im Zielordner prüfen."
            .into();
    }
    if msg.contains("No such file") {
        return "Der SFTP-Ordner wurde nicht gefunden. Prüfe den Pfad aus Sicht des SFTP-Benutzers.".into();
    }
    if msg.contains("Could not resolve") {
        return "Servername unbekannt. DNS oder SSH-Alias prüfen.".into();
    }
    "SFTP fehlgeschlagen. Server, Verbindung und Zielordner prüfen.".into()
}

fn run(mut command: Command, batch: &str) -> Result<(), String> {
    let mut child = command
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("SFTP konnte nicht starten. {e}"))?;
    let write = child.stdin.take().unwrap().write_all(batch.as_bytes());
    let result = child.wait_with_output().map_err(|e| e.to_string())?;
    if !result.status.success() {
        return Err(describe_failure(&result.stderr));
    }
    write.map_err(|e| e.to_string())
}

fn client(cfg: &Settings) -> Command {
    let mut cmd = Command::new("/usr/bin/sftp");
    cmd.args([
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oConnectTimeout=12",
        "-oServerAliveInterval=10",
        "-oServerAliveCountMax=2",
        "-oClearAllForwardings=yes",
        "-b",
        "-",
        &cfg.destination,
    ]);
    cmd
}

fn batch(cfg: &Settings, shot: Option<&Shot>, cmd: Command) -> Result<Option<String>, String> {
    cfg.validate()?;
    let mut input = format!("@cd \"{}\"\n", cfg.directory);
    let link = if let Some(shot) = shot {
        // Only the owner can traverse the directory. The web server may need read access
        // to the uploaded file. The remote umask still applies.
        fs::set_permissions(&shot.path, fs::Permissions::from_mode(0o644))
            .map_err(|e| e.to_string())?;
        let name = format!("{}.png", random_id()?);
        input.push_str(&format!(
            "@put \"{}\" .{name}.part\n@rename .{name}.part {name}\n",
            shot.path.display()
        ));
        Some(cfg.link(&name))
    } else {
        None
    };
    run(cmd, &input)?;
    Ok(link)
}
pub fn test_connection(cfg: &Settings) -> Result<(), String> {
    batch(cfg, None, client(cfg)).map(|_| ())
}
pub fn upload(cfg: &Settings, shot: &Shot) -> Result<String, String> {
    batch(cfg, Some(shot), client(cfg))?.ok_or_else(|| "Keine Aufnahme verfügbar.".into())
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
    fn strict_ssh() {
        let args = client(&Settings::default())
            .get_args()
            .map(|s| s.to_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        assert!(args.contains(&"-oStrictHostKeyChecking=yes".to_owned()));
        assert!(args.contains(&"-oBatchMode=yes".to_owned()));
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
        fs::write(&shot.path, b"local test").unwrap();
        let remote = shot.path.parent().unwrap().join("remote dir");
        fs::create_dir(&remote).unwrap();
        let cfg = Settings {
            destination: "localhost".into(),
            directory: remote.display().to_string(),
            base: "https://img.example.org/i".into(),
            quick: false,
        };
        assert_eq!(batch(&cfg, None, direct()).unwrap(), None);
        assert_eq!(fs::read_dir(&remote).unwrap().count(), 0);
        let url = batch(&cfg, Some(&shot), direct()).unwrap().unwrap();
        let name = url.strip_prefix("https://img.example.org/i/").unwrap();
        assert_eq!(name.strip_suffix(".png").unwrap().len(), 32);
        assert_eq!(fs::read(remote.join(name)).unwrap(), b"local test");
        assert_eq!(fs::read_dir(&remote).unwrap().count(), 1);
        fs::remove_file(remote.join(name)).unwrap();
        fs::remove_dir(remote).unwrap();
        assert!(batch(&cfg, Some(&shot), direct()).is_err());
    }
}
