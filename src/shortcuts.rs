//! Plasma launches the application's installed desktop actions even when no
//! instance is running. KDE owns the bindings, including changes made in KCM.
//! Protocol: KDE/kglobalaccel src/org.kde.KGlobalAccel.xml (v2 key sequences).
use gtk::{gio, glib, prelude::*};

const COMPONENT: &str = "io.github.marvibiene.ImageShare.desktop";
#[cfg(test)]
const DESKTOP: &str = include_str!("../packaging/io.github.marvibiene.ImageShare.desktop");
pub const ACTIONS: [(&str, &str, &str); 3] = [
    ("Capture", "Bereich aufnehmen", "image-share --capture"),
    (
        "Fullscreen",
        "Vollbild aufnehmen",
        "image-share --fullscreen",
    ),
    ("_launch", "Image Share öffnen", "image-share"),
];
// Qt::Key and Qt::KeyboardModifier, not GDK keyvals.
pub const PRINT: i32 = 0x01000009;
pub const F1: i32 = 0x01000030;
pub const CTRL: i32 = 0x04000000;
pub const ALT: i32 = 0x08000000;
pub const SHIFT: i32 = 0x02000000;
pub const META: i32 = 0x10000000;
pub const MODS: [(i32, &str); 4] = [
    (CTRL, "Strg"),
    (ALT, "Alt"),
    (SHIFT, "Umschalt"),
    (META, "Meta"),
];
pub const MASK: i32 = CTRL | ALT | SHIFT | META;

pub fn choices() -> Vec<(i32, String)> {
    let mut keys = vec![
        (PRINT, "Druck".to_string()),
        (0x01000008, "Pause".into()),
        (32, "Leertaste".into()),
    ];
    keys.extend((0..24).map(|i| (F1 + i, format!("F{}", i + 1))));
    keys.extend(
        (b'A'..=b'Z')
            .chain(b'0'..=b'9')
            .map(|b| (i32::from(b), char::from(b).to_string())),
    );
    keys
}
pub fn describe(code: i32) -> String {
    let mut parts: Vec<String> = MODS
        .iter()
        .filter(|(bit, _)| code & bit != 0)
        .map(|(_, s)| s.to_string())
        .collect();
    let raw = code & !MASK;
    parts.push(
        choices()
            .into_iter()
            .find(|(k, _)| *k == raw)
            .map(|(_, s)| s)
            .unwrap_or_else(|| format!("Taste {raw:#x}")),
    );
    parts.join(" + ")
}
pub fn check(code: i32) -> Result<(), String> {
    let raw = code & !MASK;
    if !choices().iter().any(|(k, _)| *k == raw) {
        return Err("Diese Taste wird nicht unterstützt.".into());
    }
    if raw < 256 && code & (CTRL | ALT | META) == 0 {
        return Err(
            "Für Buchstaben, Ziffern und die Leertaste auch Strg, Alt oder Meta wählen.".into(),
        );
    }
    Ok(())
}

// The Qt D-Bus serializer always sends four slots per sequence, zero padded.
type Sequence = (Vec<i32>,);
type Bindings = Vec<Sequence>;
fn keys(code: Option<i32>) -> Bindings {
    code.map(|key| vec![(vec![key, 0, 0, 0],)])
        .unwrap_or_default()
}
fn decode(list: &Bindings) -> Result<Option<i32>, String> {
    match list.as_slice() {
        [] => Ok(None),
        [(s,)] if s.len() == 4 && s[1..] == [0, 0, 0] => Ok((s[0] != 0).then_some(s[0])),
        _ => Err("Mehrfachbelegung in den KDE-Kurzbefehlen verwalten.".into()),
    }
}
fn id(action: &str, title: &str) -> Vec<String> {
    [COMPONENT, action, "Image Share", title]
        .map(str::to_owned)
        .to_vec()
}

trait Bus {
    async fn request(
        &self,
        method: &str,
        arguments: glib::Variant,
    ) -> Result<glib::Variant, String>;
}
impl Bus for gio::DBusConnection {
    async fn request(
        &self,
        method: &str,
        arguments: glib::Variant,
    ) -> Result<glib::Variant, String> {
        self.call_future(
            Some("org.kde.kglobalaccel"),
            "/kglobalaccel",
            "org.kde.KGlobalAccel",
            method,
            Some(&arguments),
            None,
            gio::DBusCallFlags::NONE,
            3500,
        )
        .await
        .map_err(|e| format!("KDE-Kurzbefehle nicht erreichbar. {e}"))
    }
}
async fn connection() -> Result<gio::DBusConnection, String> {
    gio::bus_get_future(gio::BusType::Session)
        .await
        .map_err(|e| format!("Keine KDE-Sitzung erreichbar. {e}"))
}
async fn actions(bus: &impl Bus) -> Result<Vec<Vec<String>>, String> {
    bus.request("allActionsForComponent", (id("", ""),).to_variant())
        .await?
        .get::<(Vec<Vec<String>>,)>()
        .map(|r| r.0)
        .ok_or("KDE hat eine unbekannte Aktionsliste gesendet.".into())
}
async fn ensure_registered(bus: &impl Bus) -> Result<(), String> {
    let mut found = actions(bus).await?;
    if found.is_empty() {
        // As in Plasma's shortcut settings, register a temporary empty action
        // to make the daemon load the installed .desktop file immediately.
        bus.request("doRegister", (id("", ""),).to_variant())
            .await?;
        bus.request("unregister", (COMPONENT, "").to_variant())
            .await?;
        found = actions(bus).await?;
    }
    if !ACTIONS.iter().all(|(key, _, _)| {
        found.iter().any(|a| {
            a.first().map(String::as_str) == Some(COMPONENT)
                && a.get(1).map(String::as_str) == Some(*key)
        })
    }) {
        return Err("KDE kennt die Menüaktionen noch nicht. Bitte das Debian-Paket installieren und gegebenenfalls neu anmelden.".into());
    }
    Ok(())
}
async fn current(bus: &impl Bus, action: &[String]) -> Result<Bindings, String> {
    bus.request("shortcutKeys", (action,).to_variant())
        .await?
        .get::<(Bindings,)>()
        .map(|r| r.0)
        .ok_or("KDE hat eine unbekannte Tastenkombination gesendet.".into())
}
async fn set(bus: &impl Bus, action: &[String], bindings: &Bindings) -> Result<(), String> {
    bus.request("setForeignShortcutKeys", (action, bindings).to_variant())
        .await
        .map(|_| ())
}
async fn change(
    bus: &impl Bus,
    action: &[String],
    old: Option<i32>,
    new: Option<i32>,
) -> Result<(), String> {
    if let Some(key) = new {
        check(key)?;
    }
    let before = current(bus, action).await?;
    if decode(&before)? != old {
        return Err("Die Belegung wurde inzwischen geändert. Bitte neu laden.".into());
    }
    if old == new {
        return Ok(());
    }
    if let Some(key) = new {
        let available = bus
            .request(
                "globalShortcutAvailable",
                ((vec![key, 0, 0, 0],), COMPONENT).to_variant(),
            )
            .await?;
        if available.get::<(bool,)>() != Some((true,)) {
            return Err(format!(
                "{} ist bereits belegt oder nicht verfügbar. Wähle eine andere Kombination.",
                describe(key)
            ));
        }
    }
    set(bus, action, &keys(new)).await?;
    let result = decode(&current(bus, action).await?)?;
    if result == new {
        return Ok(());
    }
    // A competing assignment may have appeared after the availability check.
    if result.is_none() && old.is_some() {
        set(bus, action, &before).await?;
        if decode(&current(bus, action).await?)? != old {
            return Err(
                "KDE konnte das bisherige Kürzel nicht wiederherstellen. Bitte neu laden.".into(),
            );
        }
    }
    Err("KDE hat die Änderung abgelehnt. Bitte die Belegung neu laden.".into())
}

pub type Snapshot = Vec<Result<Option<i32>, String>>;
pub async fn load() -> Result<Snapshot, String> {
    let bus = connection().await?;
    ensure_registered(&bus).await?;
    let mut states = Vec::new();
    for (name, title, _) in ACTIONS {
        states.push(decode(&current(&bus, &id(name, title)).await?));
    }
    Ok(states)
}
pub async fn assign(index: usize, old: Option<i32>, new: Option<i32>) -> Result<(), String> {
    let bus = connection().await?;
    ensure_registered(&bus).await?;
    let (name, title, _) = ACTIONS[index];
    change(&bus, &id(name, title), old, new).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    #[derive(Default)]
    struct Mock {
        stored: RefCell<Bindings>,
        busy: Cell<bool>,
        writes: Cell<usize>,
        reject: Cell<bool>,
        registered: Cell<bool>,
    }
    impl Bus for Mock {
        async fn request(
            &self,
            method: &str,
            args: glib::Variant,
        ) -> Result<glib::Variant, String> {
            let signature = args.type_().as_str();
            match method {
                "doRegister" => {
                    assert_eq!(signature, "(as)");
                    self.registered.set(true);
                    Ok(().to_variant())
                }
                "unregister" => {
                    assert_eq!(
                        args.get::<(String, String)>().unwrap(),
                        (COMPONENT.into(), String::new())
                    );
                    Ok((true,).to_variant())
                }
                "allActionsForComponent" => {
                    assert_eq!(signature, "(as)");
                    let ids: Vec<_> = ACTIONS
                        .iter()
                        .filter(|_| self.registered.get())
                        .map(|(key, title, _)| id(key, title))
                        .collect();
                    Ok((ids,).to_variant())
                }
                "shortcutKeys" => {
                    assert_eq!(signature, "(as)");
                    Ok((self.stored.borrow().clone(),).to_variant())
                }
                "globalShortcutAvailable" => {
                    assert_eq!(signature, "((ai)s)");
                    Ok((!self.busy.get(),).to_variant())
                }
                "setForeignShortcutKeys" => {
                    assert_eq!(signature, "(asa(ai))");
                    let (action, new) = args.get::<(Vec<String>, Bindings)>().unwrap();
                    assert_eq!(action, id("Capture", "Bereich aufnehmen"));
                    self.writes.set(self.writes.get() + 1);
                    self.stored.replace(if self.reject.replace(false) {
                        keys(None)
                    } else {
                        new
                    });
                    Ok(().to_variant())
                }
                _ => panic!("Unexpected call {method}"),
            }
        }
    }
    #[test]
    fn desktop_actions() {
        let desktop = glib::KeyFile::new();
        desktop
            .load_from_data(DESKTOP, glib::KeyFileFlags::NONE)
            .unwrap();
        for (key, _, cmd) in ACTIONS {
            let group = if key == "_launch" {
                "Desktop Entry".to_string()
            } else {
                assert!(desktop
                    .string("Desktop Entry", "Actions")
                    .unwrap()
                    .split(';')
                    .any(|a| a == key));
                format!("Desktop Action {key}")
            };
            assert_eq!(desktop.string(&group, "Exec").unwrap().as_str(), cmd);
        }
    }
    #[test]
    fn register_set_clear() {
        glib::MainContext::new().block_on(async {
            let mock = Mock::default();
            ensure_registered(&mock).await.unwrap();
            let action = id("Capture", "Bereich aufnehmen");
            let code = Some(CTRL | SHIFT | PRINT);
            change(&mock, &action, None, code).await.unwrap();
            assert_eq!(mock.stored.borrow()[0].0, vec![0x07000009, 0, 0, 0]);
            change(&mock, &action, code, None).await.unwrap();
            assert!(mock.stored.borrow().is_empty());
        });
    }
    #[test]
    fn conflicts_and_external_changes() {
        glib::MainContext::new().block_on(async {
            let mock = Mock::default();
            let action = id("Capture", "Bereich aufnehmen");
            let old = Some(CTRL | PRINT);
            mock.stored.replace(keys(old));
            mock.busy.set(true);
            assert!(change(&mock, &action, old, Some(F1)).await.is_err());
            assert!(change(&mock, &action, None, Some(F1)).await.is_err());
            assert_eq!(mock.writes.get(), 0);
            mock.busy.set(false);
            mock.reject.set(true);
            assert!(change(&mock, &action, old, Some(F1)).await.is_err());
            assert_eq!(*mock.stored.borrow(), keys(old));
            assert_eq!(mock.writes.get(), 2);
        });
    }
    #[test]
    fn validation() {
        assert_eq!(describe(CTRL | SHIFT | PRINT), "Strg + Umschalt + Druck");
        assert_eq!(describe(META | (F1 + 11)), "Meta + F12");
        assert!(check(65).is_err());
        assert!(check(SHIFT | 65).is_err());
        assert!(check(CTRL | 65).is_ok());
        assert!(decode(&vec![(vec![CTRL | 65, 66, 0, 0],)]).is_err());
        assert!(decode(&vec![(vec![PRINT, 0, 0, 0],), (vec![F1, 0, 0, 0],)]).is_err());
    }
}
