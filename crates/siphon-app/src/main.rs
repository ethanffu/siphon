//! Siphon desktop application entrypoint.

mod app;
mod flow;
mod formats;
mod language;
mod metadata;
mod preferences;
mod preview;
mod session;
mod setup;
mod tools;
mod window;

use gtk4::glib;

fn main() -> glib::ExitCode {
    app::run()
}
#[cfg(test)]
mod smoke;
