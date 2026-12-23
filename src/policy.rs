//! An opt-in generation ties deadlines to an uninterrupted period of consent.
//! Turning off expiry invalidates all existing deadlines, even if re-enabled.
use crate::editor;
use gtk::glib;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Policy {
    pub hide: bool,
    pub count: i32,
    pub unit: u32,
    generation: String,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            hide: true,
            count: 7,
            unit: 2,
            generation: String::new(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Deadline {
    pub time: i64,
    pub generation: String,
}
fn path() -> PathBuf {
    glib::user_config_dir().join("image-share/behavior.ini")
}
impl Policy {
    pub fn enabled(&self) -> bool {
        !self.generation.is_empty()
    }
    pub fn change(&mut self, enable: bool) {
        if !enable {
            self.generation.clear();
        } else if !self.enabled() {
            self.generation = glib::uuid_string_random().into();
        }
    }
    pub fn deadline(&self, uploaded: i64) -> Option<Deadline> {
        if !self.enabled() {
            return None;
        }
        let seconds = i64::from(self.count) * [60, 3600, 86400][self.unit as usize];
        Some(Deadline {
            time: uploaded.checked_add(seconds)?,
            generation: self.generation.clone(),
        })
    }
    pub fn applies(&self, d: &Deadline) -> bool {
        self.enabled() && d.generation == self.generation
    }
    pub fn load() -> Result<Self, String> {
        Self::read(&path())
    }
    pub fn save(&self) -> Result<(), String> {
        self.write(&path())
    }
    fn read(path: &Path) -> Result<Self, String> {
        if !path.try_exists().map_err(|e| e.to_string())? {
            return Ok(Self::default());
        }
        let k = glib::KeyFile::new();
        k.load_from_file(path, glib::KeyFileFlags::NONE)
            .map_err(|e| e.to_string())?;
        let hide = k.boolean("Tray", "Hide").map_err(|e| e.to_string())?;
        let count = k.integer("Expiry", "Count").map_err(|e| e.to_string())?;
        let unit = k.integer("Expiry", "Unit").map_err(|e| e.to_string())?;
        let generation = k
            .string("Expiry", "Generation")
            .map_err(|e| e.to_string())?;
        if !(1..=3650).contains(&count)
            || !(0..=2).contains(&unit)
            || (!generation.is_empty() && !glib::uuid_string_is_valid(&generation))
        {
            return Err("Ungültige Einstellungen. Automatisches Löschen pausiert.".into());
        }
        Ok(Self {
            hide,
            count,
            unit: unit as u32,
            generation: generation.into(),
        })
    }
    fn write(&self, path: &Path) -> Result<(), String> {
        let k = glib::KeyFile::new();
        k.set_boolean("Tray", "Hide", self.hide);
        k.set_integer("Expiry", "Count", self.count);
        k.set_integer("Expiry", "Unit", self.unit as i32);
        k.set_string("Expiry", "Generation", &self.generation);
        editor::persist(path, k.to_data().as_bytes(), true)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opt_in_deadlines_and_cancellation() {
        let path = std::env::temp_dir().join(glib::uuid_string_random().as_str());
        let mut p = Policy::read(&path).unwrap();
        assert!(p.deadline(0).is_none());
        p.change(true);
        let old = p.deadline(10).unwrap();
        assert_eq!(old.time, 10 + 7 * 86400);
        p.count = 2;
        p.unit = 0;
        p.write(&path).unwrap();
        let mut saved = Policy::read(&path).unwrap();
        assert!(saved.applies(&old));
        assert_eq!(saved.deadline(10).unwrap().time, 130);
        saved.change(false);
        assert!(!saved.applies(&old));
        saved.change(true);
        assert!(!saved.applies(&old));
        std::fs::write(&path, "invalid").unwrap();
        assert!(Policy::read(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
