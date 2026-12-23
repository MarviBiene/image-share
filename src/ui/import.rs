use super::*;
use gtk::gdk_pixbuf::Pixbuf;
use std::path::Path;

// Import into the app's own PNG, so saving, cropping or trashing the copy
// can never overwrite the dropped source. Decode away from the UI thread.
fn convert(path: &Path) -> Result<Shot, String> {
    if !path.is_file() {
        return Err("Bitte eine lokale Bilddatei ablegen.".into());
    }
    let (_, w, h) = Pixbuf::file_info(path).ok_or("Das Bildformat konnte nicht gelesen werden.")?;
    if w < 1 || h < 1 || i64::from(w) * i64::from(h) > 80_000_000 || w > 32767 || h > 32767 {
        return Err("Bild zu groß. Bitte ein kleineres Bild verwenden.".into());
    }
    let img = Pixbuf::from_file(path).map_err(|e| e.to_string())?;
    let img = img.apply_embedded_orientation().unwrap_or(img);
    Shot::from_png(&img.save_to_bufferv("png", &[]).map_err(|e| e.to_string())?)
}

impl Ui {
    pub(super) fn drops(self: &Handle) {
        let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        let weak = Rc::downgrade(self);
        target.connect_drop(move |_, v, _, _| {
            let Some(u) = weak.upgrade() else {
                return false;
            };
            if u.busy.get() || u.settings_open.get() {
                return false;
            }
            let Ok(list) = v.get::<gdk::FileList>() else {
                return false;
            };
            let files = list.files();
            let [file] = files.as_slice() else {
                u.status.set_text("Bitte jeweils ein Bild ablegen.");
                return false;
            };
            let Some(path) = file.path() else {
                u.status.set_text("Bitte ein lokales Bild ablegen.");
                return false;
            };
            u.leave(move |u| {
                u.lock(true);
                u.status.set_text("Öffne Bild als PNG-Kopie …");
                let ui = u.clone();
                glib::spawn_future_local(async move {
                    ui.import_image(path).await;
                });
            });
            true
        });
        self.root.add_controller(target);
    }
    async fn import_image(self: &Handle, path: std::path::PathBuf) {
        let result = gio::spawn_blocking(move || convert(&path))
            .await
            .unwrap_or_else(|_| Err("Bildimport abgebrochen.".into()))
            .and_then(|s| Document::from_capture(&s.path));
        self.lock(false);
        let doc = match result {
            Err(e) => {
                self.status.set_text(&e);
                return;
            }
            Ok(doc) => doc,
        };
        self.edit(doc);
        self.status
            .set_text("PNG-Kopie importiert. Das Original bleibt unverändert.");
        let Some(cfg) = Profiles::load().ok().and_then(|p| p.selected().cloned()) else {
            return;
        };
        let detail=format!("Die PNG-Kopie ist lokal gespeichert. Du kannst sie zuerst bearbeiten oder direkt über {} teilen.",cfg.base);
        let ask = gtk::AlertDialog::builder()
            .message("Importiertes Bild hochladen?")
            .detail(detail)
            .buttons(["Erst bearbeiten", "Hochladen"])
            .default_button(0)
            .cancel_button(0)
            .build();
        self.lock(true);
        let answer = ask.choose_future(Some(&self.win)).await;
        self.lock(false);
        if answer == Ok(1) {
            self.upload(cfg, false);
        }
    }
    pub(super) fn copy_button(self: &Handle, entry: &copies::Entry) -> gtk::Widget {
        if entry.remotes.len() == 1 {
            let b = gtk::Button::from_icon_name("edit-copy-symbolic");
            b.set_tooltip_text(Some("Freigabelink erneut kopieren"));
            let url = entry.remotes[0].url();
            listen(&b, self, move |u| u.copy_link(url.clone()));
            return b.upcast();
        }
        let menu = gtk::MenuButton::builder()
            .icon_name("edit-copy-symbolic")
            .tooltip_text("Link auswählen und kopieren")
            .build();
        let popup = gtk::Popover::new();
        let list = gtk::Box::new(Vertical, 5);
        for r in &entry.remotes {
            let url = r.url();
            let line = gtk::Box::new(Vertical, 4);
            line.append(&label(&r.label(), "caption"));
            let link = label(&url, "hint");
            link.set_max_width_chars(46);
            link.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            line.append(&link);
            let b = gtk::Button::builder()
                .child(&line)
                .tooltip_text(&url)
                .build();
            let weak = popup.downgrade();
            listen(&b, self, move |u| {
                if let Some(p) = weak.upgrade() {
                    p.popdown();
                }
                u.copy_link(url.clone());
            });
            list.append(&b);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .propagate_natural_width(true)
            .propagate_natural_height(true)
            .max_content_height(350)
            .child(&list)
            .build();
        popup.set_child(Some(&scroll));
        menu.set_popover(Some(&popup));
        menu.upcast()
    }
    fn copy_link(self: &Handle, url: String) {
        self.win.clipboard().set_text(&url);
        self.status.set_text("Freigabelink kopiert.");
        glib::spawn_future_local(async move {
            klipper(&url).await;
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dropped_jpeg_becomes_png_without_touching_source() {
        let src = Shot::from_png(b"invalid").unwrap();
        assert!(convert(&src.path).is_err());
        let img = Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 24, 12).unwrap();
        img.fill(0x224466ff);
        let bytes = img.save_to_bufferv("jpeg", &[]).unwrap();
        std::fs::write(&src.path, &bytes).unwrap();
        let png = convert(&src.path).unwrap();
        assert_eq!(Document::open(png.path.clone()).unwrap().size(), (24., 12.));
        assert_eq!(std::fs::read(&src.path).unwrap(), bytes);
        assert!(convert(src.path.parent().unwrap()).is_err());
    }
}
