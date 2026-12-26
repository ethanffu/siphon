//! Siphon desktop application entrypoint.

mod app;
mod window;

use gtk4::glib;

fn main() -> glib::ExitCode {
    app::run()
}
