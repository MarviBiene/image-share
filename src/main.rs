#![forbid(unsafe_code)]
mod autostart;
mod config;
mod copies;
mod editor;
mod policy;
mod preferences;
mod services;
mod shortcuts;
mod transfer;
mod ui;
use gtk::{gio, glib, prelude::*};
use std::cell::OnceCell;

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("io.github.marvibiene.ImageShare")
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    app.add_main_option(
        "capture",
        b'c'.into(),
        glib::OptionFlags::NONE,
        glib::OptionArg::None,
        "Bildschirmbereich aufnehmen",
        None,
    );
    for (name, short, description) in [
        ("fullscreen", b'f', "Gesamten Bildschirm aufnehmen"),
        (
            "background",
            b'b',
            "Im Hintergrund starten, ohne eine Aufnahme zu machen",
        ),
    ] {
        app.add_main_option(
            name,
            short.into(),
            glib::OptionFlags::NONE,
            glib::OptionArg::None,
            description,
            None,
        );
    }
    let state = OnceCell::new();
    app.connect_command_line(move |app, cmd| {
        let ui = state.get_or_init(|| ui::Ui::new(app));
        let options = cmd.options_dict();
        if options.contains("background") {
            ui.background();
        } else if options.contains("fullscreen") {
            ui.start(true, true);
        } else if options.contains("capture") {
            ui.start(true, false);
        } else {
            ui.show();
        }
        0
    });
    app.run()
}
