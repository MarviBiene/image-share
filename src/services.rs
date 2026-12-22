use crate::{
    config::{parse_port, resolve_identity, Profiles, Settings},
    transfer,
    ui::label,
};
use gtk::{
    gio, glib,
    prelude::*,
    Align,
    Orientation::{Horizontal, Vertical},
};
use std::rc::Rc;

struct Form {
    win: gtk::Window,
    list: gtk::DropDown,
    server: gtk::Entry,
    port: gtk::Entry,
    folder: gtk::Entry,
    base: gtk::Entry,
    auth: gtk::DropDown,
    identity: gtk::Entry,
    quick: gtk::CheckButton,
    remove: gtk::Button,
    status: gtk::Label,
    profiles: Profiles,
}

fn entry(parent: &gtk::Box, caption: &str, hint: &str) -> gtk::Entry {
    let e = gtk::Entry::builder()
        .placeholder_text(hint)
        .hexpand(true)
        .build();
    let l = label(caption, "caption");
    l.set_mnemonic_widget(Some(&e));
    parent.append(&l);
    parent.append(&e);
    e
}

impl Form {
    fn select(&self) {
        let cfg = self.profiles.services.get(self.list.selected() as usize);
        self.remove.set_sensitive(cfg.is_some());
        let blank = Settings::default();
        let data = cfg.unwrap_or(&blank);
        self.server.set_text(&data.destination);
        self.port
            .set_text(&data.port.map(|p| p.to_string()).unwrap_or_default());
        self.folder.set_text(&data.directory);
        self.base.set_text(&data.base);
        self.auth.set_selected(u32::from(data.password));
        self.identity.set_text(&data.identity);
        self.quick.set_active(data.quick);
        self.status.set_text(
            "Der Test schreibt ein kleines Testbild, benennt es um, liest es und löscht es wieder.",
        );
    }
    fn read(&self) -> Result<Settings, String> {
        let cfg = Settings {
            destination: self.server.text().trim().into(),
            directory: self.folder.text().trim().into(),
            base: self.base.text().trim().into(),
            quick: self.quick.is_active(),
            port: parse_port(&self.port.text())?,
            password: self.auth.selected() == 1,
            identity: if self.auth.selected() == 0 {
                self.identity.text().to_string()
            } else {
                String::new()
            },
        };
        cfg.validate()?;
        cfg.identity_file()?;
        Ok(cfg)
    }

    async fn choose_identity(&self) {
        let chooser = gtk::FileDialog::builder()
            .title("Privaten SSH-Schlüssel auswählen")
            .accept_label("Auswählen")
            .modal(true)
            .build();
        let ssh = glib::home_dir().join(".ssh");
        if let Some(path) = resolve_identity(&self.identity.text())
            .ok()
            .filter(|p| p.is_file())
        {
            chooser.set_initial_file(Some(&gio::File::for_path(path)));
        } else if ssh.is_dir() {
            chooser.set_initial_folder(Some(&gio::File::for_path(ssh)));
        }
        let file = match chooser.open_future(Some(&self.win)).await {
            Ok(file) => file,
            Err(e)
                if e.matches(gtk::DialogError::Dismissed)
                    || e.matches(gtk::DialogError::Cancelled) =>
            {
                return
            }
            Err(e) => {
                self.status.set_text(&e.to_string());
                return;
            }
        };
        let Some(value) = file
            .path()
            .and_then(|p| p.into_os_string().into_string().ok())
        else {
            self.status
                .set_text("Bitte eine lokale Schlüsseldatei mit gültigem UTF-8-Pfad wählen.");
            return;
        };
        match resolve_identity(&value) {
            Ok(path) if path.is_file() => {
                self.identity.set_text(&value);
                self.status.set_text(
                    "Schlüssel ausgewählt. Im Profil wird nur der Dateipfad gespeichert.",
                );
            }
            Ok(_) => self.status.set_text("Bitte eine lokale Datei wählen."),
            Err(e) => self.status.set_text(&e),
        }
    }

    fn change(&self, action: Action) -> Result<(), String> {
        let mut next = self.profiles.clone();
        let index = self.list.selected() as usize;
        match action {
            Action::Offline => next.active = None,
            Action::Remove => {
                if index >= next.services.len() {
                    return Ok(());
                }
                next.services.remove(index);
                next.active = match next.active {
                    Some(i) if i == index => None,
                    Some(i) if i > index => Some(i - 1),
                    old => old,
                };
            }
            Action::Save => {
                let cfg = self.read()?;
                if index == next.services.len() {
                    next.services.push(cfg);
                } else if let Some(s) = next.services.get_mut(index) {
                    *s = cfg;
                } else {
                    return Err("Bitte ein Profil wählen.".into());
                }
                next.active = Some(index);
            }
        }
        next.save()?;
        self.win.close();
        Ok(())
    }
}
#[derive(Clone, Copy)]
enum Action {
    Remove,
    Save,
    Offline,
}

pub fn show(parent: &gtk::ApplicationWindow, done: impl Fn() + 'static) -> Result<(), String> {
    let profiles = Profiles::load()?;
    let win = gtk::Window::builder()
        .title("Einstellungen · Upload-Dienste")
        .transient_for(parent)
        .modal(true)
        .destroy_with_parent(true)
        .default_width(550)
        .default_height(700)
        .build();
    let body = gtk::Box::new(Vertical, 9);
    body.add_css_class("pad");
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&body)
        .build();
    win.set_child(Some(&scroll));
    body.append(&label("Upload-Dienste", "title"));
    let mut names: Vec<_> = profiles
        .services
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}.  {}  ·  {}", i + 1, s.destination, s.base))
        .collect();
    names.push("＋  SFTP-Dienst hinzufügen".into());
    let list = gtk::DropDown::from_strings(&names.iter().map(String::as_str).collect::<Vec<_>>());
    list.set_selected(profiles.active.unwrap_or(profiles.services.len()) as u32);
    body.append(&list);
    let server_row = gtk::Box::new(Horizontal, 12);
    let left = gtk::Box::new(Vertical, 5);
    let right = gtk::Box::new(Vertical, 5);
    let server = entry(&left, "Benutzer und Server", "bilder@server oder SSH-Alias");
    let port = entry(&right, "Port (optional)", "SSH-Standard");
    port.set_width_chars(10);
    port.set_hexpand(false);
    server_row.append(&left);
    server_row.append(&right);
    body.append(&server_row);
    body.append(&label("Anmeldung", "caption"));
    let auth = gtk::DropDown::from_strings(&["SSH-Schlüssel / Agent", "Passwort im KDE-Dialog"]);
    body.append(&auth);
    let key_box = gtk::Box::new(Vertical, 5);
    key_box.append(&label("Privater SSH-Schlüssel (optional)", "caption"));
    let key_row = gtk::Box::new(Horizontal, 6);
    let identity = gtk::Entry::builder()
        .hexpand(true)
        .placeholder_text("Automatisch über OpenSSH / Agent")
        .build();
    identity.set_secondary_icon_name(Some("edit-clear-symbolic"));
    identity.set_secondary_icon_tooltip_text(Some("Auswahl aufheben"));
    identity.connect_icon_press(|e, _| e.set_text(""));
    let browse = gtk::Button::with_label("Durchsuchen …");
    key_row.append(&identity);
    key_row.append(&browse);
    key_box.append(&key_row);
    body.append(&key_box);
    auth.connect_selected_notify(move |a| key_box.set_visible(a.selected() == 0));
    let folder = entry(&body, "SFTP-Ordner", "/uploads");
    let base = entry(
        &body,
        "Öffentliche HTTPS-Adresse",
        "https://bilder.example.org/",
    );
    let quick = gtk::CheckButton::with_label("Nach der Aufnahme sofort hochladen");
    body.append(&quick);
    body.append(&label("Bei Sofort-Upload geht das unveränderte Bild direkt an den Server. Zum Zensieren vorher ausschalten.","hint"));
    let test = gtk::Button::with_label("Schreibtest starten");
    let remove = gtk::Button::with_label("Dienst entfernen");
    let tools = gtk::Box::new(Horizontal, 8);
    tools.append(&test);
    tools.append(&remove);
    body.append(&tools);
    let status = label("", "hint");
    status.set_max_width_chars(54);
    status.set_selectable(true);
    status.set_valign(Align::Start);
    body.append(&status);
    let actions = gtk::Box::new(Horizontal, 8);
    let save = gtk::Button::with_label("Speichern und aktivieren");
    save.add_css_class("primary");
    let offline = gtk::Button::with_label("Nur lokal speichern");
    actions.set_homogeneous(true);
    actions.append(&offline);
    actions.append(&save);
    body.append(&actions);
    let form = Rc::new(Form {
        win: win.clone(),
        list,
        server,
        port,
        folder,
        base,
        auth,
        identity,
        quick,
        remove,
        status,
        profiles,
    });
    for e in [
        &form.server,
        &form.port,
        &form.identity,
        &form.folder,
        &form.base,
    ] {
        let weak = Rc::downgrade(&form);
        e.connect_changed(move |_| {
            if let Some(f) = weak.upgrade() {
                f.status
                    .set_text("Eingaben geändert. Bitte den Schreibtest erneut starten.");
            }
        });
    }
    let weak = Rc::downgrade(&form);
    form.auth.connect_selected_notify(move |_| {
        if let Some(f) = weak.upgrade() {
            f.status
                .set_text("Anmeldung geändert. Bitte den Schreibtest erneut starten.");
        }
    });
    form.select();
    let weak = Rc::downgrade(&form);
    browse.connect_clicked(move |_| {
        if let Some(f) = weak.upgrade() {
            glib::spawn_future_local(async move {
                f.choose_identity().await;
            });
        }
    });
    let weak = Rc::downgrade(&form);
    form.list.connect_selected_notify(move |_| {
        if let Some(f) = weak.upgrade() {
            f.select();
        }
    });
    for (button, action) in [
        (save, Action::Save),
        (offline, Action::Offline),
        (form.remove.clone(), Action::Remove),
    ] {
        let weak = Rc::downgrade(&form);
        button.connect_clicked(move |_| {
            if let Some(f) = weak.upgrade() {
                if let Err(e) = f.change(action) {
                    f.status.set_text(&e);
                }
            }
        });
    }
    let weak = Rc::downgrade(&form);
    let weak_body = body.downgrade();
    test.connect_clicked(move |_| {
        let Some(body) = weak_body.upgrade() else { return };
        let Some(f) = weak.upgrade() else { return };
        let cfg = match f.read() {
            Ok(v) => v,
            Err(e) => {
                f.status.set_text(&e);
                return;
            }
        };
        f.status.set_text("Prüfe Anmeldung und Dateiübertragung …");
        body.set_sensitive(false);

        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || transfer::test_connection(&cfg)).await;
            let msg = match result {
                Ok(Ok(())) => {
                    "Schreibtest bestanden. Umbenennen, Lesen und Löschen erfolgreich. HTTPS wurde nicht geprüft.".to_owned()
                }
                Ok(Err(e)) => e,
                Err(_) => "Test abgebrochen.".into(),
            };
            f.status.set_text(&msg);
            body.set_sensitive(true);
        });
    });
    let keep = std::cell::RefCell::new(Some(form));
    win.connect_close_request(move |_| {
        keep.take();
        done();
        glib::Propagation::Proceed
    });
    win.present();
    Ok(())
}
