use gtk::glib;
use std::{
    fs,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub destination: String,
    pub directory: String,
    pub base: String,
    pub quick: bool,
    pub password: bool,
    /// Optional local path only. Key material is handled by OpenSSH.
    pub identity: String,
    pub port: Option<u16>,
}

fn path() -> PathBuf {
    glib::user_config_dir().join("image-share/settings.ini")
}

fn simple(s: &str, extra: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || extra.as_bytes().contains(&b))
}

fn hostname(s: &str) -> bool {
    s.len() <= 253
        && s.split('.').all(|part| {
            part.len() <= 63 && simple(part, "-_") && !part.starts_with('-') && !part.ends_with('-')
        })
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if self.port == Some(0) {
            return Err("Port muss zwischen 1 und 65535 liegen.".into());
        }
        let host = match self.destination.split_once('@') {
            Some((user, host)) if simple(user, "-_.") && !user.starts_with('-') => host,
            None => &self.destination,
            _ => return Err("Bitte Benutzer und Server als benutzer@server eintragen.".into()),
        };
        if !hostname(host) {
            return Err("Bitte einen SSH-Alias oder benutzer@server ohne Port angeben.".into());
        }
        let dir = &self.directory;
        if !simple(dir, "/._- ") || dir.split('/').any(|p| p == "..") {
            return Err(
                "Ordner prüfen. Erlaubt sind Buchstaben (ASCII), Zahlen, Leerzeichen und / . _ -"
                    .into(),
            );
        }
        let bad_url = "Eine HTTPS-Adresse ohne Zugangsdaten, Parameter oder Platzhalter eintragen.";
        let rest = self.base.strip_prefix("https://").ok_or(bad_url)?;
        let (server, path) = rest.split_once('/').unwrap_or((rest, ""));
        let host = if let Some((host, port)) = server.split_once(':') {
            if port.parse::<u16>().unwrap_or(0) == 0 || !port.bytes().all(|b| b.is_ascii_digit()) {
                return Err(bad_url.into());
            }
            host
        } else {
            server
        };
        if !hostname(host)
            || host.contains('_')
            || (!path.is_empty() && !simple(path, "/._-~"))
            || path.split('/').any(|p| p == "." || p == "..")
        {
            return Err(bad_url.into());
        }
        Ok(())
    }

    // Check availability at use time, so a detached drive never prevents
    // opening the settings dialog or using a different profile.
    pub fn identity_file(&self) -> Result<Option<PathBuf>, String> {
        if self.password || self.identity.is_empty() {
            return Ok(None);
        }
        let path = resolve_identity(&self.identity)?;
        if !path.is_file() {
            return Err("Die gewählte Schlüsseldatei fehlt oder ist nicht zugänglich. Bitte erneut auswählen.".into());
        }
        Ok(Some(path))
    }
    pub fn link(&self, name: &str) -> String {
        format!("{}/{}", self.base.trim_end_matches('/'), name)
    }
}

pub fn resolve_identity(value: &str) -> Result<PathBuf, String> {
    if value.chars().any(char::is_control) || value.contains('%') || value.contains("${") {
        return Err("Der Schlüsselpfad enthält unzulässige Zeichen.".into());
    }
    let path = if let Some(rest) = value.strip_prefix("~/") {
        glib::home_dir().join(rest)
    } else {
        PathBuf::from(value)
    };
    if !path.is_absolute() {
        return Err("Bitte einen absoluten Schlüsselpfad oder ~/… angeben.".into());
    }
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("pub"))
    {
        return Err("Bitte den privaten Schlüssel auswählen. Die Datei mit .pub ist der öffentliche Schlüssel.".into());
    }
    Ok(path)
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Profiles {
    pub services: Vec<Settings>,
    pub active: Option<usize>,
}
impl Profiles {
    pub fn selected(&self) -> Option<&Settings> {
        self.active.and_then(|i| self.services.get(i))
    }
    pub fn load() -> Result<Self, String> {
        Self::load_from(&path())
    }
    fn load_from(p: &Path) -> Result<Self, String> {
        let ini = glib::KeyFile::new();
        if !p.try_exists().map_err(|e| e.to_string())? {
            return Ok(Self::default());
        }
        ini.load_from_file(p, glib::KeyFileFlags::NONE)
            .map_err(|e| e.to_string())?;
        let legacy = ini.has_group("Upload");
        let mut services = Vec::new();
        let count = if legacy {
            1
        } else {
            ini.integer("General", "Count").map_err(|e| e.to_string())?
        };
        for id in 0..count {
            let group = if legacy {
                "Upload".into()
            } else {
                format!("SFTP{id}")
            };
            let read = |field| {
                ini.string(&group, field)
                    .map(String::from)
                    .map_err(|e| e.to_string())
            };
            let cfg = Settings {
                destination: read("Server")?,
                directory: read("Directory")?,
                base: read("URL")?,
                quick: ini.boolean(&group, "Quick").unwrap_or(false),
                identity: read("IdentityFile").unwrap_or_default(),
                password: ini.boolean(&group, "PasswordPrompt").unwrap_or(false),
                port: if legacy {
                    None
                } else {
                    parse_port(&read("Port")?)?
                },
            };
            cfg.validate()?;
            services.push(cfg);
        }
        let active = if legacy {
            Some(0)
        } else {
            ini.integer("General", "Active")
                .ok()
                .and_then(|i| usize::try_from(i).ok())
                .filter(|i| *i < services.len())
        };
        Ok(Self { services, active })
    }
    pub fn save(&self) -> Result<(), String> {
        self.save_to(&path())
    }
    fn save_to(&self, p: &Path) -> Result<(), String> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(p.parent().unwrap())
            .map_err(|e| e.to_string())?;
        let ini = glib::KeyFile::new();
        ini.set_integer("General", "Count", self.services.len() as i32);
        ini.set_integer(
            "General",
            "Active",
            self.active.map(|i| i as i32).unwrap_or(-1),
        );
        for (i, cfg) in self.services.iter().enumerate() {
            cfg.validate()?;
            let group = format!("SFTP{i}");
            ini.set_string(&group, "Server", &cfg.destination);
            ini.set_string(&group, "Directory", &cfg.directory);
            ini.set_string(&group, "URL", &cfg.base);
            ini.set_string(
                &group,
                "Port",
                &cfg.port.map(|p| p.to_string()).unwrap_or_default(),
            );
            if !cfg.password && !cfg.identity.is_empty() {
                ini.set_string(&group, "IdentityFile", &cfg.identity);
            }
            ini.set_boolean(&group, "PasswordPrompt", cfg.password);
            ini.set_boolean(&group, "Quick", cfg.quick);
        }
        ini.save_to_file(p).map_err(|e| e.to_string())
    }
}
pub fn parse_port(s: &str) -> Result<Option<u16>, String> {
    match s.trim() {
        "" => Ok(None),
        p => p
            .parse::<u16>()
            .ok()
            .filter(|n| *n != 0)
            .map(Some)
            .ok_or("Ungültiger Port. Erlaubt sind 1 bis 65535.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_round_trip() {
        let dir = std::env::temp_dir().join(glib::uuid_string_random().as_str());
        fs::create_dir(&dir).unwrap();
        let file = dir.join("settings.ini");
        assert!(Profiles::load_from(&file).unwrap().selected().is_none());
        let mut cfg = sample();
        cfg.quick = true;
        cfg.password = true;
        cfg.port = Some(2222);
        let mut old = sample();
        old.identity = "~/.ssh/Mein Schlüssel".to_string();
        let mut cfg = Profiles {
            services: vec![old, cfg],
            active: Some(1),
        };
        cfg.save_to(&file).unwrap();
        assert_eq!(Profiles::load_from(&file).unwrap(), cfg);
        cfg.active = None;
        cfg.save_to(&file).unwrap();
        assert_eq!(Profiles::load_from(&file).unwrap(), cfg);
        fs::write(
            &file,
            "[Upload]\nServer=images\nDirectory=/web\nURL=https://example.org\nQuick=true\n",
        )
        .unwrap();
        let legacy = Profiles::load_from(&file).unwrap();
        assert!(legacy.selected().unwrap().quick);
        assert!(!legacy.selected().unwrap().password);
        fs::remove_dir_all(dir).unwrap();
    }
    fn sample() -> Settings {
        Settings {
            destination: "bilder@192.0.2.10".into(),
            directory: "/web/Meine Bilder".into(),
            base: "https://img.example.org:8443/i/".into(),
            ..Default::default()
        }
    }
    #[test]
    fn key_paths() {
        assert_eq!(
            resolve_identity("~/.ssh/Mein Schlüssel").unwrap(),
            glib::home_dir().join(".ssh/Mein Schlüssel")
        );
        for bad in [
            "id_rsa",
            "/tmp/id.pub",
            "/tmp/id.PUB",
            "/tmp/id\nfoo",
            "/tmp/%h",
        ] {
            assert!(resolve_identity(bad).is_err());
        }
        let mut cfg = sample();
        assert_eq!(cfg.identity_file().unwrap(), None);
        cfg.identity = "/missing-key-for-image-share-test".into();
        assert!(cfg.identity_file().is_err());
        cfg.password = true;
        assert_eq!(cfg.identity_file().unwrap(), None);
    }
    #[test]
    fn paths_and_urls() {
        let mut cfg = sample();
        assert!(cfg.validate().is_ok());
        assert_eq!(cfg.link("a.png"), "https://img.example.org:8443/i/a.png");
        cfg.destination = "bilder-server".into();
        cfg.directory = ".".into();
        assert!(cfg.validate().is_ok());
    }
    #[test]
    fn reject_bad_input() {
        let mut cfg = sample();
        for host in [
            "-V",
            "bad host",
            "user@-host",
            "user@site:22",
            "foo@bar@baz",
            "",
        ] {
            cfg.destination = host.into();
            assert!(cfg.validate().is_err(), "{host}");
        }
        let mut cfg = sample();
        for dir in ["../folder", "a\nquit", "x\"y", "x\\y", ""] {
            cfg.directory = dir.into();
            assert!(cfg.validate().is_err());
        }
        let mut cfg = sample();
        for url in [
            "http://a",
            "https://",
            "https://x?y",
            "https://a@b",
            "https://bad:65536",
            "https://a/b/../c",
            "https://a\nb",
        ] {
            cfg.base = url.into();
            assert!(cfg.validate().is_err(), "{url}");
        }
    }
}
