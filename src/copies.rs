//! Per-upload receipts contain only the original target and local path.
//! Always obtain authentication options from a matching saved profile.
use crate::policy::{Deadline, Policy};
use crate::{
    config::{parse_port, Profiles, Settings},
    editor, transfer,
};
use gtk::{gio, glib, prelude::*};
use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
};

fn root() -> PathBuf {
    glib::user_data_dir().join("image-share/uploads")
}

#[derive(Clone, Debug)]
pub struct Remote {
    name: String,
    target: Settings,
    uploaded: Option<i64>,
    deadline: Option<Deadline>,
}
impl Remote {
    fn new(cfg: &Settings, name: &str, uploaded: Option<i64>) -> Result<Self, String> {
        cfg.validate()?;
        if !transfer::valid_name(name) {
            return Err("Ungültiger Dateiname im Upload-Verlauf.".into());
        }
        let target = Settings {
            destination: cfg.destination.clone(),
            port: cfg.port,
            directory: cfg.directory.clone(),
            base: cfg.base.trim_end_matches('/').into(),
            ..Default::default()
        };
        Ok(Self {
            name: name.into(),
            target,
            uploaded,
            deadline: None,
        })
    }
    pub fn url(&self) -> String {
        self.target.link(&self.name)
    }
    pub fn label(&self) -> String {
        let date = self
            .uploaded
            .and_then(|t| glib::DateTime::from_unix_local(t).ok())
            .and_then(|d| d.format("%d.%m.%Y um %H:%M:%S").ok());
        date.map_or_else(|| "Serverkopie".into(), |d| format!("Serverkopie vom {d}"))
    }
    pub fn deadline_time(&self, policy: &Policy) -> Option<i64> {
        self.deadline
            .as_ref()
            .filter(|d| policy.applies(d))
            .map(|d| d.time)
    }
    pub fn expires(&self, policy: &Policy) -> Option<String> {
        let time = glib::DateTime::from_unix_local(self.deadline_time(policy)?)
            .ok()?
            .format("%d.%m.%Y um %H:%M")
            .ok()?;
        Some(format!("Löschung geplant für {time}"))
    }
    pub fn location(&self) -> String {
        let t = &self.target;
        let port = t.port.map(|p| format!(":{p}")).unwrap_or_default();
        format!("{}{}  ·  {}", t.destination, port, t.directory)
    }
    fn matches(&self, cfg: &Settings) -> bool {
        self.target.destination == cfg.destination
            && self.target.port == cfg.port
            && self.target.directory == cfg.directory
            && self.target.base == cfg.base.trim_end_matches('/')
    }
    fn service<'a>(&self, p: &'a Profiles) -> Result<&'a Settings, String> {
        p.selected()
            .filter(|s| self.matches(s))
            .or_else(|| p.services.iter().find(|s| self.matches(s)))
            .ok_or_else(|| {
                format!(
                    "Passenden Upload-Dienst wieder einrichten. {}",
                    self.location()
                )
            })
    }
    fn file(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.ini", self.name))
    }
    fn save(&self, dir: &Path, path: &Path) -> Result<(), String> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| e.to_string())?;
        let ini = glib::KeyFile::new();
        if let Some(d) = &self.deadline {
            ini.set_int64("Upload", "Expires", d.time);
            ini.set_string("Upload", "Generation", &d.generation);
        }
        ini.set_int64("Upload", "Time", self.uploaded.ok_or("Zeitpunkt fehlt.")?);
        let port = self.target.port.map(|p| p.to_string()).unwrap_or_default();
        for (k, v) in [
            (
                "Local",
                path.to_str()
                    .ok_or("Dateipfad nicht als UTF-8 darstellbar.")?,
            ),
            ("Server", &self.target.destination),
            ("Port", &port),
            ("Directory", &self.target.directory),
            ("URL", &self.target.base),
        ] {
            ini.set_string("Upload", k, v);
        }
        editor::persist(&self.file(dir), ini.to_data().as_bytes(), false)
    }
    fn read(path: &Path) -> Result<(PathBuf, Self), String> {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("Ungültiger Eintrag.")?;
        let ini = glib::KeyFile::new();
        ini.load_from_file(path, glib::KeyFileFlags::NONE)
            .map_err(|e| e.to_string())?;
        let read = |field| {
            ini.string("Upload", field)
                .map(String::from)
                .map_err(|e| e.to_string())
        };
        let target = Settings {
            destination: read("Server")?,
            directory: read("Directory")?,
            base: read("URL")?,
            port: parse_port(&read("Port")?)?,
            ..Default::default()
        };
        let local = PathBuf::from(read("Local")?);
        let stamp = ini.int64("Upload", "Time").map_err(|e| e.to_string())?;
        if !local.is_absolute() || local.file_stem().is_none() {
            return Err("Ungültiger Dateipfad.".into());
        }
        let mut r = Self::new(&target, name, Some(stamp))?;
        if let (Ok(time), Ok(generation)) = (
            ini.int64("Upload", "Expires"),
            ini.string("Upload", "Generation"),
        ) {
            if time > stamp && stamp > 0 {
                r.deadline = Some(Deadline {
                    time,
                    generation: generation.into(),
                });
            }
        }
        Ok((local, r))
    }
}
pub fn remember(local: &Path, cfg: &Settings, name: &str) -> Result<(), String> {
    let now = glib::real_time() / 1_000_000;
    let mut r = Remote::new(cfg, name, Some(now))?;
    let policy = Policy::load();
    if let Ok(p) = &policy {
        r.deadline = p.deadline(now);
    }
    r.save(&root(), local)?;
    policy.map(|_| ())
}

// Only independently enumerated files from the screenshot folder may be
// trashed. A receipt alone never authorizes a local file operation.
#[derive(Clone, Debug, PartialEq)]
pub struct Local {
    pub path: PathBuf,
    stamp: (u64, u64, i64, i64),
}
impl Local {
    fn scan(path: PathBuf) -> Option<Self> {
        let m = fs::symlink_metadata(&path).ok()?;
        m.is_file().then(|| Self {
            path,
            stamp: (m.dev(), m.ino(), m.ctime(), m.ctime_nsec()),
        })
    }
    fn check(&self) -> Result<(), String> {
        if Self::scan(self.path.clone()).as_ref() != Some(self) {
            return Err(
                "Lokale Datei wurde geändert oder verschoben. Bitte den Verlauf neu öffnen.".into(),
            );
        }
        Ok(())
    }
    fn trash(&self) -> Result<(), String> {
        self.check()?;
        gio::File::for_path(&self.path)
            .trash(None::<&gio::Cancellable>)
            .map_err(|e| format!("Verschieben in den Papierkorb fehlgeschlagen. {e}"))
    }
}
#[derive(Clone, Default)]
pub struct Entry {
    pub local: Option<Local>,
    pub remotes: Vec<Remote>,
}
pub type History = Vec<(PathBuf, Entry)>;
pub fn history() -> (History, bool) {
    collect(editor::history(), &root())
}
fn collect(paths: Vec<PathBuf>, dir: &Path) -> (History, bool) {
    let mut entries = BTreeMap::<PathBuf, Entry>::new();
    for path in paths {
        if let Some(local) = Local::scan(path.clone()) {
            entries.entry(path).or_default().local = Some(local);
        }
    }
    let mut failed = false;
    match fs::read_dir(dir) {
        Ok(files) => {
            for file in files {
                let Ok(file) = file else {
                    failed = true;
                    continue;
                };
                let path = file.path();
                if path.extension().is_none_or(|s| s != "ini") {
                    continue;
                }
                if !file.file_type().is_ok_and(|t| t.is_file()) {
                    failed = true;
                    continue;
                }
                match Remote::read(&path) {
                    Ok((path, remote)) => entries.entry(path).or_default().remotes.push(remote),
                    Err(_) => failed = true,
                }
            }
        }
        Err(e) => failed = e.kind() != io::ErrorKind::NotFound,
    }
    for entry in entries.values_mut() {
        entry.remotes.sort_by_key(|r| std::cmp::Reverse(r.uploaded));
    }
    (entries.into_iter().rev().collect(), failed)
}

pub fn from_link(link: &str) -> Result<Remote, String> {
    let p = Profiles::load()?;
    let cfg = p
        .selected()
        .ok_or("Aktiviere zuerst den passenden SFTP-Dienst.")?;
    parse_link(link.trim(), cfg, &root())
}
fn parse_link(link: &str, cfg: &Settings, dir: &Path) -> Result<Remote, String> {
    let error = "Bitte einen vollständigen Image-Share-Link des aktiven Dienstes einfügen.";
    let name = link
        .strip_prefix(&cfg.link(""))
        .filter(|s| transfer::valid_name(s))
        .ok_or(error)?;
    let remote = Remote::new(cfg, name, None)?;
    let file = remote.file(dir);
    if file.try_exists().map_err(|e| e.to_string())? {
        let (_, stored) = Remote::read(&file)?;
        if !stored.matches(cfg) {
            return Err(
                "Dieses Bild gehört zu einem anderen SFTP-Ziel. Bitte im Verlauf löschen.".into(),
            );
        }
        return Ok(stored);
    }
    Ok(remote)
}

// Use a server-only path. Local files aren't enumerated or passed to the timer.
pub fn next_due(now: i64, skipped: &[String]) -> Result<Option<Remote>, String> {
    let p = Policy::load()?;
    if !p.enabled() {
        return Ok(None);
    }
    Ok(due(&root(), &p, now, skipped))
}
fn due(dir: &Path, policy: &Policy, now: i64, skipped: &[String]) -> Option<Remote> {
    collect(vec![], dir)
        .0
        .into_iter()
        .flat_map(|(_, item)| item.remotes)
        .filter(|r| {
            r.deadline
                .as_ref()
                .is_some_and(|d| policy.applies(d) && d.time <= now)
                && !skipped.contains(&r.location())
        })
        .min_by_key(|r| r.deadline.as_ref().map(|d| d.time))
}
pub fn expire(remote: Remote) -> Result<(), String> {
    let (_, fresh) = Remote::read(&remote.file(&root()))?;
    if !fresh.matches(&remote.target)
        || fresh.uploaded != remote.uploaded
        || !fresh.deadline.as_ref().is_some_and(|d| {
            d.time <= glib::real_time() / 1_000_000 && Policy::load().is_ok_and(|p| p.applies(d))
        })
    {
        return Err("Löschfrist wurde geändert.".into());
    }
    delete(Entry {
        local: None,
        remotes: vec![fresh],
    })
    .map(|_| ())
}
pub fn delete(selection: Entry) -> Result<String, String> {
    let profiles = if selection.remotes.is_empty() {
        Profiles::default()
    } else {
        Profiles::load()?
    };
    delete_with(
        selection,
        &profiles,
        &root(),
        transfer::remove,
        Local::trash,
    )
}
fn delete_with(
    selection: Entry,
    profiles: &Profiles,
    dir: &Path,
    remove: impl Fn(&Settings, &str) -> Result<(), String>,
    trash: impl Fn(&Local) -> Result<(), String>,
) -> Result<String, String> {
    let total = selection.remotes.len();
    if let Some(file) = &selection.local {
        file.check()?;
    } else if total == 0 {
        return Err("Keine Kopie ausgewählt.".into());
    }
    let services = selection
        .remotes
        .iter()
        .map(|r| r.service(profiles))
        .collect::<Result<Vec<_>, _>>()?;
    for (count, (r, cfg)) in selection.remotes.iter().zip(services).enumerate() {
        if let Err(e) = remove(cfg, &r.name) {
            return Err(format!(
                "{count} von {total} Serverkopien gelöscht. {} · {e} Lokal wurde nichts gelöscht.",
                r.url()
            ));
        }
        if r.uploaded.is_some() {
            fs::remove_file(r.file(dir)).map_err(|e|format!("Serverkopie gelöscht, Verlauf konnte nicht aktualisiert werden. {e} Lokale Datei unverändert."))?;
        }
    }
    let mut message = match total {
        0 => String::new(),
        1 => "Serverkopie gelöscht. ".into(),
        n => format!("{n} Serverkopien gelöscht. "),
    };
    if let Some(file) = &selection.local {
        trash(file).map_err(|e| format!("{message}{e}"))?;
        message.push_str("Lokale Datei in den Papierkorb verschoben.");
    }
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    const A: &str = "0123456789abcdef0123456789abcdef.png";
    const B: &str = "1123456789abcdef0123456789abcdef.png";
    fn cfg() -> Settings {
        Settings {
            destination: "tester@localhost".into(),
            port: Some(2222),
            directory: "/remote dir".into(),
            base: "https://img.example.org/i/".into(),
            identity: "/private/key".into(),
            ..Default::default()
        }
    }
    fn profiles() -> Profiles {
        Profiles {
            services: vec![
                Settings {
                    directory: "/other".into(),
                    ..cfg()
                },
                cfg(),
            ],
            active: Some(0),
        }
    }
    fn fixture() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(glib::uuid_string_random().as_str());
        fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let local = dir.join("ImageShare_2026-01-01_11-23-42_123456.png");
        fs::write(&local, b"example").unwrap();
        (dir, local)
    }
    #[test]
    fn legacy_links_only_accept_exact_service_and_generated_names() {
        let (dir, local) = fixture();
        let s = cfg();
        let r = parse_link(&s.link(A), &s, &dir).unwrap();
        assert_eq!(r.url(), s.link(A));
        assert!(r.uploaded.is_none());
        for v in [
            "*.png",
            "../image.png",
            "file.png",
            "0123456789abcdef0123456789abcde*.png",
            &format!("{A}?query"),
            &format!("{A}\nrm *"),
            &format!("sub/{A}"),
        ] {
            assert!(parse_link(&s.link(v), &s, &dir).is_err());
        }
        assert!(parse_link(&s.link(A).replace("img.", "other."), &s, &dir).is_err());
        Remote::new(&s, A, Some(12))
            .unwrap()
            .save(&dir, &local)
            .unwrap();
        assert!(parse_link(&s.link(A), &profiles().services[0], &dir).is_err());
        assert_eq!(parse_link(&s.link(A), &s, &dir).unwrap().uploaded, Some(12));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn server_only_uses_original_profile_and_keeps_other_uploads() {
        let (dir, path) = fixture();
        for (i, name) in [A, B].into_iter().enumerate() {
            let r = Remote::new(&cfg(), name, Some(i as i64)).unwrap();
            r.save(&dir, &path).unwrap();
            let receipt = r.file(&dir);
            assert_eq!(
                receipt.metadata().unwrap().permissions().mode() & 0o777,
                0o600
            );
            assert!(!fs::read_to_string(receipt)
                .unwrap()
                .contains("/private/key"));
        }
        let (mut h, failed) = collect(vec![path.clone()], &dir);
        assert!(!failed);
        assert_eq!(h.len(), 1);
        let mut selection = h.pop().unwrap().1;
        assert_eq!(selection.remotes.len(), 2);
        selection.local = None;
        selection.remotes.truncate(1);
        assert!(delete_with(
            selection.clone(),
            &Profiles::default(),
            &dir,
            |_, _| panic!(),
            |_| panic!()
        )
        .is_err());
        delete_with(
            selection,
            &profiles(),
            &dir,
            |target, name| {
                assert_eq!(target, &cfg());
                assert_eq!(name, B);
                Ok(())
            },
            |_| panic!(),
        )
        .unwrap();
        assert!(path.exists());
        let (h, _) = collect(vec![path], &dir);
        assert_eq!(h[0].1.remotes.len(), 1);
        assert_eq!(h[0].1.remotes[0].name, A);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn both_copies_partial_failure_preserves_local_and_allows_retry() {
        let (dir, path) = fixture();
        for (i, name) in [A, B].into_iter().enumerate() {
            Remote::new(&cfg(), name, Some(i as i64))
                .unwrap()
                .save(&dir, &path)
                .unwrap();
        }
        let load = || collect(vec![path.clone()], &dir).0.remove(0).1;
        let error = delete_with(
            load(),
            &profiles(),
            &dir,
            |_, name| {
                if name == A {
                    Err("denied".into())
                } else {
                    Ok(())
                }
            },
            |_| panic!(),
        )
        .unwrap_err();
        assert!(error.contains("1 von 2"));
        assert_eq!(fs::read(&path).unwrap(), b"example");
        assert_eq!(load().remotes.len(), 1);
        delete_with(
            load(),
            &profiles(),
            &dir,
            |_, name| {
                assert_eq!(name, A);
                Ok(())
            },
            |l| {
                assert!(collect(vec![], &dir).0.is_empty());
                fs::rename(&l.path, dir.join("trash")).map_err(|e| e.to_string())
            },
        )
        .unwrap();
        assert!(!path.exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn local_only_leaves_receipt_and_rejects_replaced_files() {
        let (dir, path) = fixture();
        let local = Local::scan(path.clone()).unwrap();
        Remote::new(&cfg(), A, Some(12))
            .unwrap()
            .save(&dir, &path)
            .unwrap();
        fs::rename(&path, dir.join("old")).unwrap();
        fs::write(&path, b"replacement").unwrap();
        assert!(local.check().is_err());
        let selection = Entry {
            local: Local::scan(path.clone()),
            remotes: vec![],
        };
        delete_with(
            selection,
            &Profiles::default(),
            &dir,
            |_, _| panic!(),
            |l| fs::rename(&l.path, dir.join("trash")).map_err(|e| e.to_string()),
        )
        .unwrap();
        let h = collect(vec![], &dir).0;
        assert_eq!(h.len(), 1);
        assert!(h[0].1.local.is_none());
        assert_eq!(h[0].1.remotes[0].name, A);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn expiration_ignores_legacy_newer_and_cancelled_deadlines() {
        let (dir, path) = fixture();
        let mut p = Policy::default();
        p.change(true);
        p.count = 1;
        p.unit = 0;
        Remote::new(&cfg(), A, Some(12))
            .unwrap()
            .save(&dir, &path)
            .unwrap();
        let mut new = Remote::new(&cfg(), B, Some(100)).unwrap();
        new.deadline = p.deadline(100);
        new.save(&dir, &path).unwrap();
        assert!(due(&dir, &p, 159, &[]).is_none());
        let next = due(&dir, &p, 160, &[]).unwrap();
        assert_eq!(next.name, B);
        assert!(due(&dir, &p, 200, &[next.location()]).is_none());
        p.change(false);
        assert!(due(&dir, &p, 200, &[]).is_none());
        p.change(true);
        assert!(due(&dir, &p, 200, &[]).is_none());
        assert!(path.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
