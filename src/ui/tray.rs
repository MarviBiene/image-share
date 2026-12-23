//! Plasma consumes a StatusNotifierItem and a separate DBusMenu on the
//! application's existing session bus. No extra daemon or global key grabs.
use super::*;
use glib::{variant::ObjectPath, Variant};
use std::collections::HashMap;
const ITEM: &str = "/StatusNotifierItem";
const MENU: &str = "/ImageShareMenu";
const ICON: &str = "io.github.marvibiene.ImageShare";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const SNI: &str = "org.kde.StatusNotifierItem";
const DBUS_MENU: &str = "com.canonical.dbusmenu";
const XML: &str = include_str!("tray.xml");

const ACTIONS: [(i32, &str, &str); 6] = [
    (1, "Image Share öffnen", ICON),
    (2, "Bereich aufnehmen", "edit-select-all"),
    (3, "Vollbild aufnehmen", "video-display"),
    (4, "Verlauf", "document-open-recent"),
    (5, "Einstellungen", "preferences-system"),
    (6, "Beenden", "application-exit"),
];
type Props = HashMap<String, Variant>;
fn props(id: i32) -> Option<Props> {
    if id == 0 {
        return Some(HashMap::from([(
            "children-display".into(),
            "submenu".to_variant(),
        )]));
    }
    let (_, label, icon) = ACTIONS.iter().find(|a| a.0 == id)?;
    Some(HashMap::from([
        ("label".into(), label.to_variant()),
        ("icon-name".into(), icon.to_variant()),
        ("enabled".into(), true.to_variant()),
        ("visible".into(), true.to_variant()),
    ]))
}
fn layout(id: i32, depth: i32) -> Option<Variant> {
    let mut children = Vec::new();
    if id == 0 && depth != 0 {
        for (child, _, _) in ACTIONS {
            children.push((child, props(child)?, Vec::<Variant>::new()).to_variant());
        }
    }
    Some((1u32, (id, props(id)?, children)).to_variant())
}
fn item_property(name: &str) -> Variant {
    match name {
        "Category" => "ApplicationStatus".to_variant(),
        "Id" => "image-share".to_variant(),
        "Title" => "Image Share".to_variant(),
        "Status" => "Active".to_variant(),
        "IconName" => ICON.to_variant(),
        "ToolTip" => (
            ICON,
            Vec::<(i32, i32, Vec<u8>)>::new(),
            "Image Share",
            "Bildschirmfotos aufnehmen und teilen",
        )
            .to_variant(),
        "Menu" => ObjectPath::try_from(MENU).unwrap().to_variant(),
        "WindowId" => 0i32.to_variant(),
        _ => false.to_variant(),
    }
}
fn menu_reply(method: &str, args: &Variant, click: impl Fn(i32)) -> Option<Variant> {
    let empty = Vec::<i32>::new();
    match method {
        "GetLayout" => layout(args.child_get(0), args.child_get(1)),
        "GetGroupProperties" => {
            let mut ids = args.child_get::<Vec<i32>>(0);
            if ids.is_empty() {
                ids.push(0);
                ids.extend(ACTIONS.map(|a| a.0));
            }
            let values: Vec<_> = ids
                .into_iter()
                .filter_map(|id| props(id).map(|p| (id, p)))
                .collect();
            Some((values,).to_variant())
        }
        "GetProperty" => Some(
            (props(args.child_get(0))?
                .get(&args.child_get::<String>(1))?
                .clone(),)
                .to_variant(),
        ),
        "Event" => {
            if args.child_get::<String>(1) == "clicked" {
                click(args.child_get(0));
            }
            Some(().to_variant())
        }
        "EventGroup" => {
            let mut bad = Vec::new();
            for (id, event, _, _) in args.child_get::<Vec<(i32, String, Variant, u32)>>(0) {
                if props(id).is_none() {
                    bad.push(id);
                } else if event == "clicked" {
                    click(id);
                }
            }
            Some((bad,).to_variant())
        }
        "AboutToShow" => Some((false,).to_variant()),
        "AboutToShowGroup" => Some((&empty, &empty).to_variant()),
        _ => None,
    }
}
impl Ui {
    fn tray_action(self: &Handle, id: i32) {
        if self.busy.get() || self.settings_open.get() {
            return;
        }
        match id {
            1 => self.show(),
            2 | 3 => self.start(true, id == 3),
            4 => {
                self.win.present();
                self.leave(|u| u.gallery());
            }
            5 => {
                self.show();
                self.settings(false);
            }
            6 => {
                if self.cleaning.get() {
                    self.show();
                    self.status
                        .set_text("Löschung läuft. Bitte anschließend beenden.");
                    return;
                }
                if self.dirty() {
                    self.win.present();
                }
                self.leave(|u| u.quit());
            }
            _ => {}
        }
    }
    pub(super) fn tray(self: &Handle, bus: &gio::DBusConnection) -> Result<(), glib::Error> {
        let xml = gio::DBusNodeInfo::for_xml(XML)?;
        let weak = Rc::downgrade(self);
        bus.register_object(ITEM, &xml.lookup_interface(SNI).unwrap())
            .property(|_, _, _, _, name| item_property(name))
            .method_call(move |_, _, _, _, method, args, inv| {
                inv.return_value(None);
                if let Some(u) = weak.upgrade() {
                    match method {
                        "Activate" | "SecondaryActivate" | "ContextMenu" => u.tray_action(1),
                        "ProvideXdgActivationToken" => {
                            u.win.set_startup_id(&args.child_get::<String>(0))
                        }
                        _ => {}
                    }
                }
            })
            .build()?;
        let weak = Rc::downgrade(self);
        bus.register_object(MENU, &xml.lookup_interface(DBUS_MENU).unwrap())
            .property(|_, _, _, _, name| match name {
                "Version" => 4u32.to_variant(),
                "TextDirection" => "ltr".to_variant(),
                "Status" => "normal".to_variant(),
                _ => Vec::<String>::new().to_variant(),
            })
            .method_call(move |_, _, _, _, method, args, inv| {
                let reply = menu_reply(method, &args, |id| {
                    let weak = weak.clone();
                    glib::idle_add_local_once(move || {
                        if let Some(u) = weak.upgrade() {
                            u.tray_action(id);
                        }
                    });
                });
                match reply {
                    Some(result) => inv.return_value(Some(&result)),
                    None => inv.return_dbus_error(
                        "com.canonical.dbusmenu.Error",
                        "Unbekannter Menüeintrag",
                    ),
                }
            })
            .build()?;
        let weak = Rc::downgrade(self);
        let gone = weak.clone();
        gio::bus_watch_name_on_connection(
            bus,
            WATCHER,
            gio::BusNameWatcherFlags::NONE,
            move |bus, _, _| {
                let weak = weak.clone();
                glib::spawn_future_local(async move {
                    let ok = bus
                        .call_future(
                            Some(WATCHER),
                            "/StatusNotifierWatcher",
                            WATCHER,
                            "RegisterStatusNotifierItem",
                            Some(&(ITEM,).to_variant()),
                            None,
                            gio::DBusCallFlags::NONE,
                            5000,
                        )
                        .await
                        .is_ok();
                    if let Some(u) = weak.upgrade() {
                        u.tray_ready.set(ok);
                    }
                });
            },
            move |_, _| {
                if let Some(u) = gone.upgrade() {
                    u.tray_ready.set(false);
                }
            },
        );
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plasma_menu_protocol() {
        let node = gio::DBusNodeInfo::for_xml(XML).unwrap();
        assert!(node.lookup_interface(SNI).is_some() && node.lookup_interface(DBUS_MENU).is_some());
        assert_eq!(item_property("Menu").type_().as_str(), "o");
        assert_eq!(item_property("ToolTip").type_().as_str(), "(sa(iiay)ss)");
        let r = layout(0, -1).unwrap();
        assert_eq!(r.type_().as_str(), "(u(ia{sv}av))");
        let children = r.child_value(1).child_get::<Vec<Variant>>(2);
        assert_eq!(children.len(), ACTIONS.len());
        for (item, (id, name, _)) in children.iter().zip(ACTIONS) {
            assert_eq!(item.child_get::<i32>(0), id);
            assert_eq!(item.child_get::<Props>(1)["label"].str(), Some(name));
        }
        let click = Cell::new(0);
        let event = (2, "clicked", 0.to_variant(), 0u32);
        let out = menu_reply("EventGroup", &(vec![event],).to_variant(), |id| {
            click.set(id)
        })
        .unwrap();
        assert_eq!(out.type_().as_str(), "(ai)");
        assert_eq!(click.get(), 2);
    }
}
