#![forbid(unsafe_code)]
mod config;
mod editor;
mod services;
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
    let state = OnceCell::new();
    app.connect_command_line(move |app, cmd| {
        let ui = state.get_or_init(|| ui::Ui::new(app));
        if cmd.options_dict().contains("capture") {
            ui.start(true, false);
        } else {
            ui.show();
        }
        0
    });
    app.run()
}
