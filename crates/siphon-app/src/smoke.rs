//! Opt-in GTK integration tests with local synthetic media and fixture tools.
use gtk4::{self as gtk, gio, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{AppConfig, Locale, TextKey as K, Translator};
use std::{
    path::Path,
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
fn button_has_text(button: &gtk::Button, text: &str) -> bool {
    button.label().as_deref() == Some(text)
        || find::<gtk::Label>(button.upcast_ref::<gtk::Widget>(), &|l| l.text() == text).is_some()
}
fn button(root: &gtk::Widget, text: &str) -> gtk::Button {
    find(root, &|b: &gtk::Button| button_has_text(b, text)).unwrap()
}
fn visible_button(root: &gtk::Widget, text: &str) -> bool {
    find(root, &|b: &gtk::Button| {
        button_has_text(b, text) && b.is_visible()
    })
    .is_some()
}
fn has_label(root: &gtk::Widget, text: &str) -> bool {
    find(root, &|l: &gtk::Label| l.text() == text).is_some()
}
fn no_wide_separator(root: &gtk::Widget) -> bool {
    find(root, &|l: &gtk::Label| {
        l.is_visible() && (l.text().contains("  ·") || l.text().contains("·  "))
    })
    .is_none()
}
fn combo_items(row: &adw::ComboRow) -> Vec<String> {
    let model = row.model().unwrap().downcast::<gtk::StringList>().unwrap();
    (0..model.n_items())
        .map(|i| model.string(i).unwrap().to_string())
        .collect()
}
fn label_contains(root: &gtk::Widget, needle: &str) -> bool {
    let needle = needle.to_string();
    find(root, &|l: &gtk::Label| {
        l.is_visible() && l.text().contains(needle.as_str())
    })
    .is_some()
}
fn custom_entry(root: &gtk::Widget, title: &str) -> gtk::Entry {
    let row = find::<adw::PreferencesRow>(root, &|row| row.title() == title)
        .unwrap_or_else(|| panic!("missing row {title}"));
    find::<gtk::Entry>(row.upcast_ref(), &|_| true).expect("embedded entry")
}
fn find_drop_target(root: &gtk::Widget, name: &str) -> Option<gtk::DropTarget> {
    let controllers = root.observe_controllers();
    for i in 0..controllers.n_items() {
        if let Some(item) = controllers.item(i)
            && let Ok(target) = item.downcast::<gtk::DropTarget>()
            && target.name().as_deref() == Some(name)
        {
            return Some(target);
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(target) = find_drop_target(&node, name) {
            return Some(target);
        }
        child = node.next_sibling();
    }
    None
}
/// Simulates the GtkDropTarget "drop" signal with a local file.
pub(crate) fn drop_file(root: &gtk::Widget, path: &Path) {
    use glib::translate::{FromGlib, ToGlibPtr};
    let target = find_drop_target(root, "siphon-drop-file").expect("file drop target");
    let file = gio::File::for_path(path);
    let inner = file.to_value();
    let outer = unsafe {
        glib::Value::from_type_unchecked(glib::Type::from_glib(
            glib::gobject_ffi::g_value_get_type(),
        ))
    };
    unsafe {
        glib::gobject_ffi::g_value_set_boxed(
            outer.to_glib_none().0 as *mut _,
            inner.to_glib_none().0 as *const _,
        );
    }
    let accepted = target.emit_by_name::<bool>("drop", &[&outer, &0.0_f64, &0.0_f64]);
    assert!(accepted, "drop handler should accept {}", path.display());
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
fn run_ffmpeg(args: &[&str], output: &Path) {
    assert!(
        Command::new("ffmpeg")
            .args(["-v", "error"])
            .args(args)
            .arg(output)
            .status()
            .unwrap()
            .success()
    );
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
        run_ffmpeg(&["-f", "lavfi", "-i", "sine=duration=1"], &source);
        let corrupt = dir.path().join("broken.mkv");
        std::fs::write(&corrupt, b"not media").unwrap();
        let multi = dir.path().join("multi.mkv");
        run_ffmpeg(
            &[
                "-f",
                "lavfi",
                "-i",
                "sine=duration=1",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=2",
                "-map",
                "0:a",
                "-map",
                "1:a",
                "-c:a:0",
                "aac",
                "-ac:a:0",
                "2",
                "-c:a:1",
                "flac",
                "-ac:a:1",
                "1",
                "-metadata:s:a:1",
                "language=zho",
            ],
            &multi,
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
        let add = button(&local, tr.get(K::Add));
        // Empty drop zone with no manual Analyze step and no merge form.
        assert!(
            find::<gtk::Label>(&local, &|l| {
                l.is_visible() && l.text() == tr.get(K::DropHere)
            })
            .is_some()
        );
        assert!(visible_button(&local, tr.get(K::ChooseFile)));
        assert_eq!(
            tr.get(K::ChooseFile),
            if locale == Locale::En {
                "Choose file"
            } else {
                "选择文件"
            }
        );
        assert!(!has_label(&local, "Choose File"));
        assert!(!label_contains(&local, "Extract Audio"));
        assert!(!label_contains(&local, "提取音频"));
        assert!(!add.is_visible());
        assert!(!label_contains(&local, "Merge Video and Audio"));
        assert!(!label_contains(&local, "合并视频和音频"));
        assert!(
            find::<gtk::Button>(&local, &|b| b.label().as_deref() == Some(tr.get(K::Probe)))
                .is_none()
        );
        assert!(find::<gtk::Label>(&local, &|l| l.text() == tr.get(K::Analyzing)).is_none());

        // A corrupt file reports an inline error with retry and change-file paths.
        drop_file(&local, &corrupt);
        wait_until(|| {
            find::<gtk::Label>(&local, &|l| l.is_visible() && l.has_css_class("error")).is_some()
        });
        assert!(visible_button(&local, tr.get(K::Retry)));
        assert!(visible_button(&local, tr.get(K::ChangeFile)));
        let change_button = find::<gtk::Button>(&local, &|b| {
            b.is_visible()
                && find::<gtk::Label>(b.upcast_ref::<gtk::Widget>(), &|l| {
                    l.text() == tr.get(K::ChangeFile)
                })
                .is_some()
        })
        .expect("change-file error action");
        assert!(
            find::<gtk::Image>(change_button.upcast_ref::<gtk::Widget>(), &|image| {
                image.icon_name().as_deref() == Some("document-open-symbolic")
            })
            .is_some()
        );
        assert!(!add.is_visible());
        button(&local, tr.get(K::Retry)).emit_clicked();
        wait_until(|| {
            find::<gtk::Label>(&local, &|l| l.is_visible() && l.has_css_class("error")).is_some()
        });
        assert!(!add.is_visible());

        // Dropping a valid file analyzes it automatically without an Analyze click.
        drop_file(&local, &source);
        wait_until(|| add.is_sensitive());
        assert!(add.is_visible());
        assert!(
            find::<gtk::Label>(&local, &|l| l.text() == "sample.wav"
                && l.tooltip_text().as_deref() == source.to_str())
            .is_some()
        );
        let media_caption = find::<gtk::Label>(&local, &|l| {
            l.is_visible() && l.text() == tr.get(K::MediaFile)
        })
        .expect("Media file caption");
        assert!(media_caption.has_css_class("caption"));
        assert!(media_caption.has_css_class("dim-label"));
        assert!(label_contains(&local, "WAV · 0:01"), "{locale:?}");
        assert!(label_contains(&local, tr.get(K::Mono)));
        assert!(no_wide_separator(&local));
        let format_row = find::<adw::ComboRow>(&local, &|r| r.title() == tr.get(K::OutputFormat))
            .expect("output format dropdown");
        assert!(find::<adw::ComboRow>(&local, &|r| r.title() == tr.get(K::Format)).is_none());
        let formats = combo_items(&format_row);
        assert_eq!(formats, ["MP3", "M4A", "FLAC", "Opus"]);
        assert_eq!(format_row.selected(), 0);
        let track_row = find::<adw::ComboRow>(&local, &|r| r.title() == tr.get(K::Track))
            .expect("track selector exists but hidden for one track");
        assert!(!track_row.is_visible());
        let name_row = custom_entry(&local, tr.get(K::Filename));
        assert_eq!(name_row.text(), "sample");
        let folder_row = custom_entry(&local, tr.get(K::Destination));
        assert_eq!(
            crate::flow::expand_home(Path::new(folder_row.text().as_str())),
            dir.path()
        );
        assert_eq!(gtk::prelude::EntryExt::alignment(&folder_row), 0.);
        let expected_folder = crate::flow::expand_home(Path::new(folder_row.text().as_str()));
        assert_eq!(
            folder_row.tooltip_text().as_deref(),
            Some(expected_folder.to_string_lossy().as_ref())
        );
        let change = find::<gtk::Button>(&local, &|b| {
            b.is_visible() && b.tooltip_text().as_deref() == Some(tr.get(K::ChangeFile))
        })
        .expect("choose another file action");
        assert_eq!(
            change.icon_name().as_deref(),
            Some("document-open-symbolic")
        );
        let browse = find::<gtk::Button>(&local, &|b| {
            b.is_visible() && b.tooltip_text().as_deref() == Some(tr.get(K::Browse))
        })
        .expect("output folder browse action");
        assert_eq!(browse.icon_name().as_deref(), Some("folder-open-symbolic"));
        assert!(browse.has_css_class("flat"));
        // Output name is directly editable without a pencil toggle.
        assert!(find::<gtk::ToggleButton>(&local, &|_| true).is_none());
        // A path or empty name is rejected with the localized output-name message.
        let name_row = custom_entry(&local, tr.get(K::Filename));
        name_row.set_text("folder/sample");
        add.emit_clicked();
        assert!(
            find::<gtk::Label>(&local, &|l| {
                l.is_visible() && l.has_css_class("error") && l.text() == tr.get(K::InvalidName)
            })
            .is_some(),
            "{locale:?}"
        );
        name_row.set_text("sample");
        add.emit_clicked();
        add.emit_clicked();
        stack.set_visible_child_name("queue");
        let queue = stack.visible_child().unwrap();
        let page = stack.page(&queue);
        assert_eq!(page.badge_number(), 2);
        let tools_meta = format!("{} · MP3", tr.get(K::Tools));
        assert!(has_label(&queue, &tools_meta), "{locale:?} {tools_meta}");
        assert!(!label_contains(&queue, "Extract Audio"));
        assert!(!label_contains(&queue, "提取音频"));
        assert!(no_wide_separator(&queue));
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
        let local = stack.visible_child().unwrap();
        let add = button(&local, tr.get(K::Add));

        // Multi-track files reveal the track selector and update summary metadata.
        drop_file(&local, &multi);
        wait_until(|| add.is_sensitive());
        let track_row = find::<adw::ComboRow>(&local, &|r| r.title() == tr.get(K::Track)).unwrap();
        wait_until(|| track_row.is_visible());
        assert_eq!(
            track_row
                .model()
                .unwrap()
                .downcast::<gtk::StringList>()
                .unwrap()
                .n_items(),
            2
        );
        assert_eq!(track_row.selected(), 0);
        let track_items = combo_items(&track_row);
        assert_eq!(
            track_items,
            [
                format!("1 · AAC · {}", tr.get(K::Stereo)),
                format!("2 · FLAC · ZHO · {}", tr.get(K::Mono)),
            ]
        );
        assert!(label_contains(&local, "MKV"));
        assert!(label_contains(&local, "AAC"));
        assert!(label_contains(&local, tr.get(K::Stereo)));
        assert!(
            find::<gtk::Label>(&local, &|l| {
                l.is_visible()
                    && l.text().contains("MKV · ")
                    && l.text().contains(" · AAC · ")
                    && !l.text().contains("  ")
            })
            .is_some(),
            "{locale:?}"
        );
        assert!(no_wide_separator(&local));
        track_row.set_selected(1);
        wait_until(|| label_contains(&local, "FLAC"));
        assert!(label_contains(&local, tr.get(K::Mono)));
        assert!(no_wide_separator(&local));
        assert_eq!(custom_entry(&local, tr.get(K::Filename)).text(), "multi");
        assert!(has_label(&local, tr.get(K::MediaFile)));
        // Add to queue uses the selected track and audio format.
        let name_row = custom_entry(&local, tr.get(K::Filename));
        name_row.set_text("multi-out");
        let format_row =
            find::<adw::ComboRow>(&local, &|r| r.title() == tr.get(K::OutputFormat)).unwrap();
        format_row.set_selected(2);
        add.emit_clicked();
        stack.set_visible_child_name("queue");
        let flac_meta = format!("{} · FLAC", tr.get(K::Tools));
        assert!(has_label(&queue, &flac_meta), "{locale:?} {flac_meta}");
        wait_until(|| page.badge_number() == 0);
        let extracted = dir.path().join("multi-out.flac");
        assert!(extracted.metadata().unwrap().len() > 0);
        assert!(find::<gtk::Label>(&queue, &|l| l.text() == "multi.mkv").is_some());
        button(&queue, tr.get(K::Clear)).emit_clicked();
        assert!(find(&queue, &|p: &adw::StatusPage| p.is_visible()).is_some());

        // Preferences remains localizable and preserves the Tools folder display.
        window.lookup_action("preferences").unwrap().activate(None);
        wait_until(|| window.visible_dialog().is_some());
        let dialog = window.visible_dialog().unwrap();
        assert_eq!(dialog.title(), tr.get(K::Preferences));
        let prefs = dialog.upcast_ref::<gtk::Widget>();
        let download_format =
            find::<adw::ComboRow>(prefs, &|r| r.title() == tr.get(K::DownloadFormat))
                .expect("Download format preference");
        assert_eq!(
            combo_items(&download_format),
            [tr.get(K::Video), tr.get(K::Audio)]
        );
        let audio_format = find::<adw::ComboRow>(prefs, &|r| r.title() == tr.get(K::Format))
            .expect("Audio format preference");
        assert_eq!(combo_items(&audio_format), ["MP3", "M4A", "FLAC", "Opus"]);
        assert!(has_label(prefs, tr.get(K::Destination)));
        assert!(!has_label(prefs, "Save as"));
        assert!(!has_label(prefs, "保存为"));
        dialog.close();
        wait_until(|| window.visible_dialog().is_none());

        // Closing with unfinished work asks for confirmation.
        stack.set_visible_child_name("tools");
        let local = stack.visible_child().unwrap();
        let add = button(&local, tr.get(K::Add));
        drop_file(&local, &source);
        wait_until(|| add.is_sensitive());
        let name_row = custom_entry(&local, tr.get(K::Filename));
        name_row.set_text("closing");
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
  *--dump-single-json*) echo '{"id":"test","title":"Sample","uploader":"Studio","extractor_key":"Youtube","duration":12,"formats":[{"format_id":"41","ext":"mp4","vcodec":"h264","acodec":"aac","height":720,"fps":30},{"format_id":"43","ext":"mp4","vcodec":"h264","height":1080,"fps":60},{"format_id":"42","ext":"mp4","vcodec":"h264","acodec":"aac","height":720,"fps":30}]}' ;;
  *) exit 1 ;;
esac
"#,
    )
    .unwrap();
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
    let tools = stack.child_by_name("tools").unwrap();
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
    let format_tooltip =
        |tr: Translator, value: &str| format!("{} · {value}", tr.get(K::OutputFormat));
    let output_format = find(&download, &|r: &adw::ActionRow| {
        r.title() == en.get(K::OutputFormat)
    })
    .unwrap();
    assert!(
        output_format
            .subtitle()
            .as_deref()
            .unwrap_or_default()
            .is_empty()
    );
    assert!(label_contains(output_format.upcast_ref(), en.get(K::Video)));
    assert!(find(&download, &|r: &adw::ActionRow| r.title() == "Save as").is_none());
    let menu_button = find(output_format.upcast_ref(), &|_: &gtk::MenuButton| true).unwrap();
    assert!(!menu_button.has_frame());
    assert!(menu_button.has_css_class("flat"));
    assert_eq!(
        menu_button.tooltip_text().as_deref(),
        Some(format_tooltip(en, en.get(K::Video)).as_str())
    );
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
    let prefs = dialog.upcast_ref::<gtk::Widget>();
    let folder = entry(&download, en.get(K::Destination));
    assert!(folder.text().starts_with("~/"));
    assert_eq!(crate::flow::output_dir(&folder), dir.path());
    let tools_folder = custom_entry(&tools, en.get(K::Destination));
    assert!(tools_folder.text().starts_with("~/"));
    assert_eq!(
        crate::flow::expand_home(Path::new(tools_folder.text().as_str())),
        dir.path()
    );
    assert_eq!(gtk::prelude::EntryExt::alignment(&tools_folder), 0.);
    let tools_folder_path = crate::flow::expand_home(Path::new(tools_folder.text().as_str()));
    assert_eq!(
        tools_folder.tooltip_text().as_deref(),
        Some(tools_folder_path.to_string_lossy().as_ref())
    );
    assert!(entry(prefs, en.get(K::Destination)).title() == en.get(K::Destination));
    let download_format = combo(prefs, en.get(K::DownloadFormat));
    assert_eq!(
        combo_items(&download_format),
        [en.get(K::Video), en.get(K::Audio)]
    );
    let audio_format = combo(prefs, en.get(K::Format));
    assert_eq!(combo_items(&audio_format), ["MP3", "M4A", "FLAC", "Opus"]);
    assert!(find::<adw::ComboRow>(prefs, &|r| r.title() == "Save as").is_none());
    entry(prefs, en.get(K::Destination)).set_text("~");
    let language = combo(prefs, en.get(K::Language));
    let cookies = entry(prefs, en.get(K::Cookies));
    cookies.set_text(jar.to_str().unwrap());
    let proxy = find::<adw::PasswordEntryRow>(prefs, &|_| true).unwrap();
    proxy.set_text("http://proxy.invalid");
    language.set_selected(2);
    assert_eq!(dialog.title(), zh.get(K::Preferences));
    assert_eq!(proxy.title(), zh.get(K::Proxy));
    assert_eq!(download_format.title(), zh.get(K::DownloadFormat));
    assert_eq!(audio_format.title(), zh.get(K::Format));
    assert!(entry(prefs, zh.get(K::Destination)).title() == zh.get(K::Destination));
    assert_eq!(
        combo_items(&download_format),
        [zh.get(K::Video), zh.get(K::Audio)]
    );
    assert!(!label_contains(&tools, "Extract Audio"));
    assert!(!label_contains(&tools, "提取音频"));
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
    assert!(find::<gtk::Label>(&tools, &|l| l.text() == zh.get(K::DropHere)).is_some());
    assert!(
        find::<adw::PreferencesGroup>(prefs, &|group| group.title()
            == zh.get(K::DependenciesGroupTitle))
        .is_some()
    );
    language.set_selected(0);
    assert_eq!(dialog.title(), en.get(K::Preferences));
    assert!(find::<gtk::Label>(&tools, &|l| l.text() == en.get(K::DropHere)).is_some());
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
    // Output format has exactly two first-level choices: Video and Audio.
    menu_button.popup();
    let pop = menu_button.popover().unwrap();
    wait_until(|| pop.is_mapped());
    fn labels(root: &gtk::Widget, found: &mut Vec<String>) {
        if let Some(label) = root.downcast_ref::<gtk::Label>() {
            found.push(label.text().to_string());
        }
        let mut child = root.first_child();
        while let Some(node) = child {
            labels(&node, found);
            child = node.next_sibling();
        }
    }
    let mut choices = vec![];
    labels(pop.upcast_ref(), &mut choices);
    assert_eq!(choices, [zh.get(K::Video), zh.get(K::Audio)]);
    crate::smoke::click_label(pop.upcast_ref(), zh.get(K::Audio));
    assert!(label_contains(output_format.upcast_ref(), zh.get(K::Audio)));
    assert_eq!(
        menu_button.tooltip_text().as_deref(),
        Some(format_tooltip(zh, zh.get(K::Audio)).as_str())
    );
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
    assert!(label_contains(output_format.upcast_ref(), zh.get(K::Audio)));
    assert_eq!(
        menu_button.tooltip_text().as_deref(),
        Some(format_tooltip(zh, zh.get(K::Audio)).as_str())
    );
    // Audio keeps the best original stream, summarized without transcode targets.
    assert!(label_contains(&download, "AAC · M4A · —"));
    assert!(label_contains(&download, "Studio · YouTube · 0:12"));
    assert!(no_wide_separator(&download));
    wait_until(|| menu_button.is_mapped());
    menu_button.popup();
    let pop = menu_button.popover().unwrap();
    wait_until(|| pop.is_mapped());
    wait_until(|| pop.width() > 0);
    assert!(pop.width() <= window.width());
    crate::smoke::click_label(pop.upcast_ref(), zh.get(K::Video));
    assert!(label_contains(output_format.upcast_ref(), zh.get(K::Video)));
    assert_eq!(
        menu_button.tooltip_text().as_deref(),
        Some(format_tooltip(zh, zh.get(K::Video)).as_str())
    );
    assert!(label_contains(
        &download,
        "1080p · 60 帧/秒 · MKV · H.264 · —"
    ));
    assert!(no_wide_separator(&download));
    let add = button(&download, zh.get(K::Add));
    add.emit_clicked();
    add.emit_clicked();
    let preview = preferences();
    combo(preview.upcast_ref(), zh.get(K::Language)).set_selected(1);
    assert_eq!(page.badge_number(), 2);
    assert!(label_contains(output_format.upcast_ref(), en.get(K::Video)));
    assert_eq!(
        menu_button.tooltip_text().as_deref(),
        Some(format_tooltip(en, en.get(K::Video)).as_str())
    );
    assert!(label_contains(
        &download,
        "1080p · 60 fps · MKV · H.264 · —"
    ));
    assert!(no_wide_separator(&download));
    assert!(no_wide_separator(&queue));
    assert!(label_contains(&download, "Sample"));
    assert!(find::<gtk::Label>(&queue, &|l| l.text() == en.get(K::Pending)).is_some());
    assert_eq!(add.label().as_deref(), Some(en.get(K::Add)));
    wait_until(|| page.badge_number() == 0);
    assert!(button(&queue, en.get(K::Retry)).is_visible());
    preview.close();
    wait_until(|| window.visible_dialog().is_none());
    assert!(label_contains(output_format.upcast_ref(), zh.get(K::Video)));
    assert_eq!(
        menu_button.tooltip_text().as_deref(),
        Some(format_tooltip(zh, zh.get(K::Video)).as_str())
    );
    assert!(button(&queue, zh.get(K::Retry)).is_visible());
    let args = fs::read_to_string(config.join("args")).unwrap();
    assert_eq!(args.lines().count(), 3);
    assert!(args.lines().all(|line| line.contains("--cookies ")
        && line.contains("--proxy http://proxy.invalid")
        && !line.contains("--cookies-from-browser")));
    assert_eq!(
        args.matches("-f bv*+ba/b --merge-output-format mkv")
            .count(),
        2
    );
    // Choosing Audio keeps the original stream and never selects a transcode target.
    menu_button.popup();
    let pop = menu_button.popover().unwrap();
    wait_until(|| pop.is_mapped());
    crate::smoke::click_label(pop.upcast_ref(), zh.get(K::Audio));
    assert!(label_contains(output_format.upcast_ref(), zh.get(K::Audio)));
    assert_eq!(
        menu_button.tooltip_text().as_deref(),
        Some(format_tooltip(zh, zh.get(K::Audio)).as_str())
    );
    add.emit_clicked();
    wait_until(|| page.badge_number() == 0);
    let args = fs::read_to_string(config.join("args")).unwrap();
    let last = args.lines().last().unwrap();
    assert!(
        last.contains("-f ba/b")
            && last.contains("-x --audio-format best")
            && !last.contains("--audio-format mp3")
            && !last.contains("--audio-format flac")
            && !last.contains("--audio-format m4a")
            && !last.contains("--audio-format opus"),
        "{last}"
    );
    menu_button.popup();
    let pop = menu_button.popover().unwrap();
    wait_until(|| pop.is_mapped());
    crate::smoke::click_label(pop.upcast_ref(), zh.get(K::Video));
    assert!(label_contains(output_format.upcast_ref(), zh.get(K::Video)));
    assert_eq!(
        menu_button.tooltip_text().as_deref(),
        Some(format_tooltip(zh, zh.get(K::Video)).as_str())
    );
    menu_button.popdown();
    probe.emit_clicked();
    url.set_text("changed");
    wait_until(|| probe.is_sensitive());
    assert!(label_contains(output_format.upcast_ref(), zh.get(K::Video)));
    assert_eq!(
        menu_button.tooltip_text().as_deref(),
        Some(format_tooltip(zh, zh.get(K::Video)).as_str())
    );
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
