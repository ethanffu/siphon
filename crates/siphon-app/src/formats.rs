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
fn transfer(item: &MediaItem, f: &FormatOption) -> Option<u64> {
    if f.is_video_only() {
        f.filesize_bytes?.checked_add(audio(item)?.filesize_bytes?)
    } else {
        f.filesize_bytes
    }
}
fn columns(item: &MediaItem, f: &FormatOption) -> [String; 5] {
    let ext = f.ext.to_uppercase();
    [
        f.resolution.clone().unwrap_or_else(|| "—".into()),
        f.fps.map_or_else(
            || "— fps".into(),
            |v| format!("{} fps", (v * 100.).round() / 100.),
        ),
        if f.is_video_only() {
            format!("{ext} → MKV")
        } else {
            ext
        },
        codec(f).into(),
        size(transfer(item, f), true),
    ]
}

pub struct Selector {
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
            menu,
            row,
            summary: gtk::Label::builder()
                .xalign(0.)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .css_classes(["caption"])
                .build(),
            tr: Cell::new(lang.current()),
            item: Default::default(),
            selected: Cell::new(selected),
        });
        let weak = Rc::downgrade(&this);
        lang.bind(&this.row, move |_, tr| {
            if let Some(s) = weak.upgrade() {
                s.tr.set(tr);
                s.render()
            }
        });
        let weak = Rc::downgrade(&this);
        pop.connect_show(move |pop| {
            if let Some(s) = weak.upgrade() {
                s.populate(pop)
            }
        });
        this
    }
    pub fn update(&self, item: Option<MediaItem>) {
        self.menu.popdown();
        if matches!(self.selected.get(), Selection::Video(_)) {
            self.selected.set(Selection::Auto)
        }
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
        self.menu
            .set_tooltip_text(Some(&format!("{} · {name}", tr.get(K::Mode))));
        let Some(m) = item.as_ref() else { return };
        let details = match selection {
            Selection::Audio(f) => {
                let source = audio(m).or_else(|| {
                    m.formats
                        .iter()
                        .rev()
                        .find(|v| v.has_video() && v.has_audio())
                });
                format!(
                    "{} · {}  →  {} · {}  ·  {} {}",
                    tr.get(K::Source),
                    source.map_or("—", |s| s.ext.as_str()).to_uppercase(),
                    tr.get(K::Output),
                    f.label(),
                    tr.get(K::Transfer),
                    size(source.and_then(|s| s.filesize_bytes), true)
                )
            }
            _ => {
                let format = if let Selection::Video(i) = selection {
                    Some(&m.formats[i])
                } else {
                    best(m)
                };
                format.map_or_else(
                    || format!("{name} · —"),
                    |f| {
                        columns(m, f)
                            .map(|part| part.replace(' ', "\u{a0}"))
                            .join(" · ")
                    },
                )
            }
        };
        self.summary.set_text(&details)
    }
    fn populate(self: &Rc<Self>, pop: &gtk::Popover) {
        let tr = self.tr.get();
        let (width, height) = self
            .row
            .root()
            .and_downcast::<gtk::Window>()
            .map_or((360, 480), |w| (w.width(), w.height()));
        let narrow = width < 640;
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let heading = |k| {
            list.append(
                &gtk::Label::builder()
                    .label(tr.get(k))
                    .xalign(0.)
                    .margin_start(10)
                    .margin_top(6)
                    .margin_bottom(4)
                    .css_classes(["caption-heading", "dim-label"])
                    .build(),
            )
        };
        let groups: [gtk::SizeGroup; 5] =
            std::array::from_fn(|_| gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal));
        let add = |choice: Selection, values: &[String], tip: Option<String>| {
            let button = gtk::Button::builder().css_classes(["flat"]).build();
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let check = gtk::Image::from_icon_name("object-select-symbolic");
            check.set_opacity(if self.selected.get() == choice {
                1.
            } else {
                0.
            });
            line.append(&check);
            let grid = gtk::Grid::builder()
                .column_spacing(10)
                .row_spacing(3)
                .hexpand(true)
                .build();
            for (i, v) in values.iter().enumerate() {
                let label = gtk::Label::builder()
                    .label(v)
                    .xalign(if i == 4 { 1. } else { 0. })
                    .hexpand(!narrow || i == 0)
                    .build();
                if values.len() > 1 {
                    if narrow {
                        label.add_css_class("caption")
                    }
                    groups[i].add_widget(&label);
                }
                let (x, y) = if narrow && i >= 2 { (i - 2, 1) } else { (i, 0) };
                grid.attach(&label, x as i32, y, 1, 1)
            }
            line.append(&grid);
            button.set_child(Some(&line));
            button.set_tooltip_text(tip.as_deref());
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(s) = weak.upgrade() {
                    s.selected.set(choice);
                    s.render();
                    s.menu.popdown();
                }
            });
            list.append(&button);
        };
        let item = self.item.borrow();
        if item.is_some() {
            heading(K::Video);
        }
        add(
            Selection::Auto,
            &[tr.get(if item.is_some() { K::Best } else { K::Video })
                .into()],
            None,
        );
        if let Some(m) = item.as_ref() {
            for i in videos(m) {
                let f = &m.formats[i];
                add(
                    Selection::Video(i),
                    &columns(m, f),
                    Some(format!(
                        "{} · #{} · {}",
                        f.vcodec.as_deref().unwrap_or("—"),
                        f.format_id,
                        f.note.as_deref().unwrap_or("")
                    )),
                );
            }
        }
        heading(K::AudioOnly);
        for f in AUDIO {
            add(Selection::Audio(f), &[f.label().into()], None)
        }
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .width_request((width - 64).clamp(260, 560))
            .max_content_height((height - 212).clamp(190, 385))
            .propagate_natural_height(true)
            .child(&list)
            .build();
        pop.set_child(Some(&scroll));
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
    let split = columns(&item, best(&item).unwrap());
    assert_eq!(split, ["1080p", "60 fps", "MP4 → MKV", "H.264", "≈2.0 KiB"]);
    let combined = columns(&item, &item.formats[2]);
    assert_eq!(combined[2], "MP4");
    assert_eq!(combined[4], "≈1.0 KiB");
    item.formats[0].filesize_bytes = None;
    assert_eq!(columns(&item, &item.formats[1])[4], "—");
}
