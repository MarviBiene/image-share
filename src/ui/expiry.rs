use super::*;
use std::collections::HashMap;

impl Ui {
    pub(super) fn schedule(self: &Handle) {
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let mut retry = HashMap::<String, i64>::new();
            let mut delay = 5;
            loop {
                glib::timeout_future_seconds(delay).await;
                let Some(u) = weak.upgrade() else {
                    break;
                };
                delay = 60;
                if u.busy.get() || u.settings_open.get() {
                    continue;
                }
                let now = glib::real_time() / 1_000_000;
                retry.retain(|_, when| *when > now);
                let skipped = retry.keys().cloned().collect::<Vec<_>>();
                let task = gio::spawn_blocking(move || copies::next_due(now, &skipped)).await;
                let Ok(Ok(Some(remote))) = task else {
                    continue;
                };
                if u.busy.get() || u.settings_open.get() {
                    continue;
                }
                let location = remote.location();
                u.cleaning.set(true);
                let result = gio::spawn_blocking(move || copies::expire(remote)).await;
                u.cleaning.set(false);
                // Drain backlogs one item at a time without stalling the UI.
                // Back off after the first error per destination.
                delay = 3;
                if !matches!(result, Ok(Ok(()))) {
                    retry.insert(location, now + 3600);
                    let warning="Serverkopie nicht gelöscht. Bitte Zugang und Löschrechte prüfen. Neuer Versuch in etwa einer Stunde.";
                    if u.win.is_visible() {
                        u.status.set_text(warning);
                    } else if let Some(app) = u.win.application() {
                        let note = gio::Notification::new("Automatisches Löschen fehlgeschlagen");
                        note.set_body(Some(warning));
                        app.send_notification(Some("expiry"), &note);
                    }
                } else if !u.busy.get()
                    && !u.settings_open.get()
                    && u.win.is_visible()
                    && u.doc.borrow().is_none()
                {
                    u.gallery();
                    u.status.set_text("Abgelaufene Serverkopie gelöscht.");
                }
            }
        });
    }
}
