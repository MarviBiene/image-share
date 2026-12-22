use super::*;
use crate::copies::Entry;

impl Ui {
    fn modal(self: &Handle, title: &str) -> (gtk::Window, gtk::Box) {
        let win = gtk::Window::builder()
            .transient_for(&self.win)
            .modal(true)
            .destroy_with_parent(true)
            .title(title)
            .default_width(550)
            .build();
        let body = gtk::Box::new(Vertical, 12);
        body.add_css_class("pad");
        win.set_child(Some(&body));
        let weak = Rc::downgrade(self);
        self.lock(true);
        win.connect_close_request(move |_| {
            if let Some(u) = weak.upgrade() {
                u.lock(false);
            }
            glib::Propagation::Proceed
        });
        (win, body)
    }
    pub(super) fn by_link(self: &Handle) {
        let (win, body) = self.modal("Serverkopie per Link löschen");
        body.append(&label("Freigabelink einfügen", "title"));
        body.append(&label("Für ältere Uploads ohne gespeicherte Zuordnung. Prüfe den aktiven Dienst und den Link. Im nächsten Schritt bestätigst du das Löschen auf dem Server.","hint"));
        let target = Profiles::load()
            .ok()
            .and_then(|p| p.selected().map(|s| s.base.clone()));
        let link = gtk::Entry::builder()
            .placeholder_text("https://…/…png")
            .build();
        body.append(&link);
        let note = label(
            &target
                .as_ref()
                .map(|s| format!("Aktiver Dienst · {s}"))
                .unwrap_or_else(|| "Bitte zuerst einen SFTP-Dienst aktivieren.".into()),
            "hint",
        );
        body.append(&note);
        let next = actions(&win, &body, "Weiter");
        next.set_sensitive(target.is_some());
        let weak = win.downgrade();
        let ui = Rc::downgrade(self);
        next.connect_clicked(move |_| {
            let (Some(win), Some(u)) = (weak.upgrade(), ui.upgrade()) else {
                return;
            };
            match copies::from_link(&link.text()) {
                Err(e) => note.set_text(&e),
                Ok(remote) => {
                    win.close();
                    u.choose_copies(&Entry {
                        local: None,
                        remotes: vec![remote],
                    });
                }
            }
        });
        win.present();
    }
    pub(super) fn choose_copies(self: &Handle, entry: &Entry) {
        if self.cleaning.get() {
            self.status
                .set_text("Automatische Löschung läuft. Bitte gleich erneut versuchen.");
            return;
        }
        let (win, body) = self.modal("Kopien löschen");
        body.append(&label("Welche Kopien löschen?", "title"));
        let list = gtk::Box::new(Vertical, 10);
        let contents = gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(350)
            .build();
        body.append(&contents);
        let local = gtk::CheckButton::with_label("Lokale Datei in den Papierkorb verschieben");
        if let Some(file) = &entry.local {
            local.set_active(entry.remotes.is_empty());
            list.append(&local);
            list.append(&details(&file.path.display().to_string()));
        }
        let mut choices = vec![local];
        let policy = crate::policy::Policy::load().unwrap_or_default();
        for r in &entry.remotes {
            let check = gtk::CheckButton::with_label(&r.label());
            check.set_active(entry.remotes.len() == 1);
            list.append(&check);
            list.append(&details(&r.location()));
            list.append(&details(&r.url()));
            if let Some(t) = r.expires(&policy) {
                list.append(&details(&t));
            }
            choices.push(check);
        }
        if !entry.remotes.is_empty() {
            body.append(&label("Ausgewählte Serverkopien werden endgültig gelöscht. Bereits heruntergeladene oder zwischengespeicherte Bilder bleiben erhalten.","hint"));
        }
        let confirm = actions(&win, &body, "Auswahl löschen");
        confirm.add_css_class("destructive-action");
        let choices = Rc::new(choices);
        confirm.set_sensitive(choices.iter().any(|c| c.is_active()));
        for check in choices.iter() {
            let all = Rc::downgrade(&choices);
            let button = confirm.downgrade();
            check.connect_toggled(move |_| {
                if let (Some(button), Some(all)) = (button.upgrade(), all.upgrade()) {
                    button.set_sensitive(all.iter().any(|c| c.is_active()));
                }
            });
        }
        let entry = entry.clone();
        let weak = win.downgrade();
        let ui = Rc::downgrade(self);
        confirm.connect_clicked(move |_| {
            let (Some(win), Some(u)) = (weak.upgrade(), ui.upgrade()) else {
                return;
            };
            let selected = Entry {
                local: entry.local.clone().filter(|_| choices[0].is_active()),
                remotes: entry
                    .remotes
                    .iter()
                    .zip(&choices[1..])
                    .filter(|(_, c)| c.is_active())
                    .map(|(r, _)| r.clone())
                    .collect(),
            };
            win.close();
            u.lock(true);
            u.status.set_text("Lösche ausgewählte Kopien …");
            glib::spawn_future_local(async move {
                let result = gio::spawn_blocking(move || copies::delete(selected))
                    .await
                    .unwrap_or_else(|_| {
                        Err("Löschen abgebrochen. Bitte den Verlauf prüfen.".into())
                    });
                u.lock(false);
                u.gallery();
                match result {
                    Ok(s) => u.status.set_text(&s),
                    Err(e) => {
                        u.status
                            .set_text("Löschen nicht vollständig abgeschlossen.");
                        gtk::AlertDialog::builder()
                            .message("Löschen nicht vollständig abgeschlossen")
                            .detail(e)
                            .build()
                            .show(Some(&u.win));
                    }
                }
            });
        });
        win.present();
    }
}

fn details(text: &str) -> gtk::Label {
    let l = label(text, "hint");
    l.set_width_chars(32);
    l.set_max_width_chars(58);
    l.set_margin_start(26);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_selectable(true);
    l
}
fn actions(win: &gtk::Window, body: &gtk::Box, title: &str) -> gtk::Button {
    let buttons = gtk::Box::new(Horizontal, 8);
    buttons.set_halign(Align::End);
    let cancel = gtk::Button::with_label("Abbrechen");
    let weak = win.downgrade();
    cancel.connect_clicked(move |_| {
        if let Some(win) = weak.upgrade() {
            win.close();
        }
    });
    buttons.append(&cancel);
    let proceed = gtk::Button::with_label(title);
    buttons.append(&proceed);
    body.append(&buttons);
    win.set_default_widget(Some(&cancel));
    proceed
}
