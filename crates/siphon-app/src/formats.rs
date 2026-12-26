//! Output format selector. The popover is built once so opening stays instant with many probed formats.
use crate::language::{Language, size};
use crate::metadata::{audio_container_label, codec_label, container_label, fps, join};
use gtk4::{self as gtk, gdk, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{AppConfig, DownloadMode, FormatOption, MediaItem, TextKey as K, Translator};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Video,
    Audio,
}

impl Selection {
    fn mode(self) -> DownloadMode {
        match self {
            Self::Video => DownloadMode::Video,
            Self::Audio => DownloadMode::AudioExtract,
        }
    }
    fn key(self) -> K {
        match self {
            Self::Video => K::Video,
            Self::Audio => K::Audio,
        }
    }
}

fn resolution(f: &FormatOption) -> (u32, u32) {
    let s = f.resolution.as_deref().unwrap_or("").trim_end_matches('p');
    let (w, h) = s.split_once('x').unwrap_or(("0", s));
    (h.parse().unwrap_or_default(), w.parse().unwrap_or_default())
}
fn videos(item: &MediaItem) -> Vec<usize> {
    let mut ids: Vec<_> = item
        .formats
        .iter()
        .enumerate()
        .filter_map(|(i, f)| f.has_video().then_some(i))
        .collect();
    ids.sort_by(|&a, &b| {
        let (a, b) = (&item.formats[a], &item.formats[b]);
        let (ah, aw) = resolution(a);
        let (bh, bw) = resolution(b);
        bh.cmp(&ah)
            .then_with(|| {
                b.fps
                    .unwrap_or_default()
                    .total_cmp(&a.fps.unwrap_or_default())
            })
            .then(bw.cmp(&aw))
            .then_with(|| b.format_id.cmp(&a.format_id))
    });
    ids
}
fn codec(f: &FormatOption) -> String {
    codec_label(f.vcodec.as_deref().unwrap_or("—"))
}
fn audio_codec(f: &FormatOption) -> String {
    codec_label(f.acodec.as_deref().unwrap_or("—"))
}
fn audio_container(f: &FormatOption) -> String {
    audio_container_label(f.acodec.as_deref().unwrap_or(""), &f.ext)
}
/// Best original audio-only stream, falling back to the best combined stream.
fn audio(item: &MediaItem) -> Option<&FormatOption> {
    item.formats.iter().rev().find(|f| f.is_audio_only())
}
fn audio_stream(item: &MediaItem) -> Option<&FormatOption> {
    audio(item).or_else(|| {
        videos(item)
            .into_iter()
            .map(|i| &item.formats[i])
            .find(|f| f.has_audio())
    })
}
fn best_video(item: &MediaItem) -> Option<&FormatOption> {
    videos(item).into_iter().next().map(|i| &item.formats[i])
}
fn transfer(source: Option<&FormatOption>, f: &FormatOption) -> Option<u64> {
    if f.is_video_only() {
        f.filesize_bytes?.checked_add(source?.filesize_bytes?)
    } else {
        f.filesize_bytes
    }
}
fn columns(tr: Translator, source: Option<&FormatOption>, f: &FormatOption) -> [String; 5] {
    let ext = container_label(&f.ext);
    [
        f.resolution.clone().unwrap_or_else(|| "—".into()),
        f.fps.map_or_else(|| "—".into(), |v| fps(v, tr)),
        if f.is_video_only() {
            container_label("mkv")
        } else {
            ext
        },
        codec(f),
        size(transfer(source, f)),
    ]
}
fn video_summary(tr: Translator, item: &MediaItem) -> String {
    best_video(item).map_or_else(|| "—".into(), |f| join(columns(tr, audio(item), f)))
}
fn audio_summary(item: &MediaItem) -> String {
    audio_stream(item).map_or_else(
        || "—".into(),
        |f| {
            let audio = audio_codec(f);
            let container = audio_container(f);
            let mut parts = vec![audio];
            if !container.eq_ignore_ascii_case(parts[0].as_str()) {
                parts.push(container);
            }
            parts.push(size(f.filesize_bytes));
            join(parts)
        },
    )
}

const FORMAT_CSS: &str = "
.siphon-row-choice > button,
.siphon-row-choice > button:hover,
.siphon-row-choice > button:active,
.siphon-row-choice > button:checked,
.siphon-row-choice > button:checked:hover,
.siphon-row-choice > button:checked:active {
  background: none;
  box-shadow: none;
  min-height: 0;
  min-width: 0;
  padding: 0;
}
";

fn install_css() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_bytes(&glib::Bytes::from_static(FORMAT_CSS.as_bytes()));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

pub struct Selector {
    menu: gtk::MenuButton,
    value: gtk::Label,
    row: adw::ActionRow,
    checks: RefCell<Vec<(Selection, gtk::Button, gtk::Image)>>,
    pub summary: gtk::Label,
    tr: Cell<Translator>,
    item: RefCell<Option<MediaItem>>,
    pub selected: Cell<Selection>,
}
impl Selector {
    pub fn new(group: &adw::PreferencesGroup, lang: &Language, defaults: &AppConfig) -> Rc<Self> {
        install_css();
        let value = gtk::Label::builder().xalign(1.).build();
        let arrow = gtk::Image::from_icon_name("pan-down-symbolic");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.append(&value);
        content.append(&arrow);
        let menu = gtk::MenuButton::builder()
            .child(&content)
            .has_frame(false)
            .valign(gtk::Align::Center)
            .css_classes(["flat", "siphon-row-choice"])
            .build();
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .activatable_widget(&menu)
            .build();
        lang.text(&row, "title", K::OutputFormat);
        row.add_suffix(&menu);
        group.add(&row);
        let pop = gtk::Popover::builder().halign(gtk::Align::End).build();
        menu.set_popover(Some(&pop));
        let selected = if defaults.default_mode == DownloadMode::AudioExtract {
            Selection::Audio
        } else {
            Selection::Video
        };
        let this = Rc::new(Self {
            checks: Default::default(),
            menu,
            value,
            row,
            summary: gtk::Label::builder()
                .xalign(0.)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .css_classes(["body"])
                .build(),
            tr: Cell::new(lang.current()),
            item: Default::default(),
            selected: Cell::new(selected),
        });
        let weak = Rc::downgrade(&this);
        this.setup(&pop, lang);
        lang.bind(&this.row, move |_, tr| {
            if let Some(s) = weak.upgrade() {
                s.tr.set(tr);
                s.render()
            }
        });
        this
    }
    pub fn update(&self, item: Option<MediaItem>) {
        self.menu.popdown();
        self.item.replace(item);
        self.render()
    }
    pub fn request(&self) -> (DownloadMode, Option<String>) {
        let item = self.item.borrow();
        (
            self.selected.get().mode(),
            item.as_ref().map(|m| m.title.clone()),
        )
    }
    fn render(&self) {
        let tr = self.tr.get();
        let selection = self.selected.get();
        let name = tr.get(selection.key());
        self.value.set_text(name);
        for (choice, button, check) in self.checks.borrow().iter() {
            let active = *choice == selection;
            check.set_opacity(if active { 1. } else { 0. });
            button.update_state(&[gtk::accessible::State::Selected(Some(active))]);
        }
        self.menu
            .set_tooltip_text(Some(&format!("{} · {name}", tr.get(K::OutputFormat))));
        let item = self.item.borrow();
        let Some(m) = item.as_ref() else {
            self.summary.set_text("");
            self.summary.set_tooltip_text(None);
            return;
        };
        let details = match selection {
            Selection::Video => video_summary(tr, m),
            Selection::Audio => audio_summary(m),
        };
        self.summary.set_tooltip_text(Some(tr.get(K::Estimate)));
        self.summary.set_text(&details)
    }
    fn setup(self: &Rc<Self>, pop: &gtk::Popover, lang: &Language) {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
        root.set_width_request(200);
        for choice in [Selection::Video, Selection::Audio] {
            let button = gtk::Button::builder().css_classes(["flat"]).build();
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let check = gtk::Image::from_icon_name("object-select-symbolic");
            line.append(&check);
            let label = gtk::Label::builder().xalign(0.).hexpand(true).build();
            lang.text(&label, "label", choice.key());
            line.append(&label);
            button.set_child(Some(&line));
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.commit(choice)
                }
            });
            root.append(&button);
            self.checks.borrow_mut().push((choice, button, check));
        }
        pop.set_child(Some(&root));
        let weak = Rc::downgrade(self);
        pop.connect_show(move |_| {
            if let Some(s) = weak.upgrade() {
                let selection = s.selected.get();
                if let Some((_, button, _)) = s
                    .checks
                    .borrow()
                    .iter()
                    .find(|(choice, _, _)| *choice == selection)
                {
                    button.grab_focus();
                }
            }
        });
    }
    fn commit(&self, choice: Selection) {
        self.menu.popdown();
        self.selected.set(choice);
        self.render();
    }
}

#[test]
fn best_quality_sources_are_selected_for_both_modes() {
    let stream = |id: &str, height: u32, fps: f32, video: bool, audio: bool| FormatOption {
        format_id: id.into(),
        ext: "mp4".into(),
        resolution: Some(format!("{height}p")),
        fps: Some(fps),
        vcodec: video.then(|| "avc1.64001E".into()),
        acodec: audio.then(|| "mp4a.40.2".into()),
        filesize_bytes: Some(1024),
        note: None,
    };
    let mut item = MediaItem {
        id: "x".into(),
        url: String::new(),
        title: String::new(),
        platform: None,
        uploader: None,
        duration_secs: None,
        thumbnail_url: None,
        formats: vec![
            FormatOption {
                format_id: "low".into(),
                ext: "webm".into(),
                resolution: None,
                fps: None,
                vcodec: Some("none".into()),
                acodec: Some("opus".into()),
                filesize_bytes: Some(512),
                note: None,
            },
            FormatOption {
                format_id: "high".into(),
                ext: "webm".into(),
                resolution: None,
                fps: None,
                vcodec: Some("none".into()),
                acodec: Some("opus".into()),
                filesize_bytes: Some(1024),
                note: None,
            },
            stream("v", 1080, 30., true, false),
            stream("c", 720, 60., true, true),
            stream("fast", 1080, 60., true, false),
        ],
    };
    let tr = Translator::new(siphon_core::Locale::En);
    assert_eq!(videos(&item), [4, 2, 3]);
    let split = columns(tr, audio(&item), best_video(&item).unwrap());
    assert_eq!(split, ["1080p", "60 fps", "MKV", "H.264", "2.0 KiB"]);
    let combined = columns(tr, audio(&item), &item.formats[3]);
    assert_eq!(combined[2], "MP4");
    assert_eq!(combined[4], "1.0 KiB");
    assert_eq!(
        video_summary(tr, &item),
        "1080p · 60 fps · MKV · H.264 · 2.0 KiB"
    );
    assert!(!video_summary(tr, &item).contains("\u{a0}"));
    // Audio keeps the best original stream (last in yt-dlp's worst-to-best order).
    assert_eq!(audio(&item).unwrap().format_id, "high");
    assert_eq!(audio_summary(&item), "Opus · 1.0 KiB");
    assert_eq!(audio(&item).unwrap().acodec.as_deref(), Some("opus"));
    item.formats[1].filesize_bytes = None;
    assert_eq!(columns(tr, audio(&item), &item.formats[2])[4], "—");

    item.formats.retain(|f| !f.is_audio_only());
    assert_eq!(audio(&item), None);
    let fallback = audio_stream(&item).unwrap();
    assert_eq!(fallback.format_id, "c");
    assert_eq!(audio_summary(&item), "AAC · M4A · 1.0 KiB");

    let zh = Translator::new(siphon_core::Locale::ZhCn);
    assert_eq!(columns(zh, None, best_video(&item).unwrap())[1], "60 帧/秒");
}

#[cfg(test)]
mod integration {
    use super::*;
    use gtk::glib;
    use std::time::{Duration, Instant};

    fn settle(ms: u64) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            glib::MainContext::default().iteration(false);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn paint(pop: &gtk::Popover, activate: impl FnOnce()) {
        let start = Instant::now();
        activate();
        let sync = start.elapsed();
        let clock = pop.frame_clock().unwrap();
        let done = Rc::new(Cell::new(false));
        let flag = done.clone();
        let handler = clock.connect_after_paint(move |_| flag.set(true));
        while !done.get() {
            assert!(start.elapsed() < Duration::from_secs(4));
            glib::MainContext::default().iteration(false);
        }
        eprintln!("sync {sync:?}, paint {:?}", start.elapsed());
        clock.disconnect(handler);
        settle(250);
    }

    #[test]
    #[ignore = "requires GTK display"]
    fn output_format_has_only_video_and_audio() {
        // GTK may already be initialized on the thread running the queue test.
        if std::env::var_os("SIPHON_SELECTOR_CHILD").is_none() {
            assert!(
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--ignored",
                        "--exact",
                        "formats::integration::output_format_has_only_video_and_audio",
                        "--nocapture"
                    ])
                    .env("SIPHON_SELECTOR_CHILD", "1")
                    .status()
                    .unwrap()
                    .success()
            );
            return;
        }
        adw::init().unwrap();
        let group = adw::PreferencesGroup::new();
        let lang = Language::new(Translator::new(siphon_core::Locale::En));
        let selector = Selector::new(&group, &lang, &AppConfig::default());
        let window = gtk::Window::builder()
            .default_width(700)
            .default_height(680)
            .child(&group)
            .build();
        window.present();
        settle(300);
        let item = MediaItem {
            id: "x".into(),
            url: String::new(),
            title: "Title".into(),
            platform: None,
            uploader: None,
            duration_secs: None,
            thumbnail_url: None,
            formats: (0..500)
                .map(|i| FormatOption {
                    format_id: i.to_string(),
                    ext: "mp4".into(),
                    resolution: Some(format!("{}p", i + 360)),
                    fps: Some(60.),
                    vcodec: Some(if i % 2 == 0 { "avc1" } else { "none" }.into()),
                    acodec: Some(if i % 2 == 0 { "mp4a.40.2" } else { "opus" }.into()),
                    filesize_bytes: Some(1048576),
                    note: None,
                })
                .collect(),
        };
        let start = Instant::now();
        selector.update(Some(item));
        eprintln!("update {:?}", start.elapsed());
        assert!(selector.summary.text().contains("858p"));
        settle(300);
        assert_eq!(selector.row.title(), "Output format");
        assert!(
            selector
                .row
                .subtitle()
                .as_deref()
                .unwrap_or_default()
                .is_empty()
        );
        assert_eq!(selector.value.text(), "Video");
        assert!(!selector.menu.has_frame());
        assert!(selector.menu.has_css_class("flat"));
        assert!(
            crate::smoke::find::<gtk::Image>(selector.menu.upcast_ref(), &|image| {
                image.icon_name().as_deref() == Some("pan-down-symbolic")
            })
            .is_some()
        );
        let pop = selector.menu.popover().unwrap();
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
        for _ in 0..4 {
            paint(&pop, || selector.menu.popup());
            let mut text = vec![];
            labels(pop.upcast_ref(), &mut text);
            text.retain(|label| !label.is_empty());
            assert_eq!(text, ["Video", "Audio"]);
            assert!(crate::smoke::find::<gtk::ListView>(pop.upcast_ref(), &|_| true).is_none());
            crate::smoke::click_label(pop.upcast_ref(), "Audio");
            assert_eq!(selector.selected.get(), Selection::Audio);
            assert_eq!(selector.value.text(), "Audio");
            assert_eq!(selector.summary.text(), "Opus · 1.0 MiB");
            assert!(selector.summary.text().contains(" · "));
            assert_eq!(
                selector.request(),
                (DownloadMode::AudioExtract, Some("Title".into()))
            );
            selector.menu.popdown();
            settle(100);
            paint(&pop, || selector.menu.popup());
            crate::smoke::click_label(pop.upcast_ref(), "Video");
            assert_eq!(selector.selected.get(), Selection::Video);
            assert_eq!(selector.value.text(), "Video");
            assert_eq!(
                selector.summary.text(),
                "858p · 60 fps · MP4 · H.264 · 1.0 MiB"
            );
            assert_eq!(
                selector.request(),
                (DownloadMode::Video, Some("Title".into()))
            );
            selector.menu.popdown();
            settle(100);
        }
        selector.update(None);
        assert_eq!(selector.request(), (DownloadMode::Video, None));
        assert_eq!(selector.summary.text(), "");
        assert_eq!(selector.selected.get(), Selection::Video);
        window.close();
    }
}
