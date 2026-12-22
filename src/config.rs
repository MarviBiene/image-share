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

    pub fn link(&self, name: &str) -> String {
        format!("{}/{}", self.base.trim_end_matches('/'), name)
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
        let read = |field| {
            ini.string("Upload", field)
                .map(String::from)
                .map_err(|e| e.to_string())
        };
        let cfg = Self {
            destination: read("Server")?,
            directory: read("Directory")?,
            base: read("URL")?,
            quick: ini.boolean("Upload", "Quick").unwrap_or(false),
        };
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&path())
    }
    fn save_to(&self, p: &Path) -> Result<(), String> {
        self.validate()?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(p.parent().unwrap())
            .map_err(|e| e.to_string())?;
        let ini = glib::KeyFile::new();
        ini.set_string("Upload", "Server", &self.destination);
        ini.set_string("Upload", "Directory", &self.directory);
        ini.set_string("Upload", "URL", &self.base);
        ini.set_boolean("Upload", "Quick", self.quick);
        ini.save_to_file(p).map_err(|e| e.to_string())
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
        assert!(!Settings::load_from(&file).unwrap().quick);
        let mut cfg = sample();
        cfg.quick = true;
        cfg.save_to(&file).unwrap();
        assert_eq!(Settings::load_from(&file).unwrap(), cfg);
        fs::remove_dir_all(dir).unwrap();
    }
    fn sample() -> Settings {
        Settings {
            destination: "bilder@192.0.2.10".into(),
            directory: "/web/Meine Bilder".into(),
            base: "https://img.example.org:8443/i/".into(),
            quick: false,
        }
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
