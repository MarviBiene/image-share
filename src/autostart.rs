//! XDG autostart, scoped to this user. Do not edit other startup entries.
use gtk::glib;
use std::{
    fs, io,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
};

const NAME: &str = "io.github.marvibiene.ImageShare.desktop";
const GROUP: &str = "Desktop Entry";
const MARKER: &str = "X-ImageShare-Autostart";
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Background,
    Window,
}
fn path() -> PathBuf {
    glib::user_config_dir().join("autostart").join(NAME)
}

pub fn current() -> Result<Mode, String> {
    read(&path())
}
pub fn apply(mode: Mode) -> Result<(), String> {
    write(&path(), mode)
}

fn read(path: &Path) -> Result<Mode, String> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Mode::Off),
        Err(e) => return Err(e.to_string()),
        Ok(meta) if !meta.is_file() => {
            return Err(
                "Der Autostart-Eintrag ist keine reguläre Datei. Bitte in KDE prüfen.".into(),
            )
        }
        _ => {}
    }
    let entry = glib::KeyFile::new();
    entry
        .load_from_file(path, glib::KeyFileFlags::NONE)
        .map_err(|e| e.to_string())?;
    if !entry.boolean(GROUP, MARKER).unwrap_or(false) {
        return Err(
            "Es gibt bereits einen manuell erstellten Autostart-Eintrag. Bitte in KDE verwalten."
                .into(),
        );
    }
    if entry.boolean(GROUP, "Hidden").unwrap_or(false) {
        return Ok(Mode::Off);
    }
    match entry
        .string(GROUP, "Exec")
        .map_err(|e| e.to_string())?
        .as_str()
    {
        "image-share --background" => Ok(Mode::Background),
        "image-share" => Ok(Mode::Window),
        _ => Err("Der Autostart-Befehl wurde extern geändert. Bitte in KDE prüfen.".into()),
    }
}
fn write(path: &Path, mode: Mode) -> Result<(), String> {
    read(path)?;
    if mode == Mode::Off {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    let entry = glib::KeyFile::new();
    for (field, value) in [
        ("Type", "Application"),
        ("Name", "Image Share"),
        ("Icon", "io.github.marvibiene.ImageShare"),
        ("TryExec", "image-share"),
        (
            "Exec",
            if mode == Mode::Background {
                "image-share --background"
            } else {
                "image-share"
            },
        ),
    ] {
        entry.set_string(GROUP, field, value);
    }
    entry.set_boolean(GROUP, MARKER, true);
    entry.set_boolean(GROUP, "Terminal", false);
    entry.set_boolean(GROUP, "StartupNotify", false);
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(path.parent().unwrap())
        .map_err(|e| e.to_string())?;
    entry.save_to_file(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opt_in_on_change_and_off() {
        let dir = std::env::temp_dir().join(glib::uuid_string_random().as_str());
        let target = dir.join(NAME);
        assert_eq!(read(&target).unwrap(), Mode::Off);
        for mode in [Mode::Background, Mode::Window, Mode::Background] {
            write(&target, mode).unwrap();
            assert_eq!(read(&target).unwrap(), mode);
            let text = fs::read_to_string(&target).unwrap();
            assert!(!text.contains("--capture") && !text.contains("--fullscreen"));
            if let Ok(result) = std::process::Command::new("desktop-file-validate")
                .arg(&target)
                .status()
            {
                assert!(result.success());
            }
        }
        let mut text = fs::read_to_string(&target).unwrap();
        text.push_str("Hidden=true\n");
        fs::write(&target, text).unwrap();
        assert_eq!(read(&target).unwrap(), Mode::Off);
        write(&target, Mode::Off).unwrap();
        write(&target, Mode::Off).unwrap();
        assert!(!target.exists());
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn keep_external_entries() {
        let dir = std::env::temp_dir().join(glib::uuid_string_random().as_str());
        fs::create_dir(&dir).unwrap();
        let data = "[Desktop Entry]\nType=Application\nName=Local\nExec=example\n";
        let target = dir.join(NAME);
        fs::write(&target, data).unwrap();
        assert!(write(&target, Mode::Window).is_err());
        assert!(write(&target, Mode::Off).is_err());
        assert_eq!(fs::read_to_string(target).unwrap(), data);
        fs::remove_dir_all(dir).unwrap();
    }
}
