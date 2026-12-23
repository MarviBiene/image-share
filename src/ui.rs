mod deletion;
mod expiry;
mod import;
mod tray;
use crate::{
    config::Profiles,
    copies,
    editor::{self, Document, Tool},
    preferences,
    transfer::{self, Shot},
};
use gtk::{
    gdk, gio, glib,
    prelude::*,
    Align,
    Orientation::{Horizontal, Vertical},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

type Handle = Rc<Ui>;
pub struct Ui {
    win: gtk::ApplicationWindow,
    root: gtk::Box,
    stack: gtk::Stack,
    history: gtk::Box,
    heading: gtk::Label,
    area: gtk::DrawingArea,
    actual: gtk::ToggleButton,
    active: gtk::Label,
    status: gtk::Label,
    link: gtk::Entry,
    save: gtk::Button,
    undo: gtk::Button,
    redo: gtk::Button,
    upload: gtk::Button,
    doc: RefCell<Option<Document>>,
    busy: Cell<bool>,
    settings_open: Cell<bool>,
    resident: Cell<bool>,
    tray_ready: Cell<bool>,
    cleaning: Cell<bool>,
    tool: Cell<Tool>,
    color: gtk::DropDown,
    width: gtk::SpinButton,
    text: gtk::Entry,
    font_size: gtk::SpinButton,
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .wrap(true)
        .build();
    l.add_css_class(class);
    l
}
fn action(text: &str, icon: &str) -> gtk::Button {
    let row = gtk::Box::new(Horizontal, 9);
    row.append(&gtk::Image::from_icon_name(icon));
    row.append(&gtk::Label::new(Some(text)));
    let b = gtk::Button::builder().child(&row).build();
    b.add_css_class("nav");
    b
}
fn listen(b: &gtk::Button, ui: &Handle, f: impl Fn(&Handle) + 'static) {
    let weak = Rc::downgrade(ui);
    b.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            f(&ui);
        }
    });
}
fn scroll(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build()
}
impl Ui {
    pub fn new(app: &gtk::Application) -> Handle {
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().unwrap(),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        let win = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Image Share")
            .default_width(1030)
            .default_height(680)
            .icon_name("io.github.marvibiene.ImageShare")
            .build();
        let root = gtk::Box::new(Horizontal, 0);
        win.set_child(Some(&root));
        let side = gtk::Box::new(Vertical, 5);
        side.add_css_class("sidebar");
        side.set_width_request(215);
        let brand = gtk::Box::new(Horizontal, 9);
        let icon = gtk::Image::from_icon_name("io.github.marvibiene.ImageShare");
        icon.set_pixel_size(32);
        brand.append(&icon);
        brand.append(&label("Image Share", "brand"));
        side.append(&brand);
        let region = action("Bereich", "edit-select-all-symbolic");
        region.add_css_class("primary");
        let full = action("Vollbild", "video-display-symbolic");
        let recent = action("Verlauf", "document-open-recent-symbolic");
        let folder = action("Screenshot-Ordner", "folder-open-symbolic");
        let settings = action("Einstellungen", "preferences-system-symbolic");
        side.append(&label("AUFNEHMEN", "group"));
        side.append(&region);
        side.append(&full);
        side.append(&label("BIBLIOTHEK", "group"));
        side.append(&recent);
        side.append(&folder);
        let spacer = gtk::Box::new(Vertical, 0);
        spacer.set_vexpand(true);
        side.append(&spacer);
        side.append(&label("UPLOAD-DIENST", "group"));
        let active = label("Nur lokal", "destination");
        active.set_max_width_chars(21);
        active.set_lines(3);
        active.set_ellipsize(gtk::pango::EllipsizeMode::End);
        side.append(&active);
        side.append(&settings);
        root.append(&side);
        let content = gtk::Box::new(Vertical, 12);
        content.add_css_class("pad");
        content.set_hexpand(true);
        let stack = gtk::Stack::builder().vexpand(true).build();
        let home = gtk::Box::new(Vertical, 12);
        let header = gtk::Box::new(Horizontal, 10);
        let title = label("Aufnahmen", "title");
        title.set_hexpand(true);
        header.append(&title);
        let by_link = gtk::Button::with_label("Per Link löschen …");
        by_link.set_tooltip_text(Some("Ältere Serverkopie über den Freigabelink entfernen"));
        header.append(&by_link);
        home.append(&header);
        let path = label(&editor::folder().display().to_string(), "hint");
        path.set_selectable(true);
        path.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        home.append(&path);
        home.append(&label(
            "Bild hier ablegen, um es zu bearbeiten oder hochzuladen.",
            "hint",
        ));
        let history = gtk::Box::new(Vertical, 5);
        home.append(&scroll(&history));
        stack.add_named(&home, Some("history"));
        let edit = gtk::Box::new(Vertical, 12);
        let heading = label("Bild bearbeiten", "title");
        heading.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        edit.append(&heading);
        let toolbar = gtk::Box::new(Horizontal, 6);
        let pen = gtk::ToggleButton::with_label("Stift");
        let black = gtk::ToggleButton::with_label("Schwärzen");
        let white = gtk::ToggleButton::with_label("Weiß abdecken");
        let arrow = gtk::ToggleButton::with_label("Pfeil");
        let text_tool = gtk::ToggleButton::with_label("Text");
        let crop = gtk::ToggleButton::with_label("Zuschneiden");
        for b in [&arrow, &text_tool, &crop] {
            b.set_group(Some(&pen));
        }
        black.set_group(Some(&pen));
        white.set_group(Some(&pen));
        pen.set_active(true);
        for button in [&pen, &arrow, &text_tool, &black, &white, &crop] {
            toolbar.append(button);
        }
        let color =
            gtk::DropDown::from_strings(&["Rot", "Blau", "Grün", "Gelb", "Schwarz", "Weiß"]);
        let width = gtk::SpinButton::with_range(1., 60., 1.);
        width.set_value(5.);
        width.set_tooltip_text(Some("Strichstärke in Pixeln"));
        let row = gtk::ScrolledWindow::builder()
            .child(&toolbar)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .build();
        edit.append(&row);
        let toolbar = gtk::Box::new(Horizontal, 6);
        let text = gtk::Entry::builder()
            .placeholder_text("Text eingeben, dann ins Bild klicken")
            .max_length(400)
            .hexpand(true)
            .visible(false)
            .build();
        let font_size = gtk::SpinButton::with_range(8., 240., 1.);
        font_size.set_value(32.);
        font_size.set_visible(false);
        font_size.set_tooltip_text(Some("Schriftgröße in Pixeln"));
        toolbar.append(&text);
        toolbar.append(&font_size);
        toolbar.append(&color);
        toolbar.append(&width);
        let undo = gtk::Button::from_icon_name("edit-undo-symbolic");
        undo.set_tooltip_text(Some("Rückgängig (Strg+Z)"));
        let redo = gtk::Button::from_icon_name("edit-redo-symbolic");
        redo.set_tooltip_text(Some("Wiederholen (Strg+Y)"));
        toolbar.append(&undo);
        toolbar.append(&redo);
        let actual = gtk::ToggleButton::with_label("1∶1");
        actual.set_tooltip_text(Some("In Originalgröße anzeigen"));
        toolbar.append(&actual);
        let tools = gtk::ScrolledWindow::builder()
            .child(&toolbar)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .build();
        edit.append(&tools);
        let area = gtk::DrawingArea::builder()
            .vexpand(true)
            .hexpand(true)
            .content_height(180)
            .build();
        area.set_focusable(true);
        area.set_cursor_from_name(Some("crosshair"));
        area.add_css_class("canvas");
        let viewport = gtk::ScrolledWindow::builder()
            .child(&area)
            .vexpand(true)
            .min_content_height(180)
            .build();
        edit.append(&viewport);
        let bottom = gtk::Box::new(Horizontal, 8);
        let hint = label(
            "Speichern und Hochladen übernehmen die Änderungen in die lokale PNG-Datei.",
            "hint",
        );
        hint.set_hexpand(true);
        hint.set_max_width_chars(48);
        bottom.append(&hint);
        let save = gtk::Button::with_label("Speichern");
        let upload = gtk::Button::with_label("Hochladen");
        upload.add_css_class("primary");
        bottom.append(&save);
        bottom.append(&upload);
        edit.append(&bottom);
        stack.add_named(&edit, Some("editor"));
        content.append(&stack);
        let link = gtk::Entry::builder().editable(false).visible(false).build();
        link.set_secondary_icon_name(Some("edit-copy-symbolic"));
        link.set_secondary_icon_tooltip_text(Some("Link kopieren"));
        link.connect_icon_press(|e, _| e.clipboard().set_text(&e.text()));
        content.append(&link);
        let status = label(
            "Bereit. Neue Aufnahmen werden im Screenshot-Ordner gespeichert.",
            "status",
        );
        status.set_max_width_chars(72);
        content.append(&status);
        root.append(&content);
        let ui = Rc::new(Self {
            win,
            root,
            stack,
            history,
            heading,
            area,
            actual,
            active,
            status,
            link,
            save,
            undo,
            redo,
            upload,
            doc: RefCell::new(None),
            busy: Cell::new(false),
            settings_open: Cell::new(false),
            resident: Cell::new(false),
            tray_ready: Cell::new(false),
            cleaning: Cell::new(false),
            tool: Cell::new(Tool::Pen),
            color,
            width,
            text,
            font_size,
        });
        for (button, tool) in [
            (pen, Tool::Pen),
            (black, Tool::Black),
            (white, Tool::White),
            (arrow, Tool::Arrow),
            (text_tool, Tool::Text),
            (crop, Tool::Crop),
        ] {
            let weak = Rc::downgrade(&ui);
            button.connect_toggled(move |b| {
                if b.is_active() {
                    if let Some(u) = weak.upgrade() {
                        u.select_tool(tool);
                    }
                }
            });
        }
        listen(&region, &ui, |u| u.start(false, false));
        listen(&full, &ui, |u| u.start(false, true));
        listen(&by_link, &ui, |u| u.by_link());
        listen(&recent, &ui, |u| u.leave(|u| u.gallery()));
        listen(&folder, &ui, |u| {
            let path = editor::folder();
            if let Err(e) = std::fs::create_dir_all(&path) {
                u.status.set_text(&e.to_string());
                return;
            }
            if let Err(e) = gio::AppInfo::launch_default_for_uri(
                &gio::File::for_path(path).uri(),
                None::<&gio::AppLaunchContext>,
            ) {
                u.status.set_text(&e.to_string());
            }
        });
        listen(&settings, &ui, |u| u.settings(false));
        listen(&ui.save, &ui, Self::save);
        listen(&ui.upload, &ui, |u| u.manual_upload());
        listen(&ui.undo, &ui, |u| u.modify(Document::undo));
        listen(&ui.redo, &ui, |u| u.modify(Document::redo));
        let weak = Rc::downgrade(&ui);
        ui.actual.connect_toggled(move |b| {
            if let Some(u) = weak.upgrade() {
                let (w, h) = u
                    .doc
                    .borrow()
                    .as_ref()
                    .filter(|_| b.is_active())
                    .map(Document::size)
                    .unwrap_or((0., 180.));
                u.area.set_content_width(w as i32);
                u.area.set_content_height(h as i32);
            }
        });
        ui.bind_canvas();
        ui.drops();
        ui.schedule();
        if let Some(bus) = app.dbus_connection() {
            if let Err(e) = ui.tray(&bus) {
                ui.status
                    .set_text(&format!("Infobereich nicht verfügbar. {e}"));
            }
        }
        let weak = Rc::downgrade(&ui);
        ui.win.connect_close_request(move |_| {
            if let Some(u) = weak.upgrade() {
                if !u.busy.get() && !u.settings_open.get() {
                    if u.tray_ready.get() && crate::policy::Policy::load().is_ok_and(|p| p.hide) {
                        u.resident.set(true);
                        u.win.set_visible(false);
                    } else if !u.cleaning.get() {
                        u.leave(|u| u.quit());
                    } else {
                        u.status
                            .set_text("Löschung läuft. Bitte anschließend beenden.");
                    }
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        ui.refresh_profile();
        ui
    }
    fn select_tool(&self, tool: Tool) {
        self.tool.set(tool);
        self.width.set_visible(tool != Tool::Text);
        self.width
            .set_sensitive(matches!(tool, Tool::Pen | Tool::Arrow));
        self.color
            .set_sensitive(matches!(tool, Tool::Pen | Tool::Text | Tool::Arrow));
        self.text.set_visible(tool == Tool::Text);
        self.font_size.set_visible(tool == Tool::Text);
        if tool == Tool::Text {
            self.text.grab_focus();
        }
        let hint = match tool {
            Tool::Pen => "Mit gedrückter Maustaste zeichnen.",
            Tool::Arrow => "Vom Anfang zur Pfeilspitze ziehen.",
            Tool::Text => "Text eingeben und die linke obere Ecke im Bild anklicken.",
            Tool::Crop => {
                "Rechteck aufziehen und loslassen. Strg+Z macht den Zuschnitt rückgängig."
            }
            _ => "Rechteck zum Abdecken aufziehen. Du kannst auch am grauen Rand beginnen.",
        };
        self.status.set_text(hint);
    }
    fn bind_canvas(self: &Handle) {
        let weak = Rc::downgrade(self);
        self.area.set_draw_func(move |_, c, w, h| {
            if let Some(u) = weak.upgrade() {
                if let Some(doc) = u.doc.borrow().as_ref() {
                    if let Err(e) = doc.draw(c, (w as f64, h as f64)) {
                        u.status.set_text(&e.to_string());
                    }
                }
            }
        });
        let drag = gtk::GestureDrag::new();
        let weak = Rc::downgrade(self);
        drag.connect_drag_begin(move |_, x, y| {
            if let Some(u) = weak.upgrade() {
                let colors = [
                    (0.95, 0.12, 0.14),
                    (0., 0.44, 1.),
                    (0., 0.78, 0.35),
                    (1., 0.8, 0.),
                    (0., 0., 0.),
                    (1., 1., 1.),
                ];
                let rgb = colors[u.color.selected() as usize];
                if u.tool.get() == Tool::Text {
                    let text = u.text.text();
                    if text.trim().is_empty() {
                        u.text.grab_focus();
                        u.status.set_text("Bitte zuerst den Text eingeben.");
                        return;
                    }
                    u.area.grab_focus();
                    u.modify(|d| d.text(u.view(), (x, y), &text, rgb, u.font_size.value()));
                } else {
                    u.modify(|d| d.begin(u.view(), (x, y), u.tool.get(), rgb, u.width.value()));
                }
            }
        });
        let handler = |end: bool| {
            let weak = Rc::downgrade(self);
            move |drag: &gtk::GestureDrag, dx: f64, dy: f64| {
                if let (Some(u), Some((x, y))) = (weak.upgrade(), drag.start_point()) {
                    u.modify(|d| d.update(u.view(), (x + dx, y + dy), end));
                }
            }
        };
        drag.connect_drag_update(handler(false));
        drag.connect_drag_end(handler(true));
        self.area.add_controller(drag);
        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            if let Some(u) = weak.upgrade() {
                if state.contains(gdk::ModifierType::CONTROL_MASK)
                    && !u.busy.get()
                    && u.doc.borrow().is_some()
                {
                    match key {
                        gdk::Key::z => u.modify(Document::undo),
                        gdk::Key::y => u.modify(Document::redo),
                        gdk::Key::s => u.save(),
                        _ => return glib::Propagation::Proceed,
                    }
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
        self.win.add_controller(keys);
    }
    fn view(&self) -> (f64, f64) {
        (self.area.width() as f64, self.area.height() as f64)
    }
    fn dirty(&self) -> bool {
        self.doc.borrow().as_ref().is_some_and(Document::dirty)
    }
    fn modify(&self, apply: impl FnOnce(&mut Document)) {
        if let Some(doc) = self.doc.borrow_mut().as_mut() {
            let before = doc.size();
            apply(doc);
            let (w, h) = doc.size();
            if before != (w, h) {
                self.heading
                    .set_text(&format!("Bild bearbeiten   ·   {w} × {h}"));
                if self.actual.is_active() {
                    self.area.set_content_width(w as i32);
                    self.area.set_content_height(h as i32);
                }
            }
            self.save.set_sensitive(doc.dirty());
            self.undo.set_sensitive(doc.dirty());
            self.redo.set_sensitive(doc.can_redo());
            if doc.dirty() && gtk::prelude::WidgetExt::is_visible(&self.link) {
                self.link.set_visible(false);
                self.status.set_text(
                    "Änderungen sind lokal. Bereits hochgeladene Bilder bleiben unverändert.",
                );
            }
        }
        self.area.queue_draw();
    }
    fn leave(self: &Handle, next: impl FnOnce(&Handle) + 'static) {
        if !self.dirty() {
            next(self);
            return;
        }
        if !self.win.is_visible() {
            self.win.present();
        }
        let u = self.clone();
        let dialog = gtk::AlertDialog::builder()
            .message("Änderungen speichern?")
            .detail("Beim Verwerfen bleibt die zuletzt gespeicherte Datei erhalten.")
            .buttons(["Abbrechen", "Verwerfen", "Speichern"])
            .cancel_button(0)
            .default_button(2)
            .build();
        self.lock(true);
        glib::spawn_future_local(async move {
            let answer = dialog.choose_future(Some(&u.win)).await;
            u.lock(false);
            match answer {
                Ok(2) => {
                    u.save();
                    if !u.dirty() {
                        next(&u);
                    }
                }
                Ok(1) => {
                    u.modify(|d| {
                        while d.dirty() {
                            d.undo()
                        }
                    });
                    next(&u);
                }
                _ => {}
            }
        });
    }
    fn save(self: &Handle) {
        let result = self.doc.borrow_mut().as_mut().map(Document::save);
        match result {
            Some(Ok(_)) => {
                self.modify(|_| {});
                self.status.set_text("Änderungen lokal gespeichert.");
            }
            Some(Err(e)) => self.status.set_text(&e),
            None => {}
        }
    }
    fn refresh_profile(&self) {
        let name = match Profiles::load() {
            Ok(p) => p
                .selected()
                .map(|s| {
                    format!(
                        "{}\n{}",
                        s.base,
                        if s.quick {
                            "Sofort-Upload aktiv"
                        } else {
                            "Manuell"
                        }
                    )
                })
                .unwrap_or_else(|| "Nur lokal".into()),
            Err(e) => {
                self.status.set_text(&e);
                "Konfiguration prüfen".into()
            }
        };
        self.active.set_text(&name);
        self.active.set_tooltip_text(Some(&name));
    }
    fn settings(self: &Handle, uploads: bool) {
        if self.settings_open.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        preferences::show(&self.win, uploads, move || {
            if let Some(u) = weak.upgrade() {
                u.settings_open.set(false);
                u.refresh_profile();
                if u.doc.borrow().is_none() {
                    u.gallery();
                }
            }
        });
    }
    pub fn show(self: &Handle) {
        if self.doc.borrow().is_none() && !self.busy.get() {
            self.gallery();
        }
        self.win.present();
    }
    pub fn background(&self) {
        // GtkApplication keeps the attached main window alive while hidden.
        self.resident.set(true);
    }
    fn finish_hidden(&self) {
        if self.resident.get()
            || self.cleaning.get()
            || (self.tray_ready.get() && crate::policy::Policy::load().is_ok_and(|p| p.hide))
        {
            self.doc.replace(None);
            self.link.set_text("");
            self.link.set_visible(false);
        } else {
            self.quit();
        }
    }
    fn quit(&self) {
        if let Some(app) = self.win.application() {
            app.quit();
        }
    }
    fn lock(&self, busy: bool) {
        self.busy.set(busy);
        self.root.set_sensitive(!busy);
    }
    fn gallery(self: &Handle) {
        self.doc.replace(None);
        self.link.set_visible(false);
        self.stack.set_visible_child_name("history");
        while let Some(w) = self.history.first_child() {
            self.history.remove(&w);
        }
        let (paths, incomplete) = copies::history();
        if paths.is_empty() {
            let welcome = gtk::Box::new(Vertical, 12);
            welcome.set_valign(Align::Center);
            welcome.set_vexpand(true);
            let image = gtk::Image::from_icon_name("camera-photo-symbolic");
            image.set_pixel_size(56);
            image.add_css_class("hint");
            welcome.append(&image);
            let title = label("Deine erste Aufnahme", "brand");
            title.set_halign(Align::Center);
            welcome.append(&title);
            let info=label("Wähle einen Bereich oder den ganzen Bildschirm.\nZum Speichern brauchst du keinen Upload-Dienst.","hint");
            info.set_halign(Align::Center);
            info.set_justify(gtk::Justification::Center);
            welcome.append(&info);
            let b = gtk::Button::with_label("Bereich aufnehmen");
            b.set_halign(Align::Center);
            b.add_css_class("primary");
            listen(&b, self, |u| u.start(false, false));
            welcome.append(&b);
            self.history.append(&welcome);
            self.status.set_text("Keine Aufnahmen im Verlauf.");
        } else {
            self.status
                .set_text("Wähle eine Aufnahme zum Bearbeiten oder Hochladen.");
            self.page(Rc::new(paths), 0);
        }
        if incomplete {
            self.status.set_text("Einige Upload-Einträge konnten nicht gelesen werden. Der Verlauf ist unvollständig.");
        }
    }
    fn page(self: &Handle, paths: Rc<copies::History>, offset: usize) {
        const PAGE: usize = 12;
        let policy = crate::policy::Policy::load().unwrap_or_default();
        for (path, entry) in paths.iter().skip(offset).take(PAGE) {
            let row = gtk::Box::new(Horizontal, 15);
            if entry.local.is_some() {
                let thumb = gtk::Picture::new();
                thumb.set_size_request(114, 66);
                thumb.set_content_fit(gtk::ContentFit::Contain);
                thumb.add_css_class("thumbnail");
                row.append(&thumb);
                let file = path.clone();
                let picture = thumb.downgrade();
                glib::idle_add_local_once(move || {
                    if let Some(pic) = picture.upgrade() {
                        if let Ok(p) =
                            gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(&file, 228, 132, true)
                        {
                            pic.set_paintable(Some(&gdk::Texture::for_pixbuf(&p)));
                        }
                    }
                });
            } else {
                let cloud = gtk::Image::from_icon_name("folder-remote-symbolic");
                cloud.set_pixel_size(32);
                cloud.set_size_request(114, 66);
                row.append(&cloud);
            }
            let desc = gtk::Box::new(Vertical, 4);
            desc.set_hexpand(true);
            desc.set_valign(Align::Center);
            let name = path.file_stem().unwrap().to_string_lossy();
            let mut pieces = name.trim_start_matches("ImageShare_").split('_');
            let date = pieces.next().unwrap_or_default();
            let time = pieces.next().unwrap_or_default();
            desc.append(&label(
                &format!("{date}    {}", time.replace('-', ":")),
                "caption",
            ));
            let mut info = if entry.local.is_some() {
                format!(
                    "PNG   ·   {} KiB",
                    path.metadata().map_or(0, |m| m.len().div_ceil(1024))
                )
            } else {
                "Lokal nicht vorhanden".into()
            };
            match entry.remotes.len() {
                0 => {}
                1 => info.push_str("   ·   1 Upload"),
                n => info.push_str(&format!("   ·   {n} Uploads")),
            }
            desc.append(&label(&info, "hint"));
            if let Some(deadline) = entry
                .remotes
                .iter()
                .filter_map(|r| r.deadline_time(&policy).map(|t| (t, r)))
                .min_by_key(|(t, _)| *t)
                .and_then(|(_, r)| r.expires(&policy))
            {
                desc.append(&label(&deadline, "hint"));
            }
            row.append(&desc);
            let line = gtk::Box::new(Horizontal, 8);
            if entry.local.is_some() {
                row.append(&gtk::Image::from_icon_name("go-next-symbolic"));
                let b = gtk::Button::builder().child(&row).hexpand(true).build();
                b.add_css_class("item");
                let path = path.clone();
                listen(&b, self, move |u| match Document::open(path.clone()) {
                    Ok(doc) => u.edit(doc),
                    Err(e) => u.status.set_text(&e),
                });
                line.append(&b);
            } else {
                row.set_hexpand(true);
                line.append(&row);
            }
            if !entry.remotes.is_empty() {
                let copy = self.copy_button(entry);
                copy.set_valign(Align::Center);
                line.append(&copy);
            }
            let trash = gtk::Button::from_icon_name("user-trash-symbolic");
            trash.set_tooltip_text(Some("Kopien zum Löschen auswählen …"));
            trash.set_valign(Align::Center);
            let item = entry.clone();
            listen(&trash, self, move |u| u.choose_copies(&item));
            line.append(&trash);
            self.history.append(&line);
        }
        if paths.len() > offset + PAGE {
            let more = gtk::Button::with_label("Weitere Aufnahmen");
            let weak = Rc::downgrade(self);
            more.connect_clicked(move |b| {
                if let Some(u) = weak.upgrade() {
                    u.history.remove(b);
                    u.page(paths.clone(), offset + PAGE);
                }
            });
            self.history.append(&more);
        }
    }
    fn edit(&self, doc: Document) {
        let (w, h) = doc.size();
        self.heading
            .set_text(&format!("Bild bearbeiten   ·   {w} × {h}"));
        self.heading
            .set_tooltip_text(Some(&doc.path.display().to_string()));
        self.link.set_visible(false);
        self.actual.set_active(false);
        self.text.set_text("");
        self.doc.replace(Some(doc));
        self.modify(|_| {});
        self.stack.set_visible_child_name("editor");
        while let Some(w) = self.history.first_child() {
            self.history.remove(&w);
        }
        self.status
            .set_text("Lokal gespeichert. Wähle oben ein Werkzeug zum Bearbeiten.");
    }
    pub fn start(self: &Handle, shortcut: bool, full: bool) {
        if self.busy.get() || self.settings_open.get() {
            return;
        }
        self.leave(move |ui| {
            let background = shortcut && !ui.win.is_visible();
            ui.lock(true);
            ui.win.set_visible(false);
            let u = ui.clone();
            glib::spawn_future_local(async move {
                glib::timeout_future(Duration::from_millis(220)).await;
                let result = gio::spawn_blocking(move || Shot::capture(full))
                    .await
                    .unwrap_or_else(|_| Err("Aufnahme fehlgeschlagen.".into()))
                    .and_then(|s| s.map(|s| Document::from_capture(&s.path)).transpose());
                u.lock(false);
                match result {
                    Ok(Some(doc)) => {
                        u.edit(doc);
                        match Profiles::load() {
                            Ok(p) => match p.selected() {
                                Some(cfg) if cfg.quick => u.upload(cfg.clone(), background),
                                _ => u.show(),
                            },
                            Err(e) => {
                                u.show();
                                u.status.set_text(&format!("Nur lokal gespeichert. {e}"));
                            }
                        }
                    }
                    Ok(None) if background => u.finish_hidden(),
                    Ok(None) => {
                        u.show();
                        u.status.set_text("Keine Aufnahme übernommen.");
                    }
                    Err(e) => {
                        u.show();
                        u.status.set_text(&e);
                    }
                }
            });
        });
    }

    fn manual_upload(self: &Handle) {
        let cfg = match Profiles::load() {
            Ok(p) => match p.selected() {
                Some(s) => s.clone(),
                _ => {
                    self.show();
                    self.settings(true);
                    return;
                }
            },
            Err(e) => {
                self.show();
                self.status.set_text(&e);
                return;
            }
        };
        self.upload(cfg, false);
    }

    fn upload(self: &Handle, cfg: crate::config::Settings, background: bool) {
        // Use the rendered bytes directly, never reopen the original file for transfer.
        let result = self
            .doc
            .borrow_mut()
            .as_mut()
            .map(|d| d.save().map(|png| (d.path.clone(), png)));
        let (local, bytes) = match result {
            Some(Ok(pair)) => pair,
            Some(Err(e)) => {
                self.show();
                self.status.set_text(&e);
                return;
            }
            None => return,
        };
        self.modify(|_| {});
        self.lock(true);
        self.link.set_visible(false);
        self.status.set_text("Lade über SFTP hoch …");
        let u = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let shot = Shot::from_png(&bytes)?;
                let name = transfer::upload(&cfg, &shot)?;
                let saved = copies::remember(&local, &cfg, &name);
                Ok::<_, String>((cfg.link(&name), saved))
            })
            .await
            .unwrap_or_else(|_| Err("Upload abgebrochen.".into()));
            match result {
                Ok((url, saved)) => {
                    u.link.set_text(&url);
                    u.link.set_visible(true);
                    let copied = klipper(&url).await;
                    if let Err(e) = saved {
                        u.win.present();
                        if !copied {
                            u.win.clipboard().set_text(&url);
                        }
                        u.status.set_text(&format!("Hochgeladen, aber der Verlauf konnte nicht gespeichert werden. Link zum Löschen aufbewahren. {e}"));
                    } else if copied {
                        u.status
                            .set_text("Hochgeladen. Der Link ist in der Zwischenablage.");
                        if background {
                            let note = gio::Notification::new("Link kopiert");
                            note.set_body(Some("Das Bildschirmfoto wurde hochgeladen."));
                            if let Some(app) = u.win.application() {
                                app.send_notification(Some("upload"), &note);
                            }
                            u.finish_hidden();
                        } else {
                            u.win.present();
                        }
                    } else {
                        u.win.present();
                        u.win.clipboard().set_text(&url);
                        u.status.set_text("Hochgeladen. Klipper ist nicht erreichbar. Falls nötig, kopiere den Link oben.");
                    }
                }
                Err(e) => {
                    u.win.present();
                    u.status.set_text(&format!("Bild lokal gespeichert. {e}"));
                }
            }
            u.lock(false);
        });
    }
}
// Klipper keeps the URL even after a shortcut invocation exits.
async fn klipper(url: &str) -> bool {
    let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else {
        return false;
    };
    bus.call_future(
        Some("org.kde.klipper"),
        "/klipper",
        "org.kde.klipper.klipper",
        "setClipboardContents",
        Some(&(url,).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        2000,
    )
    .await
    .is_ok()
}
