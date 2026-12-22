use crate::{
    autostart::{self, Mode},
    editor, services, shortcuts,
    ui::label,
};
use gtk::{
    gdk, gio, glib,
    prelude::*,
    Align,
    Orientation::{Horizontal, Vertical},
};
use std::{cell::Cell, rc::Rc};

fn page() -> gtk::Box {
    let b = gtk::Box::new(Vertical, 12);
    b.add_css_class("pad");
    b
}
fn switch_row(parent: &gtk::Box, title: &str, info: &str) -> gtk::Switch {
    let row = gtk::Box::new(Horizontal, 15);
    row.add_css_class("pref-row");
    let text = gtk::Box::new(Vertical, 5);
    text.set_hexpand(true);
    text.append(&label(title, "caption"));
    text.append(&label(info, "hint"));
    let state = gtk::Switch::builder().valign(Align::Center).build();
    state.set_tooltip_text(Some(title));
    row.append(&text);
    row.append(&state);
    parent.append(&row);
    state
}
fn behavior() -> gtk::Box {
    let panel = page();
    panel.append(&label("Hintergrund", "title"));
    let hide = switch_row(
        &panel,
        "Beim Schließen im Infobereich bleiben",
        "Ein Klick auf das Symbol öffnet Image Share. Rechtsklick zeigt das Menü mit „Beenden“.",
    );
    panel.append(&label("Automatische Löschung", "section"));
    let enable = switch_row(
        &panel,
        "Nur neue Serverkopien löschen",
        "Lokale Bilder bleiben erhalten. Die Frist beginnt mit dem erfolgreichen Upload.",
    );
    let row = gtk::Box::new(Horizontal, 8);
    let count = gtk::SpinButton::with_range(1., 3650., 1.);
    count.set_numeric(true);
    let units = gtk::DropDown::from_strings(&["Minuten", "Stunden", "Tage"]);
    row.append(&label("Löschen nach", "caption"));
    row.append(&count);
    row.append(&units);
    panel.append(&row);
    panel.append(&label("Image Share prüft fällige Uploads im laufenden Betrieb. Bei geschlossener App holt es die Löschung nach dem nächsten Start nach. Für passwortgeschützte Verbindungen kann KDE nachfragen.","hint"));
    panel.append(&label("Das Löschen auf dem Server ist endgültig. Eine neue Frist gilt nur für neue Uploads. Ausschalten und Speichern verwirft alle offenen Fristen.","hint"));
    let save = gtk::Button::with_label("Übernehmen");
    save.add_css_class("primary");
    save.set_halign(Align::Start);
    let note = label("", "hint");
    panel.append(&save);
    panel.append(&note);
    let policy = crate::policy::Policy::load().unwrap_or_else(|e| {
        note.set_text(&e);
        Default::default()
    });
    hide.set_active(policy.hide);
    count.set_value(policy.count as f64);
    units.set_selected(policy.unit);
    enable.set_active(policy.enabled());
    row.set_sensitive(policy.enabled());
    enable.connect_active_notify(move |s| row.set_sensitive(s.is_active()));
    let stored = std::cell::RefCell::new(policy);
    save.connect_clicked(move |_| {
        count.update();
        let mut policy = stored.borrow().clone();
        policy.count = count.value_as_int();
        policy.unit = units.selected();
        policy.hide = hide.is_active();
        policy.change(enable.is_active());
        match policy.save() {
            Ok(()) => {
                stored.replace(policy);
                note.set_text("Einstellungen gespeichert.");
            }
            Err(e) => note.set_text(&e),
        }
    });
    panel
}
fn general() -> gtk::Box {
    let panel = page();
    panel.append(&label("Allgemein", "title"));
    panel.append(&label("Autostart", "section"));
    let enabled = switch_row(
        &panel,
        "Beim Anmelden starten",
        "Image Share mit deiner Desktop-Sitzung öffnen.",
    );
    let hidden = switch_row(
        &panel,
        "Im Hintergrund starten",
        "Das Fenster bleibt verborgen, bis du Image Share öffnest oder eine Aufnahme startest.",
    );
    let note = label("Änderungen gelten ab der nächsten Anmeldung.", "hint");
    note.set_max_width_chars(55);
    panel.append(&note);
    let initial = autostart::current();
    if let Err(e) = &initial {
        note.set_text(e);
        enabled.set_sensitive(false);
    }
    let mode = initial.unwrap_or_default();
    enabled.set_active(mode != Mode::Off);
    hidden.set_active(mode != Mode::Window);
    hidden.set_sensitive(enabled.is_active());
    let committed = Rc::new(Cell::new(mode));
    let updating = Rc::new(Cell::new(false));
    for switch in [&enabled, &hidden] {
        let (a, b) = (enabled.downgrade(), hidden.downgrade());
        let updating = updating.clone();
        let last = committed.clone();
        let note = note.clone();
        switch.connect_active_notify(move |_| {
            let (Some(a), Some(b)) = (a.upgrade(), b.upgrade()) else {
                return;
            };
            if updating.replace(true) {
                return;
            }
            let requested = match (a.is_active(), b.is_active()) {
                (false, _) => Mode::Off,
                (true, true) => Mode::Background,
                (true, false) => Mode::Window,
            };
            match autostart::apply(requested) {
                Ok(()) => {
                    last.set(requested);
                    note.set_text(match requested {
                        Mode::Off => "Autostart deaktiviert.",
                        Mode::Window => "Bei der nächsten Anmeldung öffnet sich die Übersicht.",
                        Mode::Background => {
                            "Bei der nächsten Anmeldung startet Image Share ohne Fenster."
                        }
                    });
                }
                Err(e) => {
                    a.set_active(last.get() != Mode::Off);
                    b.set_active(last.get() != Mode::Window);
                    note.set_text(&e);
                }
            }
            b.set_sensitive(a.is_active());
            updating.set(false);
        });
    }
    panel.append(&label("Speicherort", "section"));
    let path = label(&editor::folder().display().to_string(), "hint");
    path.set_selectable(true);
    path.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    panel.append(&path);
    let open = gtk::Button::with_label("Screenshot-Ordner öffnen");
    open.set_halign(Align::Start);
    open.connect_clicked(move |_| {
        let path = editor::folder();
        if let Err(e) = std::fs::create_dir_all(&path) {
            note.set_text(&e.to_string());
            return;
        }
        if let Err(e) = gio::AppInfo::launch_default_for_uri(
            &gio::File::for_path(path).uri(),
            None::<&gio::AppLaunchContext>,
        ) {
            note.set_text(&e.to_string());
        }
    });
    panel.append(&open);
    panel
}

fn captured(key: gdk::Key, state: gdk::ModifierType) -> Option<i32> {
    use gdk::{Key, ModifierType as M};
    use shortcuts::*;
    let code = match key {
        Key::Print | Key::Sys_Req => PRINT,
        Key::Pause => 0x01000008,
        Key::space => 32,
        k if (Key::F1..=Key::F24).contains(&k) => {
            F1 + k.name()?.strip_prefix('F')?.parse::<i32>().ok()? - 1
        }
        k => {
            let ch = k.to_unicode()?.to_ascii_uppercase();
            if !ch.is_ascii_alphanumeric() {
                return None;
            }
            ch as i32
        }
    };
    let mut bits = code;
    for (flag, value) in [
        (M::CONTROL_MASK, CTRL),
        (M::SHIFT_MASK, SHIFT),
        (M::ALT_MASK, ALT),
        (M::SUPER_MASK | M::META_MASK, META),
    ] {
        if state.intersects(flag) {
            bits |= value;
        }
    }
    Some(bits)
}

struct KeyRow {
    index: usize,
    edit: gtk::Button,
    clear: gtk::Button,
    old: Cell<Option<i32>>,
}
impl KeyRow {
    fn display(&self, result: Result<Option<i32>, String>) {
        self.edit.set_sensitive(result.is_ok());
        let value = result.as_ref().ok().copied().flatten();
        self.old.set(value);
        self.clear.set_sensitive(value.is_some());
        if let Err(e) = result {
            self.edit.set_label("In KDE verwalten");
            self.edit.set_tooltip_text(Some(&e));
        } else {
            self.edit.set_label(
                &value
                    .map(shortcuts::describe)
                    .unwrap_or_else(|| "Festlegen …".to_owned()),
            );
            self.edit.set_tooltip_text(Some("Kürzel ändern"));
        }
    }
    fn editor(self: &Rc<Self>, parent: &gtk::Window, info: &gtk::Label) {
        let win = gtk::Window::builder()
            .transient_for(parent)
            .modal(true)
            .destroy_with_parent(true)
            .title("Tastenkürzel festlegen")
            .default_width(470)
            .build();
        let body = page();
        win.set_child(Some(&body));
        body.append(&label(shortcuts::ACTIONS[self.index].1, "title"));
        let record = gtk::ToggleButton::with_label("Tastenkombination aufnehmen");
        body.append(&record);
        body.append(&label("Oder wähle die Tasten unten aus. Das geht auch, wenn Plasma eine Taste bereits abfängt.","hint"));
        let mods = gtk::Box::new(Horizontal, 5);
        mods.set_homogeneous(true);
        let old = self.old.get();
        let initial = old.unwrap_or(
            [
                shortcuts::CTRL | shortcuts::SHIFT | shortcuts::PRINT,
                shortcuts::CTRL | shortcuts::ALT | shortcuts::PRINT,
                shortcuts::META | shortcuts::SHIFT | 83,
            ][self.index],
        );
        let switches = shortcuts::MODS.map(|(flag, name)| {
            let b = gtk::ToggleButton::with_label(name);
            b.set_active(initial & flag != 0);
            mods.append(&b);
            (flag, b)
        });
        body.append(&mods);
        let keys = Rc::new(shortcuts::choices());
        let combo =
            gtk::DropDown::from_strings(&keys.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>());
        combo.set_selected(
            keys.iter()
                .position(|(raw, _)| *raw == (initial & !shortcuts::MASK))
                .map_or(gtk::INVALID_LIST_POSITION, |i| i as u32),
        );
        body.append(&combo);
        let message = label("", "hint");
        message.set_max_width_chars(48);
        body.append(&message);
        let controls = gtk::Box::new(Horizontal, 8);
        controls.set_halign(Align::End);
        let cancel = gtk::Button::with_label("Abbrechen");
        let save = gtk::Button::with_label("Übernehmen");
        save.add_css_class("primary");
        controls.append(&cancel);
        controls.append(&save);
        body.append(&controls);
        let weak = win.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close();
            }
        });
        let status = message.clone();
        let submit = save.clone();
        record.connect_toggled(move |r| {
            r.set_label(if r.is_active() {
                "Jetzt Tasten drücken …"
            } else {
                "Tastenkombination aufnehmen"
            });
            status.set_text(if r.is_active() {
                "Esc beendet die Aufnahme."
            } else {
                ""
            });
            submit.set_sensitive(!r.is_active());
        });
        let controller = gtk::EventControllerKey::new();
        controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        let choices = keys.clone();
        let modifiers = switches.clone();
        let list = combo.clone();
        let status = message.clone();
        let weak = win.downgrade();
        controller.connect_key_pressed(move|_,key,_,state|{
            if key==gdk::Key::Escape{
                if record.is_active(){record.set_active(false);}
                else if let Some(w)=weak.upgrade(){w.close();}
                return glib::Propagation::Stop;
            }
            if !record.is_active(){return glib::Propagation::Proceed;}
            if let Some(code)=captured(key,state){
                if let Some(pos)=choices.iter().position(|(r,_)|*r==(code & !shortcuts::MASK)){
                    for (flag,b) in &modifiers{b.set_active(code&flag!=0);}
                    list.set_selected(pos as u32);
                    record.set_active(false);
                    status.set_text(&shortcuts::describe(code));
                }
            }else{
                status.set_text("Drücke eine Funktionstaste, Druck, Pause oder eine Kombination mit Buchstabe, Leertaste oder Ziffer.");
            }
            glib::Propagation::Stop
        });
        win.add_controller(controller);
        let weak = win.downgrade();
        let row = self.clone();
        let info = info.clone();
        let pending = Rc::new(Cell::new(false));
        let blocked = pending.clone();
        win.connect_close_request(move |_| {
            if blocked.get() {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        let form = body.downgrade();
        save.connect_clicked(move |_| {
            let (Some(w), Some(body)) = (weak.upgrade(), form.upgrade()) else {
                return;
            };
            let Some(&(mut code, _)) = keys.get(combo.selected() as usize) else {
                message.set_text("Bitte eine Taste wählen.");
                return;
            };
            for (flag, b) in &switches {
                if b.is_active() {
                    code |= flag;
                }
            }
            if let Err(e) = shortcuts::check(code) {
                message.set_text(&e);
                return;
            }
            if pending.replace(true) {
                return;
            }
            body.set_sensitive(false);
            let row = row.clone();
            let info = info.clone();
            let message = message.clone();
            let pending = pending.clone();
            glib::spawn_future_local(async move {
                let result = shortcuts::assign(row.index, old, Some(code)).await;
                pending.set(false);
                body.set_sensitive(true);
                match result {
                    Ok(()) => {
                        row.display(Ok(Some(code)));
                        info.set_text("Tastenkürzel in KDE gespeichert.");
                        w.close();
                    }
                    Err(e) => message.set_text(&e),
                }
            });
        });
        win.present();
    }
}

fn keys_page(win: &gtk::Window) -> (gtk::Box, gtk::Button) {
    let panel = page();
    panel.append(&label("Tastenkürzel", "title"));
    panel.append(&label("Globale Kurzbefehle", "section"));
    panel.append(&label("KDE startet die gewählte Aktion auch bei geschlossener App. Klicke auf eine Belegung, um sie zu ändern.","hint"));
    let refresh = gtk::Button::with_label("Neu laden");
    let note = label("", "hint");
    note.set_max_width_chars(54);
    let mut rows = Vec::new();
    for (index, (_, title, cmd)) in shortcuts::ACTIONS.into_iter().enumerate() {
        let line = gtk::Box::new(Horizontal, 8);
        line.add_css_class("pref-row");
        let text = gtk::Box::new(Vertical, 5);
        text.set_hexpand(true);
        text.append(&label(title, "caption"));
        let command = label(cmd, "hint");
        command.set_selectable(true);
        text.append(&command);
        line.append(&text);
        let edit = gtk::Button::with_label("Laden …");
        let clear = gtk::Button::from_icon_name("edit-clear-symbolic");
        clear.set_tooltip_text(Some("Tastenkürzel entfernen"));
        for b in [&edit, &clear] {
            b.set_valign(Align::Center);
            b.set_sensitive(false);
            line.append(b);
        }
        panel.append(&line);
        let row = Rc::new(KeyRow {
            index,
            edit,
            clear,
            old: Cell::new(None),
        });
        let weak = row_window(win, &row, &note);
        row.edit.connect_clicked(move |_| weak());
        let weak_row = Rc::downgrade(&row);
        let info = note.clone();
        let weak_panel = panel.downgrade();
        row.clear.connect_clicked(move |_| {
            let (Some(row), Some(page)) = (weak_row.upgrade(), weak_panel.upgrade()) else {
                return;
            };
            page.set_sensitive(false);
            let info = info.clone();
            glib::spawn_future_local(async move {
                match shortcuts::assign(index, row.old.get(), None).await {
                    Ok(()) => {
                        row.display(Ok(None));
                        info.set_text("Tastenkürzel entfernt.");
                    }
                    Err(e) => info.set_text(&e),
                }
                page.set_sensitive(true);
            });
        });
        rows.push(row);
    }
    panel.append(&note);
    refresh.set_halign(Align::Start);
    panel.append(&refresh);
    panel.append(&label("Im Bildeditor", "section"));
    for (title, key) in [
        ("Speichern", "Strg + S"),
        ("Rückgängig", "Strg + Z"),
        ("Wiederholen", "Strg + Y"),
    ] {
        let row = gtk::Box::new(Horizontal, 8);
        let l = label(title, "hint");
        l.set_hexpand(true);
        row.append(&l);
        row.append(&label(key, "caption"));
        panel.append(&row);
    }
    let weak = panel.downgrade();
    refresh.connect_clicked(move|_|{
        let Some(p)=weak.upgrade()else{return;};
        if !p.is_sensitive(){return;}
        p.set_sensitive(false);
        let info=note.clone();
        let rows=rows.clone();
        info.set_text("Frage KDE ab …");
        glib::spawn_future_local(async move{
            match shortcuts::load().await{
                Ok(states)=>{
                    for (row,value) in rows.iter().zip(states){row.display(value);}
                    info.set_text("KDE prüft, ob die Kombination noch frei ist.");
                }
                Err(e)=>{
                    for row in rows{row.edit.set_label("Nicht verfügbar");row.edit.set_sensitive(false);row.clear.set_sensitive(false);}
                    info.set_text(&format!("{e} Alternativ kannst du die Befehle in den KDE-Systemeinstellungen unter „Kurzbefehle“ eintragen."));
                }
            }
            p.set_sensitive(true);
        });
    });
    (panel, refresh)
}

fn row_window(parent: &gtk::Window, row: &Rc<KeyRow>, info: &gtk::Label) -> impl Fn() {
    let win = parent.downgrade();
    let row = Rc::downgrade(row);
    let info = info.clone();
    move || {
        if let (Some(w), Some(r)) = (win.upgrade(), row.upgrade()) {
            r.editor(&w, &info);
        }
    }
}

pub fn show(parent: &gtk::ApplicationWindow, uploads: bool, done: impl Fn() + 'static) {
    let win = gtk::Window::builder()
        .title("Einstellungen · Image Share")
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(850)
        .default_height(700)
        .build();
    let outer = gtk::Box::new(Horizontal, 0);
    win.set_child(Some(&outer));
    let nav = gtk::Box::new(Vertical, 5);
    nav.add_css_class("sidebar");
    nav.set_width_request(195);
    let brand = gtk::Box::new(Horizontal, 10);
    brand.set_margin_start(10);
    brand.set_margin_bottom(20);
    let icon = gtk::Image::from_icon_name("io.github.marvibiene.ImageShare");
    icon.set_pixel_size(28);
    brand.append(&icon);
    brand.append(&label("Einstellungen", "brand"));
    nav.append(&brand);
    outer.append(&nav);
    let stack = gtk::Stack::builder()
        .hexpand(true)
        .vexpand(true)
        .hhomogeneous(false)
        .vhomogeneous(false)
        .build();
    outer.append(&stack);
    let (keys, refresh) = keys_page(&win);
    let services = page();
    services.set_spacing(9);
    if let Err(e) = services::page(&win, &services) {
        services.append(&label("Upload-Dienste", "title"));
        services.append(&label(&e, "hint"));
    }
    let first = if uploads { "upload" } else { "general" };
    let mut group = None;
    for (name, title, icon, content) in [
        (
            "general",
            "Allgemein",
            "preferences-system-symbolic",
            general(),
        ),
        (
            "background",
            "Hintergrund",
            "preferences-system-time-symbolic",
            behavior(),
        ),
        ("keys", "Tastenkürzel", "input-keyboard-symbolic", keys),
        (
            "upload",
            "Upload-Dienste",
            "folder-remote-symbolic",
            services,
        ),
    ] {
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&content)
            .build();
        stack.add_named(&scroll, Some(name));
        let button = gtk::ToggleButton::new();
        button.add_css_class("nav");
        if let Some(ref head) = group {
            button.set_group(Some(head));
        } else {
            group = Some(button.clone());
        }
        let line = gtk::Box::new(Horizontal, 12);
        let image = gtk::Image::from_icon_name(icon);
        image.set_pixel_size(19);
        line.append(&image);
        line.append(&gtk::Label::new(Some(title)));
        button.set_child(Some(&line));
        let stack = stack.clone();
        let refresh = refresh.clone();
        button.connect_toggled(move |b| {
            if b.is_active() {
                stack.set_visible_child_name(name);
                if name == "keys" {
                    refresh.emit_clicked();
                }
            }
        });
        nav.append(&button);
        if name == first {
            button.set_active(true);
        }
    }
    let spacer = gtk::Box::new(Vertical, 0);
    spacer.set_vexpand(true);
    nav.append(&spacer);
    nav.append(&label(
        concat!("Image Share ", env!("CARGO_PKG_VERSION")),
        "destination",
    ));
    let close = gtk::Button::with_label("Schließen");
    close.add_css_class("nav");
    nav.append(&close);
    let weak = win.downgrade();
    close.connect_clicked(move |_| {
        if let Some(w) = weak.upgrade() {
            w.close();
        }
    });
    win.connect_close_request(move |_| {
        done();
        glib::Propagation::Proceed
    });
    win.present();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gdk_to_plasma() {
        use gdk::{Key, ModifierType as M};
        use shortcuts::*;
        assert_eq!(
            captured(Key::Print, M::CONTROL_MASK | M::SHIFT_MASK),
            Some(PRINT | CTRL | SHIFT)
        );
        assert_eq!(captured(Key::s, M::SUPER_MASK), Some(META | 83));
        assert_eq!(captured(Key::F12, M::ALT_MASK), Some(ALT | (F1 + 11)));
        assert_eq!(captured(Key::Escape, M::empty()), None);
    }
}
