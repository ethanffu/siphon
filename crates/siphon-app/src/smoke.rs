//! Opt-in GTK integration test with a local synthetic audio source.
use gtk4::{self as gtk, gio, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{AppConfig, Locale, TextKey as K, Translator};
use std::{
    process::Command,
    time::{Duration, Instant},
};

fn find<T: IsA<gtk::Widget>>(root: &gtk::Widget, predicate: &impl Fn(&T) -> bool) -> Option<T> {
    if let Ok(w) = root.clone().downcast::<T>()
        && predicate(&w)
    {
        return Some(w);
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(w) = find(&node, predicate) {
            return Some(w);
        }
        child = node.next_sibling();
    }
    None
}
fn button(root: &gtk::Widget, text: &str) -> gtk::Button {
    find(root, &|b: &gtk::Button| b.label().as_deref() == Some(text)).unwrap()
}
fn wait_until(done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(12));
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}
#[test]
#[ignore = "requires a GTK display, FFmpeg and ffprobe"]
fn bilingual_queue() {
    adw::init().unwrap();
    let app = adw::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .application_id("io.github.ethanffu.Siphon.Test")
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    for locale in [Locale::En, Locale::ZhCn] {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("sample.wav");
        assert!(
            Command::new("ffmpeg")
                .args(["-v", "error", "-f", "lavfi", "-i", "sine=duration=1"])
                .arg(&source)
                .status()
                .unwrap()
                .success()
        );
        let tr = Translator::new(locale);
        let defaults = AppConfig {
            output_dir: dir.path().into(),
            max_concurrent_downloads: 1,
            ..Default::default()
        };
        let window = crate::window::build_main_window(&app, tr, defaults);
        window.set_default_size(360, 540);
        window.present();
        let root = window.upcast_ref::<gtk::Widget>();
        let stack = find::<adw::ViewStack>(root, &|_| true).unwrap();
        wait_until(|| find::<adw::ViewSwitcherBar>(root, &|b| b.reveals()).is_some());
        assert_eq!(stack.visible_child_name().as_deref(), Some("download"));
        stack.set_visible_child_name("audio");
        let local = stack.visible_child().unwrap();
        let input = find(&local, &|e: &adw::EntryRow| e.title() == tr.get(K::Input)).unwrap();
        input.set_text(source.to_str().unwrap());
        let add = button(&local, tr.get(K::Add));
        add.emit_clicked();
        add.emit_clicked();
        input.set_text("");
        stack.set_visible_child_name("queue");
        let queue = stack.visible_child().unwrap();
        let page = stack.page(&queue);
        assert_eq!(page.badge_number(), 2);
        wait_until(|| page.badge_number() == 0);
        let output = dir.path().join("sample.mp3");
        assert!(output.metadata().unwrap().len() > 0);
        assert!(button(&queue, tr.get(K::Reveal)).is_visible());
        std::fs::remove_file(&output).unwrap();
        button(&queue, tr.get(K::Retry)).emit_clicked();
        wait_until(|| page.badge_number() == 0);
        assert!(output.exists());
        button(&queue, tr.get(K::Clear)).emit_clicked();
        assert!(find(&queue, &|p: &adw::StatusPage| p.is_visible()).is_some());
        window.lookup_action("preferences").unwrap().activate(None);
        wait_until(|| window.visible_dialog().is_some());
        let dialog = window.visible_dialog().unwrap();
        assert_eq!(dialog.title(), tr.get(K::Preferences));
        dialog.close();
        wait_until(|| window.visible_dialog().is_none());
        input.set_text(source.to_str().unwrap());
        add.emit_clicked();
        add.emit_clicked();
        window.close();
        wait_until(|| window.visible_dialog().is_some());
        let confirm = window
            .visible_dialog()
            .unwrap()
            .downcast::<adw::AlertDialog>()
            .unwrap();
        assert_eq!(confirm.default_response().as_deref(), Some("keep"));
        button(confirm.upcast_ref(), tr.get(K::Quit)).emit_clicked();
        wait_until(|| !window.is_visible());
    }
}
