//! Media forms and independent analysis. Only plain data crosses the GTK thread boundary.
use crate::language::{Feedback, Language, Message};
use gtk4::{self as gtk, gio, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{
    TextKey as K,
    engine::{Cancellation, LocalOperation, ProgressCallback},
    *,
};
use std::{cell::RefCell, path::PathBuf, rc::Rc};
use tokio::sync::mpsc;

pub const AUDIO: [AudioFormat; 4] = [
    AudioFormat::Mp3,
    AudioFormat::Flac,
    AudioFormat::M4a,
    AudioFormat::Opus,
];
const BROWSERS: [&str; 5] = ["firefox", "chromium", "chrome", "brave", "edge"];

#[derive(Clone)]
pub enum Job {
    Probe(String, AppConfig),
    Download(DownloadRequest, Option<String>),
    Local {
        input: PathBuf,
        audio: Option<PathBuf>,
        folder: PathBuf,
        format: AudioFormat,
    },
}
pub enum Outcome {
    Analyzed(MediaItem),
    Saved(PathBuf),
}

impl Job {
    async fn execute(self, cancel: Cancellation, progress: ProgressCallback) -> Result<Outcome> {
        let tools = deps::locate_all();
        let ffmpeg = tools.ffmpeg.map(|t| t.path);
        let remote = || {
            Ok::<_, SiphonError>(
                YtDlpEngine::new(
                    tools
                        .yt_dlp
                        .ok_or(SiphonError::MissingDependency { tool: "yt-dlp" })?
                        .path,
                    ffmpeg.clone(),
                )
                .with_cancellation(cancel.clone()),
            )
        };
        match self {
            Self::Probe(url, c) => remote()?.probe(&url, &c).await.map(Outcome::Analyzed),
            Self::Download(r, _) => remote()?.download(&r, progress).await.map(Outcome::Saved),
            Self::Local {
                input,
                audio,
                folder,
                format,
            } => {
                if folder.as_os_str().is_empty() {
                    return Err(SiphonError::InvalidInput(K::FolderRequired));
                }
                let stem = input
                    .file_stem()
                    .ok_or(SiphonError::InvalidInput(TextKey::ChooseMedia))?;
                let mut name = stem.to_os_string();
                if audio.is_some() {
                    name.push("-mux.mkv");
                } else {
                    name.push(".");
                    name.push(format.extension());
                }
                let processor = FfmpegProcessor::new(
                    ffmpeg.ok_or(SiphonError::MissingDependency { tool: "ffmpeg" })?,
                    tools.ffprobe.map(|t| t.path),
                )
                .with_cancellation(cancel);
                processor
                    .process(
                        &input,
                        audio
                            .as_deref()
                            .map_or(LocalOperation::Extract(format), LocalOperation::Mux),
                        &folder.join(name),
                        progress,
                    )
                    .await
                    .map(Outcome::Saved)
            }
        }
    }
}

pub fn entry(group: &adw::PreferencesGroup, lang: &Language, key: K) -> adw::EntryRow {
    let row = adw::EntryRow::new();
    lang.text(&row, "title", key);
    group.add(&row);
    if matches!(key, K::Destination | K::Cookies | K::Input | K::AudioInput) {
        let button = gtk::Button::builder()
            .icon_name("folder-open-symbolic")
            .valign(gtk::Align::Center)
            .build();
        lang.text(&button, "tooltip-text", K::Browse);
        row.add_suffix(&button);
        let weak = row.downgrade();
        button.connect_clicked(move |button| {
            let parent = button.root().and_downcast::<gtk::Window>();
            let weak = weak.clone();
            let picked = move |r: std::result::Result<gio::File, glib::Error>| {
                if let (Some(row), Some(path)) = (weak.upgrade(), r.ok().and_then(|f| f.path())) {
                    row.set_text(&path.to_string_lossy());
                }
            };
            let dialog = gtk::FileDialog::new();
            if key == K::Destination {
                dialog.select_folder(parent.as_ref(), gio::Cancellable::NONE, picked);
            } else {
                dialog.open(parent.as_ref(), gio::Cancellable::NONE, picked);
            }
        });
    }
    row
}
pub fn choice(
    group: &adw::PreferencesGroup,
    lang: &Language,
    key: K,
    options: &[&str],
    translated: &'static [K],
) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .use_subtitle(key != K::Quality)
        .use_markup(false)
        .model(&gtk::StringList::new(options))
        .build();
    lang.bind(&row, move |row, tr| {
        if key == K::Quality {
            row.upcast_ref::<gtk::Widget>()
                .update_property(&[gtk::accessible::Property::Label(tr.get(key))]);
        } else {
            row.set_title(tr.get(key));
        }
        let model = row.model().and_downcast::<gtk::StringList>().unwrap();
        let _freeze = row.freeze_notify();
        let selected = row.selected();
        for (i, k) in translated.iter().enumerate() {
            if model.string(i as u32).as_deref() != Some(tr.get(*k)) {
                model.splice(i as u32, 1, &[tr.get(*k)]);
            }
        }
        row.set_selected(selected);
    });
    group.add(&row);
    row
}
#[derive(Clone)]
struct Quality {
    row: adw::ComboRow,
    ids: Rc<RefCell<Vec<String>>>,
    title: Rc<RefCell<Option<String>>>,
}
impl Quality {
    fn update(&self, tr: Translator, item: Option<MediaItem>) {
        let options = gtk::StringList::new(&[tr.get(K::Best)]);
        let mut ids = self.ids.borrow_mut();
        ids.clear();
        self.title.replace(item.as_ref().map(|m| m.title.clone()));
        if let Some(item) = item {
            for f in item.formats.into_iter().rev().filter(|f| f.has_video()) {
                options.append(&format!(
                    "{} · {} · {} · {} · #{}",
                    f.resolution.unwrap_or_default(),
                    f.ext,
                    f.vcodec.unwrap_or_default(),
                    f.note.unwrap_or_default(),
                    f.format_id
                ));
                ids.push(f.format_id);
            }
        }
        self.row.set_model(Some(&options));
        self.row.set_selected(0);
    }
    fn selected(&self) -> Option<String> {
        self.ids
            .borrow()
            .get(self.row.selected().checked_sub(1)? as usize)
            .cloned()
    }
}

pub async fn run(
    job: Job,
    token: Cancellation,
    mut report: impl FnMut(DownloadProgress),
) -> Result<Outcome> {
    let (tx, mut rx) = mpsc::channel(8);
    let (done, result) = tokio::sync::oneshot::channel();
    std::thread::Builder::new().spawn(move || {
        let progress = Box::new(move |p| {
            let _ = tx.try_send(p);
        });
        let output = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(SiphonError::from)
            .and_then(|rt| rt.block_on(job.execute(token, progress)));
        let _ = done.send(output);
    })?;
    while let Some(p) = rx.recv().await {
        report(p)
    }
    result
        .await
        .unwrap_or(Err(SiphonError::InvalidInput(K::Failed)))
}
pub fn error(tr: Translator, e: &SiphonError) -> String {
    match e {
        SiphonError::Cancelled => tr.get(K::Stopped).into(),
        SiphonError::AlreadyExists => tr.get(K::Collision).into(),
        SiphonError::InvalidUrl => tr.get(K::BadUrl).into(),
        SiphonError::InvalidInput(key) => tr.get(*key).into(),
        SiphonError::ProcessFailed { tool, hint, .. }
        | SiphonError::ParseError {
            tool,
            details: hint,
        } => format!("{tool} · {}", tr.get(*hint)),
        SiphonError::MissingDependency { tool } => {
            format!("{tool} · {}", tr.get(K::DependencyMissing))
        }
        SiphonError::Io { .. } => tr.get(K::CheckFiles).into(),
    }
}
pub fn populate(
    page: &adw::PreferencesPage,
    session: Rc<crate::session::Session>,
    defaults: &AppConfig,
    local: bool,
) {
    let manager = session.clone();
    let lang = &manager.lang;
    let tr = lang.current();
    let group = adw::PreferencesGroup::new();
    if local {
        lang.text(&group, "title", K::Local);
    }
    page.add(&group);
    let input = entry(
        &group,
        lang,
        if local { K::Input } else { K::UrlEntryTitle },
    );
    let mut modes = AUDIO.map(|f| f.label()).to_vec();
    modes.insert(0, tr.get(if local { K::Mux } else { K::Video }));
    let mode = choice(
        &group,
        lang,
        K::Mode,
        &modes,
        if local { &[K::Mux] } else { &[K::Video] },
    );
    let quality = Quality {
        row: choice(&group, lang, K::Quality, &[tr.get(K::Best)], &[K::Best]),
        ids: Default::default(),
        title: Default::default(),
    };
    let audio = entry(&group, lang, K::AudioInput);
    audio.set_visible(false);
    quality.row.set_visible(!local);

    let dependent = if local {
        audio.clone().upcast::<gtk::Widget>()
    } else {
        quality.row.clone().upcast()
    };
    mode.connect_selected_notify(move |row| dependent.set_visible(row.selected() == 0));
    if local || defaults.default_mode == DownloadMode::AudioExtract {
        mode.set_selected(audio_index(defaults) + 1);
    }
    let folder = entry(&group, lang, K::Destination);
    folder.set_text(&defaults.output_dir.to_string_lossy());

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_margin_top(12);
    let start = gtk::Button::new();
    lang.text(&start, "label", K::Add);
    start.add_css_class("suggested-action");
    start.set_hexpand(true);

    if local {
        start.connect_clicked(move |_| {
            let index = mode.selected() as usize;
            session.submit(Job::Local {
                input: input.text().as_str().into(),
                audio: (index == 0).then(|| audio.text().as_str().into()),
                folder: folder.text().as_str().into(),
                format: AUDIO[index.saturating_sub(1)],
            });
        });
    } else {
        let mut browsers = vec![tr.get(K::Off)];
        browsers.extend(BROWSERS);
        let browser = choice(&group, lang, K::Browser, &browsers, &[K::Off]);
        session.browser.set(Some(&browser));
        session.sync_browser();
        let source = session.clone();
        let config = move || AppConfig {
            output_dir: folder.text().as_str().into(),
            cookies_from_browser: browser
                .selected()
                .checked_sub(1)
                .map(|i| BROWSERS[i as usize].into()),
            ..source.settings.borrow().clone()
        };
        let reset = quality.clone();
        let source = session.clone();
        input.connect_changed(move |_| reset.update(source.lang.current(), None));
        let probe = gtk::Button::new();
        lang.text(&probe, "label", K::Probe);
        actions.append(&probe);
        let feedback = adw::PreferencesGroup::new();
        page.add(&feedback);
        let label = gtk::Label::builder()
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .selectable(true)
            .build();
        feedback.add(&label);
        let label = Feedback::new(lang, label, Message::Literal(String::new()));
        let result_label = label.clone();
        input.connect_changed(move |_| result_label.set(tr, Message::Literal(String::new())));
        let cancel = gtk::Button::new();
        lang.text(&cancel, "label", K::Cancel);
        cancel.set_visible(false);
        feedback.add(&cancel);
        let manager = session.clone();
        cancel.connect_clicked(move |_| manager.cancel_probe());
        let manager = session.clone();
        let url = input.clone();
        let settings = config.clone();
        let formats = quality.clone();
        let weak = group.downgrade();
        probe.connect_clicked(move |_| {
            let Some(group) = weak.upgrade() else { return };
            let token = manager.begin_probe();
            group.set_sensitive(false);
            label.set(manager.lang.current(), Message::Key(K::Working));
            cancel.set_visible(true);
            let job = Job::Probe(url.text().trim().into(), settings());
            let (manager, formats, label, cancel) = (
                manager.clone(),
                formats.clone(),
                label.clone(),
                cancel.clone(),
            );
            glib::spawn_future_local(async move {
                let result = run(job, token, |_| {}).await;
                let tr = manager.lang.current();
                match result {
                    Ok(Outcome::Analyzed(item)) => {
                        label.set(tr, Message::Literal(item.title.clone()));
                        formats.update(tr, Some(item));
                    }
                    Err(e) => label.set(tr, Message::Error(e)),
                    _ => unreachable!(),
                }
                group.set_sensitive(true);
                cancel.set_visible(false);
                manager.end_probe();
            });
        });
        start.connect_clicked(move |_| {
            let c = config();
            let index = mode.selected() as usize;
            session.submit(Job::Download(
                DownloadRequest {
                    url: input.text().trim().into(),
                    mode: if index == 0 {
                        DownloadMode::Video
                    } else {
                        DownloadMode::AudioExtract
                    },
                    audio_format: AUDIO[index.saturating_sub(1)],
                    format_selector: quality.selected(),
                    output_dir: c.output_dir,
                    cookies_file: c.cookies_file,
                    cookies_from_browser: c.cookies_from_browser,
                    proxy_url: c.proxy_url,
                },
                quality.title.borrow().clone(),
            ));
        });
    }
    actions.append(&start);
    group.add(&actions);
}
pub fn audio_index(c: &AppConfig) -> u32 {
    AUDIO
        .iter()
        .position(|f| *f == c.default_audio_format)
        .unwrap() as u32
}
