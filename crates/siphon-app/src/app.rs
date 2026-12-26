//! `AdwApplication` lifecycle, theme configuration, and global metadata.

use adw::prelude::*;
use gtk4::glib;
use libadwaita as adw;
use siphon_core::{Locale, Translator, config};

use crate::window;

/// Reverse-DNS Freedesktop / Flatpak / AppStream application ID.
pub const APP_ID: &str = "io.github.ethanffu.Siphon";

/// Project repository and homepage URL.
pub const REPOSITORY_URL: &str = "https://github.com/ethanffu/siphon";

/// Initializes and runs the GTK4 + libadwaita application.
pub fn run() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();

    app.connect_startup(|_| {
        gtk4::Window::set_default_icon_name(APP_ID);
        // Follow the host desktop's light/dark theme preference automatically.
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::Default);
    });

    app.connect_activate(move |app| {
        if let Some(existing) = app.active_window() {
            existing.present();
            return;
        }

        let defaults = config::load();
        let translator = Translator::new(defaults.locale_override.unwrap_or_else(Locale::detect));
        let main_window = window::build_main_window(app, translator, defaults);
        main_window.present();
    });

    app.run()
}
