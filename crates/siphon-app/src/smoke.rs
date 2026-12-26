//! Opt-in GTK integration test with a local synthetic audio source.
use gtk4::{self as gtk, gio, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{AppConfig, Locale, TextKey as K, Translator};
use std::{
    process::Command,
    time::{Duration, Instant},
};

pub(crate) fn find<T: IsA<gtk::Widget>>(
    root: &gtk::Widget,
    predicate: &impl Fn(&T) -> bool,
) -> Option<T> {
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
#[track_caller]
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
        stack.set_visible_child_name("tools");
        let local = stack.visible_child().unwrap();
        let input = find(&local, &|e: &adw::EntryRow| e.title() == tr.get(K::Input)).unwrap();
        let edit = find::<gtk::ToggleButton>(&local, &|b| {
            b.tooltip_text().as_deref() == Some(tr.get(K::EditPath))
        })
        .unwrap();
        assert!(!input.is_visible());
        edit.emit_clicked();
        assert!(input.is_visible());
        input.set_text(source.to_str().unwrap());
        edit.emit_clicked();
        assert!(!input.is_visible());
        assert!(
            find::<gtk::Label>(&local, &|l| l.text() == "sample.wav"
                && l.tooltip_text().as_deref() == source.to_str())
            .is_some()
        );
        let add = button(&local, tr.get(K::Add));
        click_label(&local, tr.get(K::Probe));
        wait_until(|| add.is_sensitive());
        assert!(
            find::<adw::ComboRow>(&local, &|r| r.title() == tr.get(K::Track) && r.is_visible())
                .is_some()
        );
        let titles = [K::Input, K::Format, K::Filename, K::Destination, K::Track];
        let rows = titles.map(|key| {
            find::<adw::PreferencesRow>(&local, &|r| r.title() == tr.get(key) && r.is_visible())
                .unwrap()
        });
        assert_eq!(
            rows[2].title(),
            if locale == Locale::En {
                "Output name"
            } else {
                "输出文件名"
            }
        );
        wait_until(|| rows.iter().all(|r| r.height() > 0));
        let y = rows.map(|r| r.compute_bounds(&local).unwrap().y());
        assert!(y.windows(2).all(|pair| pair[0] < pair[1]), "{y:?}");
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
        assert!(
            find::<gtk::Button>(&queue, &|b| b.is_visible()
                && b.label().as_deref() == Some(tr.get(K::Open)))
            .is_some()
        );
        assert!(find::<gtk::ProgressBar>(&queue, &|bar| bar.is_visible()).is_none());
        assert!(find::<gtk::Expander>(&queue, &|e| e.is_visible() && e.is_expanded()).is_some());
        std::fs::remove_file(&output).unwrap();
        button(&queue, tr.get(K::Retry)).emit_clicked();
        wait_until(|| page.badge_number() == 0);
        assert!(output.exists());
        stack.set_visible_child_name("tools");
        let merge = find::<adw::PreferencesGroup>(&local, &|group| group.title() == tr.get(K::Mux))
            .unwrap();
        let form = merge.upcast_ref();
        let video = dir.path().join("中文 片段 [1] &.mkv");
        assert!(
            Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=size=64x64:d=5",
                    "-c:v",
                    "mpeg4"
                ])
                .arg(&video)
                .status()
                .unwrap()
                .success()
        );
        let set = |k, path: &std::path::Path| {
            find::<adw::EntryRow>(form, &|r| r.title() == tr.get(k))
                .unwrap()
                .set_text(path.to_str().unwrap())
        };
        set(K::VideoInput, &video);
        let merge_add = button(form, tr.get(K::Add));
        click_label(form, tr.get(K::Probe));
        wait_until(|| find::<gtk::Label>(form, &|l| l.text() == tr.get(K::NeedAudio)).is_some());
        assert!(!merge_add.is_sensitive());
        set(K::AudioInput, &source);
        click_label(form, tr.get(K::Retry));
        wait_until(|| merge_add.is_sensitive());
        assert!(
            find::<gtk::Label>(form, &|l| l.is_visible() && l.text() == tr.get(K::Mismatch))
                .is_some()
        );
        merge_add.emit_clicked();
        stack.set_visible_child_name("queue");
        wait_until(|| page.badge_number() == 0);
        assert!(dir.path().join("中文 片段 [1] &-mux.mkv").exists());
        let first = find::<gtk::Label>(&queue, &|l| l.has_css_class("heading")).unwrap();
        assert_eq!(first.text(), "中文 片段 [1] &.mkv");
        button(&queue, tr.get(K::Clear)).emit_clicked();
        assert!(find(&queue, &|p: &adw::StatusPage| p.is_visible()).is_some());
        window.lookup_action("preferences").unwrap().activate(None);
        wait_until(|| window.visible_dialog().is_some());
        let dialog = window.visible_dialog().unwrap();
        assert_eq!(dialog.title(), tr.get(K::Preferences));
        dialog.close();
        wait_until(|| window.visible_dialog().is_none());
        let edit = find::<gtk::ToggleButton>(&local, &|b| {
            b.tooltip_text().as_deref() == Some(tr.get(K::EditPath))
        })
        .unwrap();
        assert!(!input.is_visible());
        edit.emit_clicked();
        assert!(input.is_visible());
        input.set_text(source.to_str().unwrap());
        edit.emit_clicked();
        assert!(!input.is_visible());
        assert!(
            find::<gtk::Label>(&local, &|l| l.text() == "sample.wav"
                && l.tooltip_text().as_deref() == source.to_str())
            .is_some()
        );
        click_label(&local, tr.get(K::Probe));
        wait_until(|| add.is_sensitive());
        assert!(
            find::<adw::ComboRow>(&local, &|r| r.title() == tr.get(K::Track) && r.is_visible())
                .is_some()
        );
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

#[test]
#[ignore = "requires a GTK display"]
fn live_preferences() {
    // Isolate config writes, discovery and GTK's main thread from the other tests.
    if std::env::var_os("SIPHON_TEST_CHILD").is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--ignored",
                    "--exact",
                    "smoke::live_preferences",
                    "--nocapture"
                ])
                .env("SIPHON_TEST_CHILD", dir.path())
                .env("HOME", dir.path())
                .env("GTK_A11Y", "test")
                .env("XDG_CONFIG_HOME", dir.path())
                .env("XDG_DATA_HOME", dir.path())
                .env("LC_ALL", "C")
                .env_remove("APPDIR")
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir_in(glib::home_dir()).unwrap();
    let jar = dir.path().join("private.txt");
    fs::write(&jar, "test").unwrap();
    let config = std::path::PathBuf::from(std::env::var_os("XDG_CONFIG_HOME").unwrap());
    assert_eq!(
        config.as_os_str(),
        std::env::var_os("SIPHON_TEST_CHILD").unwrap()
    );
    assert!(!config.join("siphon").exists());
    let bin = config.join("siphon/bin");
    fs::create_dir_all(&bin).unwrap();
    let tool = bin.join("yt-dlp");
    fs::write(
        &tool,
        r#"#!/bin/sh
echo "$*" >> "$XDG_CONFIG_HOME/args"
case "$*" in
  *--dump-single-json*) echo '{"id":"test","title":"Sample","formats":[{"format_id":"41","ext":"mp4","vcodec":"h264","acodec":"aac","height":720},{"format_id":"43","ext":"mp4","vcodec":"h264","height":1080},{"format_id":"42","ext":"mp4","vcodec":"h264","acodec":"aac","height":720}]}' ;;
  *) exit 1 ;;
esac
"#,
    ).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    fs::copy(&tool, bin.join("ffmpeg")).unwrap();
    adw::init().unwrap();
    let app = adw::Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .application_id("io.github.ethanffu.Siphon.Test")
        .build();
    app.register(gio::Cancellable::NONE).unwrap();
    let en = Translator::new(Locale::En);
    let zh = Translator::new(Locale::ZhCn);
    let window = crate::window::build_main_window(
        &app,
        en,
        AppConfig {
            output_dir: dir.path().into(),
            max_concurrent_downloads: 1,
            ..Default::default()
        },
    );
    window.present();
    let root = window.upcast_ref::<gtk::Widget>();
    let stack = find::<adw::ViewStack>(root, &|_| true).unwrap();
    let download = stack.visible_child().unwrap();
    let queue = stack.child_by_name("queue").unwrap();
    let page = stack.page(&queue);
    let combo =
        |w: &gtk::Widget, title: &str| find(w, &|c: &adw::ComboRow| c.title() == title).unwrap();
    let entry =
        |w: &gtk::Widget, title: &str| find(w, &|c: &adw::EntryRow| c.title() == title).unwrap();
    let url = entry(&download, en.get(K::UrlEntryTitle));
    url.set_text("https://example.invalid/test");
    let browser = combo(&download, en.get(K::Browser));
    browser.set_selected(1);
    let quality = find(&download, &|r: &adw::ActionRow| {
        r.title() == en.get(K::Mode)
    })
    .unwrap();
    assert_eq!(quality.subtitle().as_deref(), Some("Video"));
    let menu_button = find(quality.upcast_ref(), &|_: &gtk::MenuButton| true).unwrap();
    let probe = find(&download, &|l: &gtk::Label| l.text() == en.get(K::Probe))
        .unwrap()
        .ancestor(gtk::Button::static_type())
        .and_downcast::<gtk::Button>()
        .unwrap();
    assert_eq!(probe.parent().unwrap().margin_top(), 12);
    assert!(find::<adw::PasswordEntryRow>(&download, &|_| true).is_none());
    let preferences = || {
        window.lookup_action("preferences").unwrap().activate(None);
        window.visible_dialog().unwrap()
    };
    let dialog = preferences();
    let prefs = dialog.upcast_ref();
    for group in [&download, prefs] {
        let folder = entry(group, en.get(K::Destination));
        assert!(folder.text().starts_with("~/"));
        assert_eq!(crate::flow::output_dir(&folder), dir.path());
    }
    entry(prefs, en.get(K::Destination)).set_text("~");
    let language = combo(prefs, en.get(K::Language));
    let cookies = entry(prefs, en.get(K::Cookies));
    cookies.set_text(jar.to_str().unwrap());
    let proxy = find::<adw::PasswordEntryRow>(prefs, &|_| true).unwrap();
    proxy.set_text("http://proxy.invalid");
    language.set_selected(2);
    assert_eq!(dialog.title(), zh.get(K::Preferences));
    assert_eq!(proxy.title(), zh.get(K::Proxy));
    let menu = find::<gtk::MenuButton>(root, &|button| {
        button.tooltip_text().as_deref() == Some(zh.get(K::Menu))
    })
    .unwrap()
    .menu_model()
    .unwrap();
    assert_eq!(
        menu.item_attribute_value(0, "label", None).unwrap().str(),
        Some(zh.get(K::Preferences))
    );
    assert_eq!(browser.selected(), 1);
    assert_eq!(url.text(), "https://example.invalid/test");
    assert_eq!(page.title().as_deref(), Some(zh.get(K::TabQueue)));
    assert!(
        find::<adw::PreferencesGroup>(prefs, &|group| group.title()
            == zh.get(K::DependenciesGroupTitle))
        .is_some()
    );
    language.set_selected(0);
    assert_eq!(dialog.title(), en.get(K::Preferences));
    language.set_selected(2);
    button(prefs, zh.get(K::Apply)).emit_clicked();
    wait_until(|| window.visible_dialog().is_none());
    assert_eq!(
        siphon_core::config::load().locale_override,
        Some(Locale::ZhCn)
    );
    assert_eq!(siphon_core::config::load().output_dir, glib::home_dir());
    let json = fs::read_to_string(config.join("siphon/preferences.json")).unwrap();
    assert!(!json.contains("private.txt") && !json.contains("proxy.invalid"));
    assert!(!browser.is_sensitive());
    assert_eq!(browser.selected(), 0);
    window.set_default_size(360, 540);
    wait_until(|| window.width() > 0 && window.width() <= 360);
    let settings = window.settings();
    settings.set_gtk_enable_animations(false);
    wait_until(|| menu_button.is_mapped());
    menu_button.popup();
    let pop = menu_button.popover().unwrap();
    wait_until(|| pop.is_mapped());
    let levels =
        find::<gtk::Stack>(pop.upcast_ref(), &|s| s.child_by_name("root").is_some()).unwrap();
    let root_menu = levels.visible_child().unwrap();
    assert!(find::<gtk::Label>(&root_menu, &|l| l.text() == "MP3").is_none());
    click_label(&root_menu, zh.get(K::Audio));
    assert_eq!(levels.visible_child_name().as_deref(), Some("audio"));
    for name in ["MP3", "M4A (AAC)", "FLAC", "Opus"] {
        assert!(find(pop.upcast_ref(), &|l: &gtk::Label| l.text() == name).is_some());
    }
    let back = find::<gtk::Button>(&levels.visible_child().unwrap(), &|b| {
        b.tooltip_text().as_deref() == Some(zh.get(K::Back))
    })
    .unwrap();
    back.emit_clicked();
    assert_eq!(levels.visible_child_name().as_deref(), Some("root"));
    menu_button.popdown();
    probe.emit_clicked();
    probe.emit_clicked();
    assert!(!probe.is_sensitive());
    assert!(!probe.prev_sibling().unwrap().is_visible());
    assert!(!button(&download, zh.get(K::Add)).is_sensitive());
    assert!(
        find(&download, &|l: &gtk::Label| l.text()
            == zh.get(K::Analyzing))
        .is_some()
    );
    wait_until(|| probe.is_sensitive());
    assert_eq!(quality.subtitle().as_deref(), Some(zh.get(K::Best)));
    wait_until(|| menu_button.is_mapped());
    menu_button.popup();
    let pop = menu_button.popover().unwrap();
    wait_until(|| pop.is_mapped());
    wait_until(|| pop.width() > 0);
    assert!(pop.width() <= window.width());
    click_label(pop.upcast_ref(), zh.get(K::Video));
    let list = find::<gtk::ListView>(pop.upcast_ref(), &|_| true).unwrap();
    assert_eq!(list.model().unwrap().n_items(), 1);
    list.emit_by_name::<()>("activate", &[&0u32]);
    let add = button(&download, zh.get(K::Add));
    add.emit_clicked();
    add.emit_clicked();
    let preview = preferences();
    combo(preview.upcast_ref(), zh.get(K::Language)).set_selected(1);
    assert_eq!(page.badge_number(), 2);
    assert!(quality.subtitle().unwrap().contains("#42"));
    assert!(find::<gtk::Label>(&download, &|l| l.text() == "Sample").is_some());
    assert!(find::<gtk::Label>(&queue, &|l| l.text() == en.get(K::Pending)).is_some());
    assert_eq!(add.label().as_deref(), Some(en.get(K::Add)));
    wait_until(|| page.badge_number() == 0);
    assert!(button(&queue, en.get(K::Retry)).is_visible());
    preview.close();
    wait_until(|| window.visible_dialog().is_none());
    assert!(button(&queue, zh.get(K::Retry)).is_visible());
    let args = fs::read_to_string(config.join("args")).unwrap();
    assert_eq!(args.lines().count(), 3);
    assert!(args.lines().all(|line| line.contains("--cookies ")
        && line.contains("--proxy http://proxy.invalid")
        && !line.contains("--cookies-from-browser")));
    assert_eq!(args.matches("-f 42[").count(), 2);
    menu_button.popup();
    click_label(&root_menu, zh.get(K::Audio));
    assert!(quality.subtitle().unwrap().contains("#42"));
    click_label(pop.upcast_ref(), "FLAC");
    assert_eq!(quality.subtitle().as_deref(), Some("FLAC"));
    add.emit_clicked();
    wait_until(|| page.badge_number() == 0);
    let args = fs::read_to_string(config.join("args")).unwrap();
    let last = args.lines().last().unwrap();
    assert!(
        last.contains("-f ba/b") && last.contains("--audio-format flac"),
        "{last}"
    );
    menu_button.popup();
    click_label(&root_menu, zh.get(K::Video));
    assert_eq!(quality.subtitle().as_deref(), Some("FLAC"));
    list.emit_by_name::<()>("activate", &[&0u32]);
    assert!(quality.subtitle().unwrap().contains("#42"));
    probe.emit_clicked();
    url.set_text("changed");
    wait_until(|| probe.is_sensitive());
    assert_eq!(quality.subtitle().as_deref(), Some(zh.get(K::Video)));
    probe.emit_clicked();
    wait_until(|| probe.is_sensitive());
    assert!(find(&download, &|l: &gtk::Label| l.text() == zh.get(K::Retry)).is_some());
    window.close();
}
pub(crate) fn click_label(root: &gtk::Widget, text: &str) {
    find::<gtk::Label>(root, &|l| l.text() == text)
        .unwrap()
        .ancestor(gtk::Button::static_type())
        .and_downcast::<gtk::Button>()
        .unwrap()
        .emit_clicked()
}
