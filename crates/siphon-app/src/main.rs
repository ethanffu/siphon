//! Siphon desktop application entrypoint.

mod app;
mod flow;
mod language;
mod preferences;
mod session;
mod setup;
mod window;

use gtk4::glib;

fn main() -> glib::ExitCode {
    app::run()
}
#[cfg(test)]
mod smoke;
