//! The display order is independent of yt-dlp's worst-to-best preference order.
use crate::{
    flow::AUDIO,
    language::{Language, size},
};
use gtk4 as gtk;
use libadwaita::{self as adw, prelude::*};
use siphon_core::{TextKey as K, *};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Selection {
    Auto,
    Video(usize),
    Audio(AudioFormat),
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
        .rev()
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
    });
    ids
}
fn codec(f: &FormatOption) -> &str {
    match f
        .vcodec
        .as_deref()
        .unwrap_or("—")
        .split('.')
        .next()
        .unwrap()
    {
        "avc1" | "avc3" | "h264" => "H.264",
        "hev1" | "hvc1" | "hevc" => "HEVC",
        "av01" => "AV1",
        "vp9" | "vp09" => "VP9",
        c => c,
    }
}
fn audio(item: &MediaItem) -> Option<&FormatOption> {
    item.formats.iter().rev().find(|f| f.is_audio_only())
}
fn best(item: &MediaItem) -> Option<&FormatOption> {
    let formats = || item.formats.iter().rev();
    audio(item)
        .and_then(|_| formats().find(|f| f.is_video_only()))
        .or_else(|| formats().find(|f| f.has_video() && f.has_audio()))
}
fn transfer(source: Option<&FormatOption>, f: &FormatOption) -> Option<u64> {
    if f.is_video_only() {
        f.filesize_bytes?.checked_add(source?.filesize_bytes?)
    } else {
        f.filesize_bytes
    }
}
fn columns(source: Option<&FormatOption>, f: &FormatOption) -> [String; 5] {
    let ext = f.ext.to_uppercase();
    [
        f.resolution.clone().unwrap_or_else(|| "—".into()),
        f.fps.map_or_else(
            || "— fps".into(),
            |v| format!("{} fps", (v * 100.).round() / 100.),
        ),
        if f.is_video_only() { "MKV".into() } else { ext },
        codec(f).into(),
        size(transfer(source, f)),
    ]
}

#[derive(Clone)]
struct Quality {
    index: usize,
    text: String,
    tip: String,
}
pub struct Selector {
    current: gtk::Label,
    checks: RefCell<Vec<(Selection, gtk::Button, gtk::Image)>>,
    qualities: gtk::gio::ListStore,
    indices: RefCell<Vec<usize>>,
    menu: gtk::MenuButton,
    row: adw::ActionRow,
    pub summary: gtk::Label,
    tr: Cell<Translator>,
    item: RefCell<Option<MediaItem>>,
    pub selected: Cell<Selection>,
}
impl Selector {
    pub fn new(group: &adw::PreferencesGroup, lang: &Language, defaults: &AppConfig) -> Rc<Self> {
        let menu = gtk::MenuButton::builder()
            .icon_name("pan-down-symbolic")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .activatable_widget(&menu)
            .build();
        lang.text(&row, "title", K::Mode);
        row.add_suffix(&menu);
        group.add(&row);
        let pop = gtk::Popover::builder().halign(gtk::Align::End).build();
        menu.set_popover(Some(&pop));
        let selected = if defaults.default_mode == DownloadMode::AudioExtract {
            Selection::Audio(defaults.default_audio_format)
        } else {
            Selection::Auto
        };
        let this = Rc::new(Self {
            current: gtk::Label::builder()
                .css_classes(["caption"])
                .margin_top(6)
                .margin_bottom(4)
                .max_width_chars(29)
                .ellipsize(gtk::pango::EllipsizeMode::Middle)
                .build(),
            checks: Default::default(),
            qualities: gtk::gio::ListStore::new::<gtk::glib::BoxedAnyObject>(),
            indices: Default::default(),
            menu,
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
        if matches!(self.selected.get(), Selection::Video(_)) {
            self.selected.set(Selection::Auto)
        }
        let mut indices = Vec::new();
        let mut rows = Vec::new();
        if let Some(m) = &item {
            let mut seen = std::collections::HashSet::new();
            let source = audio(m);
            for index in videos(m) {
                let f = &m.formats[index];
                if f.is_video_only() && source.is_none() {
                    continue;
                }
                let [resolution, fps, container, codec, size] = columns(source, f);
                let text = format!("{resolution} · {fps}\n{container} · {codec} · {size}");
                if !seen.insert(text.clone()) {
                    continue;
                }
                indices.push(index);
                rows.push(gtk::glib::BoxedAnyObject::new(Quality {
                    index,
                    text,
                    tip: format!("{} · #{}", f.vcodec.as_deref().unwrap_or("—"), f.format_id),
                }));
            }
        }
        self.indices.replace(indices);
        self.qualities.splice(0, self.qualities.n_items(), &rows);
        self.item.replace(item);
        self.render()
    }
    pub fn request(&self) -> (Option<String>, Option<String>) {
        let item = self.item.borrow();
        let id = match self.selected.get() {
            Selection::Video(i) => item.as_ref().map(|m| m.formats[i].format_id.clone()),
            _ => None,
        };
        (id, item.as_ref().map(|m| m.title.clone()))
    }
    fn render(&self) {
        let tr = self.tr.get();
        let item = self.item.borrow();
        let selection = self.selected.get();
        let name = match selection {
            Selection::Auto => tr
                .get(if item.is_some() { K::Best } else { K::Video })
                .to_owned(),
            Selection::Video(i) => {
                let m = item.as_ref().unwrap();
                let f = &m.formats[i];
                format!(
                    "{} · {} · #{}",
                    f.resolution.as_deref().unwrap_or("—"),
                    codec(f),
                    f.format_id
                )
            }
            Selection::Audio(f) => f.label().into(),
        };
        self.row.set_subtitle(&name);
        let current = if selection == Selection::Auto {
            tr.get(K::Best)
        } else {
            &name
        };
        self.current.set_text(&format!("✓  {current}"));
        self.current.set_tooltip_text(Some(current));
        for (choice, button, check) in self.checks.borrow().iter() {
            let active = *choice == selection;
            check.set_opacity(if active { 1. } else { 0. });
            button.update_state(&[gtk::accessible::State::Selected(Some(active))]);
        }
        self.menu
            .set_tooltip_text(Some(&format!("{} · {name}", tr.get(K::Mode))));
        let Some(m) = item.as_ref() else {
            self.summary
                .set_text(if let Selection::Audio(f) = selection {
                    f.label()
                } else {
                    ""
                });
            return;
        };
        let details = match selection {
            Selection::Audio(f) => {
                let source = audio(m).or_else(|| {
                    m.formats
                        .iter()
                        .rev()
                        .find(|v| v.has_video() && v.has_audio())
                });
                format!(
                    "{} · {}",
                    f.label(),
                    size(source.and_then(|s| s.filesize_bytes))
                )
            }
            _ => {
                let format = if let Selection::Video(i) = selection {
                    Some(&m.formats[i])
                } else {
                    best(m)
                };
                format.map_or_else(
                    || "—".into(),
                    |f| {
                        columns(audio(m), f)
                            .map(|part| part.replace(' ', "\u{a0}"))
                            .join(" · ")
                    },
                )
            }
        };
        self.summary.set_tooltip_text(Some(tr.get(K::Estimate)));
        self.summary.set_text(&details)
    }
    fn setup(self: &Rc<Self>, pop: &gtk::Popover, lang: &Language) {
        let stack = gtk::Stack::builder()
            .vhomogeneous(false)
            .hhomogeneous(false)
            .build();
        let root = gtk::Box::new(gtk::Orientation::Vertical, 2);
        root.set_width_request(230);
        stack.add_named(&root, Some("root"));
        let video = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let audio = gtk::Box::new(gtk::Orientation::Vertical, 2);
        audio.set_width_request(230);
        for (key, page, list) in [(K::Video, "video", &video), (K::Audio, "audio", &audio)] {
            let button = gtk::Button::builder().css_classes(["flat"]).build();
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let title = gtk::Label::builder().xalign(0.).hexpand(true).build();
            lang.text(&title, "label", key);
            line.append(&title);
            line.append(&gtk::Image::from_icon_name("go-next-symbolic"));
            button.set_child(Some(&line));
            root.append(&button);
            stack.add_named(list, Some(page));
            let back = gtk::Button::builder().css_classes(["flat"]).build();
            lang.text(&back, "tooltip-text", K::Back);
            let bar = adw::ButtonContent::builder()
                .icon_name("go-previous-symbolic")
                .build();
            lang.text(&bar, "label", key);
            back.set_child(Some(&bar));
            list.append(&back);
            let weak = stack.downgrade();
            button.connect_clicked(move |_| {
                if let Some(stack) = weak.upgrade() {
                    stack.set_visible_child_name(page);
                    stack.child_focus(gtk::DirectionType::TabForward);
                }
            });
            let weak = stack.downgrade();
            let opener = button.downgrade();
            back.connect_clicked(move |_| {
                if let Some(stack) = weak.upgrade() {
                    stack.set_visible_child_name("root");
                    if let Some(button) = opener.upgrade() {
                        button.grab_focus();
                    }
                }
            });
        }
        root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        root.append(&self.current);
        let add = |list: &gtk::Box, choice: Selection, text: &str| {
            let button = gtk::Button::builder().css_classes(["flat"]).build();
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let check = gtk::Image::from_icon_name("object-select-symbolic");
            line.append(&check);
            let label = gtk::Label::new(Some(text));
            line.append(&label);
            button.set_child(Some(&line));
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.commit(choice)
                }
            });
            list.append(&button);
            self.checks.borrow_mut().push((choice, button, check));
            label
        };
        lang.text(&add(&video, Selection::Auto, ""), "label", K::Best);
        for f in AUDIO {
            add(&audio, Selection::Audio(f), f.label());
        }
        let factory = gtk::SignalListItemFactory::new();
        let weak = Rc::downgrade(self);
        factory.connect_bind(move |_, obj| {
            let Some(s) = weak.upgrade() else { return };
            let row = obj.downcast_ref::<gtk::ListItem>().unwrap();
            let data = row
                .item()
                .and_downcast::<gtk::glib::BoxedAnyObject>()
                .unwrap();
            let quality = data.borrow::<Quality>();
            let selected = s.selected.get() == Selection::Video(quality.index);
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let check = gtk::Image::from_icon_name("object-select-symbolic");
            check.set_opacity(if selected { 1. } else { 0. });
            line.append(&check);
            let label = gtk::Label::builder()
                .label(&quality.text)
                .xalign(0.)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .margin_top(5)
                .margin_bottom(5)
                .build();
            line.append(&label);
            // Recycled list items can outlive a live language switch.
            let weak = Rc::downgrade(&s);
            let tip = quality.tip.clone();
            line.set_has_tooltip(true);
            line.connect_query_tooltip(move |_, _, _, _, tooltip| {
                let Some(s) = weak.upgrade() else {
                    return false;
                };
                tooltip.set_text(Some(&format!("{} · {}", tip, s.tr.get().get(K::Estimate))));
                true
            });
            line.update_state(&[gtk::accessible::State::Selected(Some(selected))]);
            row.set_child(Some(&line));
        });
        let list = gtk::ListView::builder()
            .model(&gtk::NoSelection::new(Some(self.qualities.clone())))
            .factory(&factory)
            .single_click_activate(true)
            .build();
        let weak = Rc::downgrade(self);
        list.connect_activate(move |_, pos| {
            if let Some(s) = weak.upgrade()
                && let Some(data) = s
                    .qualities
                    .item(pos)
                    .and_downcast::<gtk::glib::BoxedAnyObject>()
            {
                let index = data.borrow::<Quality>().index;
                s.commit(Selection::Video(index));
            }
        });
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(280)
            .child(&list)
            .build();
        video.append(&scroll);
        pop.set_child(Some(&stack));
        pop.connect_show(move |pop| {
            stack.set_visible_child_name("root");
            let (width, height) = pop
                .root()
                .and_downcast::<gtk::Window>()
                .map_or((360, 480), |w| (w.width(), w.height()));
            video.set_width_request((width - 80).clamp(220, 350));
            scroll.set_max_content_height((height - 260).clamp(110, 300));
            scroll.vadjustment().set_value(0.);
        });
    }
    fn commit(&self, choice: Selection) {
        self.menu.popdown();
        let previous = self.selected.replace(choice);
        self.render();
        // Only the two check marks can have changed.
        for selected in [previous, choice] {
            if let Selection::Video(index) = selected
                && let Some(pos) = self.indices.borrow().iter().position(|&i| i == index)
            {
                // GTK reuses the existing binding when item identity is unchanged.
                let old = self
                    .qualities
                    .item(pos as u32)
                    .and_downcast::<gtk::glib::BoxedAnyObject>()
                    .unwrap();
                let replacement = gtk::glib::BoxedAnyObject::new(old.borrow::<Quality>().clone());
                self.qualities.splice(pos as u32, 1, &[replacement]);
            }
        }
    }
}

#[test]
fn choices_match_source_and_merge_behavior() {
    let stream = |id: &str, height: u32, fps: f32, video: bool, audio: bool| FormatOption {
        format_id: id.into(),
        ext: "mp4".into(),
        resolution: Some(format!("{height}p")),
        fps: Some(fps),
        vcodec: video.then(|| "avc1.64001E".into()),
        acodec: audio.then(|| "aac".into()),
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
            stream("a", 0, 0., false, true),
            stream("v", 1080, 30., true, false),
            stream("c", 720, 60., true, true),
            stream("fast", 1080, 60., true, false),
        ],
    };
    assert_eq!(videos(&item), [3, 1, 2]);
    let split = columns(audio(&item), best(&item).unwrap());
    assert_eq!(split, ["1080p", "60 fps", "MKV", "H.264", "2.0 KiB"]);
    let combined = columns(audio(&item), &item.formats[2]);
    assert_eq!(combined[2], "MP4");
    assert_eq!(combined[4], "1.0 KiB");
    item.formats[0].filesize_bytes = None;
    assert_eq!(columns(audio(&item), &item.formats[1])[4], "—");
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
    fn selector_navigation() {
        // GTK may already be initialized on the thread running the queue test.
        if std::env::var_os("SIPHON_SELECTOR_CHILD").is_none() {
            assert!(
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--ignored",
                        "--exact",
                        "formats::integration::selector_navigation",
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
        let lang = Language::new(Translator::new(Locale::En));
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
                    vcodec: Some("avc1".into()),
                    acodec: Some("aac".into()),
                    filesize_bytes: Some(1048576),
                    note: None,
                })
                .collect(),
        };
        let start = Instant::now();
        selector.update(Some(item));
        eprintln!("update {:?}", start.elapsed());
        settle(300);
        let pop = selector.menu.popover().unwrap();
        for _ in 0..4 {
            paint(&pop, || selector.menu.popup());
            let stack = crate::smoke::find::<gtk::Stack>(pop.upcast_ref(), &|s| {
                s.child_by_name("video").is_some()
            })
            .unwrap();
            assert_eq!(stack.visible_child_name().as_deref(), Some("root"));
            let video = stack
                .child_by_name("root")
                .unwrap()
                .first_child()
                .unwrap()
                .downcast::<gtk::Button>()
                .unwrap();
            paint(&pop, || video.emit_clicked());
            assert_eq!(selector.selected.get(), Selection::Auto);
            selector.menu.popdown();
            settle(250);
        }
        selector.menu.popup();
        let list = crate::smoke::find::<gtk::ListView>(pop.upcast_ref(), &|_| true).unwrap();
        list.emit_by_name::<()>("activate", &[&3u32]);
        assert_eq!(selector.request().0.as_deref(), Some("496"));
        assert!(selector.summary.text().contains("856p"));
        selector.menu.popup();
        crate::smoke::click_label(
            &crate::smoke::find::<gtk::Stack>(pop.upcast_ref(), &|s| {
                s.child_by_name("root").is_some()
            })
            .unwrap()
            .visible_child()
            .unwrap(),
            "Video",
        );
        settle(200);
        let marked = crate::smoke::find::<gtk::Image>(list.upcast_ref(), &|image| {
            image.icon_name().as_deref() == Some("object-select-symbolic") && image.opacity() > 0.
        });
        assert!(marked.is_some());
        selector.update(None);
        assert_eq!(selector.request(), (None, None));
        assert_eq!(selector.selected.get(), Selection::Auto);
        assert_eq!(selector.qualities.n_items(), 0);
        selector.menu.popup();
        crate::smoke::click_label(pop.upcast_ref(), "Audio");
        assert_eq!(selector.selected.get(), Selection::Auto);
        crate::smoke::click_label(pop.upcast_ref(), "FLAC");
        assert_eq!(selector.selected.get(), Selection::Audio(AudioFormat::Flac));
        assert_eq!(selector.summary.text(), "FLAC");
        window.close();
    }
}
