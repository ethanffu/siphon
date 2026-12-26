//! One active operation per tab. Only plain data crosses the GTK thread boundary.
use gtk4::{self as gtk, gio, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{
    TextKey as K,
    engine::{Cancellation, LocalOperation, ProgressCallback},
    *,
};
use std::{cell::RefCell, path::PathBuf, rc::Rc};
use tokio::sync::mpsc;

const AUDIO: [AudioFormat; 4] = [
    AudioFormat::Mp3,
    AudioFormat::Flac,
    AudioFormat::M4a,
    AudioFormat::Opus,
];
const BROWSERS: [&str; 5] = ["firefox", "chromium", "chrome", "brave", "edge"];

enum Job {
    Probe(String, AppConfig),
    Download(DownloadRequest),
    Local {
        input: PathBuf,
        audio: Option<PathBuf>,
        folder: PathBuf,
        format: AudioFormat,
    },
}
enum Outcome {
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
            Self::Download(r) => remote()?.download(&r, progress).await.map(Outcome::Saved),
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

fn entry(group: &adw::PreferencesGroup, tr: Translator, key: K) -> adw::EntryRow {
    let row = adw::EntryRow::builder().title(tr.get(key)).build();
    group.add(&row);
    if matches!(key, K::Destination | K::Cookies | K::Input | K::AudioInput) {
        let button = gtk::Button::builder()
            .icon_name("folder-open-symbolic")
            .tooltip_text(tr.get(K::Browse))
            .valign(gtk::Align::Center)
            .build();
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
fn choice(group: &adw::PreferencesGroup, title: &str, options: &[&str]) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(options))
        .build();
    group.add(&row);
    row
}
#[derive(Clone)]
struct Quality {
    row: adw::ComboRow,
    ids: Rc<RefCell<Vec<String>>>,
}
impl Quality {
    fn update(&self, tr: Translator, item: Option<MediaItem>) {
        let options = gtk::StringList::new(&[tr.get(K::Best)]);
        let mut ids = self.ids.borrow_mut();
        ids.clear();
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

#[derive(Clone)]
struct Feedback {
    tr: Translator,
    app: glib::WeakRef<adw::Application>,
    group: glib::WeakRef<adw::PreferencesGroup>,
    cancel: gtk::Button,
    token: Rc<RefCell<Cancellation>>,
    bar: gtk::ProgressBar,
    label: gtk::Label,
    quality: Quality,
}
impl Feedback {
    fn start(&self, job: Job) {
        let (Some(group), Some(app)) = (self.group.upgrade(), self.app.upgrade()) else {
            return;
        };
        group.set_sensitive(false);
        self.cancel.set_sensitive(true);
        self.label.set_text(self.tr.get(K::Working));
        self.bar.set_fraction(0.);
        let token = Cancellation::default();
        self.token.replace(token.clone());
        let (tx, mut rx) = mpsc::channel(8);
        let (done, result) = tokio::sync::oneshot::channel();
        let hold = app.hold();
        std::thread::spawn(move || {
            let progress = Box::new(move |p| {
                let _ = tx.try_send(p);
            });
            let output = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(SiphonError::from)
                .and_then(|rt| rt.block_on(job.execute(token, progress)));
            let _ = done.send(output);
        });
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let _hold = hold;
            while let Some(p) = rx.recv().await {
                ui.label
                    .set_text(ui.tr.get(if p.status == TaskStatus::Downloading {
                        K::Saving
                    } else {
                        K::Processing
                    }));
                if let Some(f) = p.normalized_fraction() {
                    ui.bar.set_fraction(f);
                } else {
                    ui.bar.pulse();
                }
            }
            let tr = ui.tr;
            let message = match result.await {
                Ok(Ok(Outcome::Analyzed(item))) => {
                    let title = item.title.clone();
                    ui.quality.update(tr, Some(item));
                    title
                }
                Ok(Ok(Outcome::Saved(path))) => {
                    ui.bar.set_fraction(1.);
                    format!("{} · {}", tr.get(K::Saved), path.display())
                }
                Ok(Err(SiphonError::Cancelled)) => tr.get(K::Stopped).into(),
                Ok(Err(SiphonError::AlreadyExists)) => tr.get(K::Collision).into(),
                Ok(Err(SiphonError::InvalidUrl)) => tr.get(K::BadUrl).into(),
                Ok(Err(SiphonError::InvalidInput(key))) => tr.get(key).into(),
                Ok(Err(
                    SiphonError::ProcessFailed { tool, hint, .. }
                    | SiphonError::ParseError {
                        tool,
                        details: hint,
                    },
                )) => format!("{tool} · {}", tr.get(hint)),
                Ok(Err(SiphonError::MissingDependency { tool })) => {
                    format!("{tool} · {}", tr.get(K::DependencyMissing))
                }
                Ok(Err(SiphonError::Io { source, .. })) => {
                    format!("{} · {source}", tr.get(K::CheckFiles))
                }
                Err(_) => tr.get(K::Failed).into(),
            };
            ui.label.set_text(&message);
            ui.cancel.set_sensitive(false);
            group.set_sensitive(true);
        });
    }
}

pub fn page(tr: Translator, app: &adw::Application, local: bool) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::builder()
        .title(tr.get(if local { K::Local } else { K::DownloadTitle }))
        .build();
    if !local {
        group.set_description(Some(tr.get(K::DownloadDescription)));
    }
    page.add(&group);
    let input = entry(&group, tr, if local { K::Input } else { K::UrlEntryTitle });
    let mut modes = AUDIO.map(|f| f.label()).to_vec();
    modes.insert(0, tr.get(if local { K::Mux } else { K::Video }));
    let mode = choice(&group, tr.get(K::Mode), &modes);
    let quality = Quality {
        row: choice(&group, tr.get(K::Quality), &[tr.get(K::Best)]),
        ids: Default::default(),
    };
    let audio = entry(&group, tr, K::AudioInput);
    audio.set_visible(false);
    quality.row.set_visible(!local);
    if local {
        mode.set_selected(1);
    }
    let dependent = if local {
        audio.clone().upcast::<gtk::Widget>()
    } else {
        quality.row.clone().upcast()
    };
    mode.connect_selected_notify(move |row| dependent.set_visible(row.selected() == 0));
    let folder = entry(&group, tr, K::Destination);
    folder.set_text(&AppConfig::default().output_dir.to_string_lossy());

    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let start = gtk::Button::with_label(tr.get(if local {
        K::Start
    } else {
        K::DownloadActionLabel
    }));
    start.add_css_class("suggested-action");
    start.set_hexpand(true);
    group.add(&actions);
    let feedback = adw::PreferencesGroup::new();
    page.add(&feedback);
    let cancel = gtk::Button::with_label(tr.get(K::Cancel));
    cancel.set_sensitive(false);
    let token = Rc::new(RefCell::new(Cancellation::default()));
    let current = token.clone();
    cancel.connect_clicked(move |_| current.borrow().cancel());
    let current = token.clone();
    page.connect_unrealize(move |_| current.borrow().cancel());
    let label = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .build();
    let bar = gtk::ProgressBar::new();
    feedback.add(&label);
    feedback.add(&bar);
    feedback.add(&cancel);
    let ui = Feedback {
        tr,
        app: app.downgrade(),
        group: group.downgrade(),
        cancel,
        token,
        bar,
        label,
        quality: quality.clone(),
    };
    if local {
        start.connect_clicked(move |_| {
            let index = mode.selected() as usize;
            ui.start(Job::Local {
                input: input.text().as_str().into(),
                audio: (index == 0).then(|| audio.text().as_str().into()),
                folder: folder.text().as_str().into(),
                format: AUDIO[index.saturating_sub(1)],
            });
        });
    } else {
        let mut browsers = vec![tr.get(K::Off)];
        browsers.extend(BROWSERS);
        let browser = choice(&group, tr.get(K::Browser), &browsers);
        let cookies = entry(&group, tr, K::Cookies);
        let proxy = adw::PasswordEntryRow::builder()
            .title(tr.get(K::Proxy))
            .build();
        group.add(&proxy);
        let config = move || AppConfig {
            output_dir: folder.text().as_str().into(),
            cookies_from_browser: browser
                .selected()
                .checked_sub(1)
                .map(|i| BROWSERS[i as usize].into()),
            cookies_file: (!cookies.text().is_empty()).then(|| cookies.text().as_str().into()),
            proxy_url: (!proxy.text().is_empty()).then(|| proxy.text().to_string()),
            ..Default::default()
        };
        let reset = quality.clone();
        input.connect_changed(move |_| reset.update(tr, None));
        let probe = gtk::Button::with_label(tr.get(K::Probe));
        actions.append(&probe);
        let analyze = ui.clone();
        let url = input.clone();
        let settings = config.clone();
        probe.connect_clicked(move |_| {
            analyze.start(Job::Probe(url.text().trim().into(), settings()))
        });
        start.connect_clicked(move |_| {
            let c = config();
            let index = mode.selected() as usize;
            ui.start(Job::Download(DownloadRequest {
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
            }));
        });
    }
    actions.append(&start);
    page
}
