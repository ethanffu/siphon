//! Siphon desktop application entrypoint.

mod app;
mod flow;
mod preferences;
mod session;
mod window;

use gtk4::glib;

fn main() -> glib::ExitCode {
    app::run()
}
#[cfg(test)]
mod smoke;
