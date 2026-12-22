use crate::{
    config::Settings,
    transfer::{self, Shot},
};
use gtk::{
    gdk, gio, glib,
    prelude::*,
    Align,
    Orientation::{Horizontal, Vertical},
};
use std::{cell::Cell, rc::Rc, time::Duration};

pub struct Ui {
    win: gtk::ApplicationWindow,
    form: gtk::Box,
    server: gtk::Entry,
    folder: gtk::Entry,
    base: gtk::Entry,
    quick: gtk::Switch,
    status: gtk::Label,
    link: gtk::Entry,
    busy: Cell<bool>,
}

fn label(text: &str, class: &str) -> gtk::Label {
    let widget = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .build();
    widget.add_css_class(class);
    widget
}

fn field(parent: &gtk::Box, title: &str, placeholder: &str, value: &str) -> gtk::Entry {
    let entry = gtk::Entry::builder()
        .placeholder_text(placeholder)
        .text(value)
        .hexpand(true)
        .build();
    let caption = label(title, "caption");
    caption.set_mnemonic_widget(Some(&entry));
    parent.append(&caption);
    parent.append(&entry);
    entry
}

impl Ui {
    pub fn new(app: &gtk::Application) -> Rc<Self> {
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
            .default_width(510)
            .icon_name("io.github.marvibiene.ImageShare")
            .build();
        let outer = gtk::Box::new(Vertical, 12);
        outer.add_css_class("outer");
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(720)
            .child(&outer)
            .build();
        win.set_child(Some(&scroll));
        let form = gtk::Box::new(Vertical, 12);
        outer.append(&form);
        let heading = gtk::Box::new(Horizontal, 12);
        let icon = gtk::Image::from_icon_name("io.github.marvibiene.ImageShare");
        icon.set_pixel_size(44);
        heading.append(&icon);
        let titles = gtk::Box::new(Vertical, 2);
        titles.append(&label("Image Share", "title"));
        titles.append(&label("Bildschirmfotos auf deinem Server teilen", "muted"));
        heading.append(&titles);
        form.append(&heading);
        let capture = gtk::Button::with_label("Bereich aufnehmen");
        capture.add_css_class("capture");
        form.append(&capture);
        let panel = gtk::Box::new(Vertical, 6);
        panel.add_css_class("panel");
        form.append(&panel);
        let (cfg, msg) = match Settings::load() {
            Ok(c) if c.destination.is_empty() => (c, "Trage zuerst dein SFTP-Ziel ein.".to_owned()),
            Ok(c) => (c, "Bereit für eine Aufnahme.".to_owned()),
            Err(e) => (
                Settings::default(),
                format!("Einstellungen nicht geladen. {e}"),
            ),
        };
        let server = field(
            &panel,
            "SFTP-Ziel",
            "benutzer@server oder SSH-Alias",
            &cfg.destination,
        );
        let folder = field(
            &panel,
            "Ordner auf dem Server",
            "/var/www/bilder",
            &cfg.directory,
        );
        let base = field(
            &panel,
            "Öffentliche HTTPS-Adresse",
            "https://bilder.example.org/",
            &cfg.base,
        );
        panel.append(&label(
            "SSH-Schlüssel und Port übernimmt Image Share aus deiner OpenSSH-Konfiguration.",
            "muted",
        ));
        let row = gtk::Box::new(Horizontal, 14);
        let text = gtk::Box::new(Vertical, 2);
        text.set_hexpand(true);
        text.append(&label("Sofort hochladen", "caption"));
        text.append(&label(
            "Nach der Auswahl die Vorschau überspringen.",
            "muted",
        ));
        row.append(&text);
        let quick = gtk::Switch::builder()
            .active(cfg.quick)
            .valign(Align::Center)
            .build();
        row.append(&quick);
        form.append(&row);
        let actions = gtk::Box::new(Horizontal, 10);
        actions.set_homogeneous(true);
        let test = gtk::Button::with_label("Verbindung testen");
        let save = gtk::Button::with_label("Speichern");
        actions.append(&test);
        actions.append(&save);
        form.append(&actions);
        let status = label(&msg, "status");
        status.set_max_width_chars(55);
        outer.append(&status);
        let link = gtk::Entry::builder().editable(false).visible(false).build();
        link.set_secondary_icon_name(Some("edit-copy-symbolic"));
        link.set_secondary_icon_tooltip_text(Some("Link kopieren"));
        link.connect_icon_press(|entry, _| entry.clipboard().set_text(&entry.text()));
        outer.append(&link);
        let ui = Rc::new(Self {
            win,
            form,
            server,
            folder,
            base,
            quick,
            status,
            link,
            busy: Cell::new(false),
        });
        let weak = Rc::downgrade(&ui);
        capture.connect_clicked(move |_| {
            if let Some(u) = weak.upgrade() {
                u.start(false);
            }
        });
        let weak = Rc::downgrade(&ui);
        save.connect_clicked(move |_| {
            if let Some(u) = weak.upgrade() {
                match u.settings().save() {
                    Ok(()) => u.status.set_text("Einstellungen gespeichert."),
                    Err(e) => u.status.set_text(&e),
                }
            }
        });
        let weak = Rc::downgrade(&ui);
        test.connect_clicked(move |_| {
            if let Some(u) = weak.upgrade() {
                u.test();
            }
        });
        let weak = Rc::downgrade(&ui);
        ui.win.connect_close_request(move |_| {
            if weak.upgrade().is_some_and(|u| u.busy.get()) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        ui
    }

    fn settings(&self) -> Settings {
        Settings {
            destination: self.server.text().trim().into(),
            directory: self.folder.text().trim().into(),
            base: self.base.text().trim().into(),
            quick: self.quick.is_active(),
        }
    }
    pub fn show(&self) {
        self.win.present();
    }
    fn lock(&self, busy: bool) {
        self.busy.set(busy);
        self.form.set_sensitive(!busy);
        if busy {
            self.link.set_visible(false);
        }
    }
    fn test(self: Rc<Self>) {
        let cfg = self.settings();
        if let Err(e) = cfg.validate() {
            self.status.set_text(&e);
            return;
        }
        self.lock(true);
        self.status
            .set_text("Verbindung und Ordner werden geprüft …");
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || transfer::test_connection(&cfg)).await;
            let msg = match result {
                Ok(Ok(())) => {
                    "Ordner erreichbar. Schreibzugriff und HTTPS wurden nicht geprüft.".into()
                }
                Ok(Err(e)) => e,
                Err(_) => "Test abgebrochen.".into(),
            };
            self.status.set_text(&msg);
            self.lock(false);
        });
    }
    pub fn start(self: &Rc<Self>, shortcut: bool) {
        if self.busy.get() {
            return;
        }
        let cfg = if shortcut {
            Settings::load()
        } else {
            Ok(self.settings())
        };
        let cfg = match cfg.and_then(|s| {
            s.validate()?;
            Ok(s)
        }) {
            Ok(c) => c,
            Err(e) => {
                self.show();
                self.status.set_text(&e);
                return;
            }
        };
        let background = shortcut && !self.win.is_visible();
        self.lock(true);
        self.win.set_visible(false);
        self.status.set_text("Aufnahme läuft …");
        let ui = self.clone();
        glib::spawn_future_local(async move {
            glib::timeout_future(Duration::from_millis(220)).await;
            let outcome = ui.capture(cfg).await;
            match outcome {
                Ok(Some(url)) => {
                    ui.link.set_text(&url);
                    ui.link.set_visible(true);
                    let copied = klipper(&url).await;
                    if !copied {
                        ui.show();
                        ui.win.clipboard().set_text(&url);
                        ui.status.set_text("Hochgeladen. Klipper ist nicht erreichbar. Falls nötig, kopiere den Link unten.");
                    } else {
                        ui.status
                            .set_text("Hochgeladen. Der Link ist in der Zwischenablage.");
                        if background {
                            let note = gio::Notification::new("Link kopiert");
                            note.set_body(Some("Das Bildschirmfoto wurde hochgeladen."));
                            ui.win
                                .application()
                                .unwrap()
                                .send_notification(Some("upload"), &note);
                            ui.win.application().unwrap().quit();
                        } else {
                            ui.show();
                        }
                    }
                }
                Ok(None) => {
                    ui.status
                        .set_text("Keine Aufnahme übernommen. Es wurde nichts hochgeladen.");
                    if background {
                        ui.win.application().unwrap().quit();
                    } else {
                        ui.show();
                    }
                }
                Err(e) => {
                    ui.status.set_text(&e);
                    ui.show();
                }
            }
            ui.lock(false);
        });
    }
    async fn capture(&self, cfg: Settings) -> Result<Option<String>, String> {
        let Some(shot) = gio::spawn_blocking(Shot::capture)
            .await
            .map_err(|_| "Aufnahme fehlgeschlagen.")??
        else {
            return Ok(None);
        };
        if !cfg.quick {
            let dialog = gtk::Window::builder()
                .transient_for(&self.win)
                .modal(true)
                .default_width(630)
                .default_height(440)
                .title("Aufnahme teilen")
                .build();
            let body = gtk::Box::new(Vertical, 12);
            dialog.set_child(Some(&body));
            body.add_css_class("outer");
            body.set_spacing(12);
            let texture = gdk::Texture::from_file(&gio::File::for_path(&shot.path))
                .map_err(|_| "Vorschau konnte nicht geladen werden. Kein Upload.")?;
            let image = gtk::Picture::for_paintable(&texture);
            image.set_height_request(290);
            image.set_vexpand(true);
            image.set_content_fit(gtk::ContentFit::Contain);
            body.append(&image);
            body.append(&label(
                &format!("Ziel: {} · {}", cfg.destination, cfg.directory),
                "caption",
            ));
            body.append(&label(
                "Bei einem öffentlichen Ordner kann jeder mit dem Link das Bild öffnen.",
                "muted",
            ));
            let buttons = gtk::Box::new(Horizontal, 10);
            buttons.set_homogeneous(true);
            let discard = gtk::Button::with_label("Verwerfen");
            let approve = gtk::Button::with_label("Hochladen");
            approve.add_css_class("suggested-action");
            buttons.append(&discard);
            buttons.append(&approve);
            body.append(&buttons);
            let (sender, receiver) = futures_channel::oneshot::channel();
            let sender = Rc::new(Cell::new(Some(sender)));
            for (button, choice) in [(discard, false), (approve, true)] {
                let sender = sender.clone();
                button.connect_clicked(move |_| {
                    if let Some(tx) = sender.take() {
                        let _ = tx.send(choice);
                    }
                });
            }
            dialog.connect_close_request(move |_| {
                if let Some(tx) = sender.take() {
                    let _ = tx.send(false);
                }
                glib::Propagation::Proceed
            });
            dialog.present();
            let confirmed = receiver.await.unwrap_or(false);
            dialog.destroy();
            if !confirmed {
                return Ok(None);
            }
        }
        self.status.set_text("Lade über SFTP hoch …");
        gio::spawn_blocking(move || transfer::upload(&cfg, &shot))
            .await
            .map_err(|_| "Upload abgebrochen.")?
            .map(Some)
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
