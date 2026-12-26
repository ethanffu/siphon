//! Media forms and independent analysis. Only plain data crosses the GTK thread boundary.
use crate::formats::{Selection, Selector};
use crate::language::{Feedback, Language, Message};
use gtk4::{self as gtk, gio, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{
    TextKey as K,
    engine::{Cancellation, LocalOperation, ProgressCallback},
    *,
};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};
use tokio::sync::mpsc;

pub const AUDIO: [AudioFormat; 4] = [
    AudioFormat::Mp3,
    AudioFormat::M4a,
    AudioFormat::Flac,
    AudioFormat::Opus,
];
const BROWSERS: [&str; 5] = ["firefox", "chromium", "chrome", "brave", "edge"];

#[derive(Clone)]
pub enum Job {
    Probe(String, AppConfig),
    Download(DownloadRequest, Option<String>, String),
    Inspect(PathBuf, Option<PathBuf>),
    Local {
        input: PathBuf,
        audio: Option<PathBuf>,
        output: PathBuf,
        track: usize,
        format: AudioFormat,
    },
}
pub enum Outcome {
    Analyzed(MediaItem),
    Saved(PathBuf),
    Inspected(engine::MediaInfo, Option<engine::MediaInfo>),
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
        let local = || {
            Ok::<_, SiphonError>(
                FfmpegProcessor::new(
                    ffmpeg
                        .clone()
                        .ok_or(SiphonError::MissingDependency { tool: "ffmpeg" })?,
                    tools.ffprobe.map(|t| t.path),
                )
                .with_cancellation(cancel.clone()),
            )
        };
        match self {
            Self::Probe(url, c) => remote()?.probe(&url, &c).await.map(Outcome::Analyzed),
            Self::Download(r, _, _) => remote()?.download(&r, progress).await.map(Outcome::Saved),
            Self::Inspect(input, audio) => {
                let processor = local()?;
                let input = engine::readable(
                    &input,
                    if audio.is_some() {
                        K::NeedVideo
                    } else {
                        K::ChooseMedia
                    },
                )?;
                let media = processor.inspect(&input).await?;
                let audio = if let Some(audio) = audio {
                    let audio = engine::readable(&audio, K::NeedAudio)?;
                    engine::distinct(&input, &audio)?;
                    let second = processor.inspect(&audio).await?;
                    media.check_merge(&second, false)?;
                    Some(second)
                } else {
                    if media.audio.is_empty() {
                        return Err(SiphonError::InvalidInput(K::NoAudio));
                    }
                    None
                };
                Ok(Outcome::Inspected(media, audio))
            }
            Self::Local {
                input,
                audio,
                output,
                format,
                track,
            } => {
                let processor = local()?;
                processor
                    .process(
                        &input,
                        audio.as_deref().map_or(
                            LocalOperation::ExtractTrack(format, track),
                            LocalOperation::Mux,
                        ),
                        &output,
                        progress,
                    )
                    .await
                    .map(Outcome::Saved)
            }
        }
    }
}

fn abbreviated(path: &Path, home: &Path) -> PathBuf {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => Path::new("~").join(rest),
        Err(_) => path.into(),
    }
}

fn expanded(path: &Path, home: &Path) -> PathBuf {
    match path.strip_prefix("~") {
        Ok(rest) if rest.as_os_str().is_empty() => home.into(),
        Ok(rest) => home.join(rest),
        Err(_) => path.into(),
    }
}

pub fn destination(group: &adw::PreferencesGroup, lang: &Language, path: &Path) -> adw::EntryRow {
    let row = entry(group, lang, K::Destination);
    row.connect_changed(|row| row.set_tooltip_text(Some(&output_dir(row).to_string_lossy())));
    row.set_text(&abbreviated(path, &glib::home_dir()).to_string_lossy());
    let focus = gtk::EventControllerFocus::new();
    let weak = row.downgrade();
    focus.connect_leave(move |_| {
        if let Some(row) = weak.upgrade() {
            let path = output_dir(&row);
            if path.is_absolute() {
                row.set_text(&abbreviated(&path, &glib::home_dir()).to_string_lossy());
            }
        }
    });
    row.add_controller(focus);
    row
}
pub fn output_dir(row: &adw::EntryRow) -> PathBuf {
    expanded(Path::new(row.text().as_str()), &glib::home_dir())
}

#[test]
fn home_round_trip() {
    let home = Path::new("/home/user");
    for (path, display) in [
        ("/home/user", "~"),
        ("/home/user/下载/A B", "~/下载/A B"),
        ("/home/user2/Downloads", "/home/user2/Downloads"),
        ("/tmp/home/user", "/tmp/home/user"),
        ("~other/a", "~other/a"),
        ("relative", "relative"),
    ] {
        assert_eq!(abbreviated(Path::new(path), home), Path::new(display));
        assert_eq!(expanded(Path::new(display), home), Path::new(path));
    }
    assert_eq!(
        expanded(Path::new("~//Downloads"), home),
        home.join("Downloads")
    );
}

pub fn entry(group: &adw::PreferencesGroup, lang: &Language, key: K) -> adw::EntryRow {
    let row = adw::EntryRow::new();
    lang.text(&row, "title", key);
    group.add(&row);
    if matches!(key, K::Destination | K::Cookies) {
        row.add_suffix(&browse(&row, lang, key));
    }
    row
}
pub fn browse(row: &adw::EntryRow, lang: &Language, key: K) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("folder-open-symbolic")
        .valign(gtk::Align::Center)
        .build();
    lang.text(&button, "tooltip-text", K::Browse);

    let weak = row.downgrade();
    button.connect_clicked(move |button| {
        let parent = button.root().and_downcast::<gtk::Window>();
        let weak = weak.clone();
        let dialog = gtk::FileDialog::new();
        if key == K::Destination
            && let Some(row) = weak.upgrade()
        {
            let path = output_dir(&row);
            if path.is_absolute() {
                dialog.set_initial_folder(Some(&gio::File::for_path(path)));
            }
        }
        let picked = move |r: std::result::Result<gio::File, glib::Error>| {
            if let (Some(row), Some(path)) = (weak.upgrade(), r.ok().and_then(|f| f.path())) {
                let path = if key == K::Destination {
                    abbreviated(&path, &glib::home_dir())
                } else {
                    path
                };
                row.set_text(&path.to_string_lossy());
            }
        };
        if key == K::Destination {
            dialog.select_folder(parent.as_ref(), gio::Cancellable::NONE, picked);
        } else {
            dialog.open(parent.as_ref(), gio::Cancellable::NONE, picked);
        }
    });
    button
}
pub fn choice(
    group: &adw::PreferencesGroup,
    lang: &Language,
    key: K,
    options: &[&str],
    translated: &'static [K],
) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .use_subtitle(true)
        .use_markup(false)
        .model(&gtk::StringList::new(options))
        .build();
    lang.bind(&row, move |row, tr| {
        row.set_title(tr.get(key));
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
            format!("{tool} · {}", tr.get(K::Install))
        }
        SiphonError::Io { source, .. } => tr
            .get(match source.kind() {
                std::io::ErrorKind::PermissionDenied => K::Denied,
                std::io::ErrorKind::StorageFull => K::Full,
                std::io::ErrorKind::NotFound => K::ChooseMedia,
                _ => K::WriteError,
            })
            .into(),
    }
}
pub fn populate(
    page: &adw::PreferencesPage,
    session: Rc<crate::session::Session>,
    defaults: &AppConfig,
) {
    let manager = session.clone();
    let lang = &manager.lang;
    let tr = lang.current();
    let group = adw::PreferencesGroup::new();
    page.add(&group);
    let input = entry(&group, lang, K::UrlEntryTitle);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_margin_top(12);
    let start = gtk::Button::new();
    lang.text(&start, "label", K::Add);
    start.add_css_class("suggested-action");
    start.set_hexpand(true);

    {
        let formats = Selector::new(&group, lang, defaults);
        let folder = destination(&group, lang, &defaults.output_dir);
        let mut browsers = vec![tr.get(K::Off)];
        browsers.extend(BROWSERS);
        let browser = choice(&group, lang, K::Browser, &browsers, &[K::Off]);
        session.browser.set(Some(&browser));
        session.sync_browser();
        let preview = crate::preview::Preview::new(&formats.summary);
        let feedback = adw::PreferencesGroup::new();
        page.add(&feedback);
        feedback.add(&preview.stack);
        let error = gtk::Label::builder()
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .selectable(true)
            .css_classes(["error"])
            .visible(false)
            .build();
        feedback.add(&error);
        let error = Feedback::new(lang, error, Message::Literal(String::new()));
        let probe = gtk::Button::new();
        // AdwSpinner is available since 1.6. Keep the 1.5 runtime baseline.
        let spinner = glib::Type::from_name("AdwSpinner")
            .map(|ty| {
                glib::Object::with_type(ty)
                    .downcast::<gtk::Widget>()
                    .unwrap()
            })
            .unwrap_or_else(|| gtk::Spinner::new().upcast());
        spinner.set_size_request(20, 20);
        spinner.set_valign(gtk::Align::Center);
        spinner.set_visible(false);
        actions.append(&spinner);
        let caption = Feedback::new(lang, gtk::Label::new(None), Message::Key(K::Probe));
        probe.set_child(Some(&caption.label));
        actions.append(&probe);
        let cancel = gtk::Button::builder()
            .icon_name("process-stop-symbolic")
            .visible(false)
            .build();
        lang.text(&cancel, "tooltip-text", K::Cancel);
        actions.append(&cancel);
        let owner = session.clone();
        cancel.connect_clicked(move |_| owner.cancel_probe());
        let state = Rc::new(Analysis {
            generation: Cell::new(0),
            formats: formats.clone(),
            preview,
            error,
            spinner,
            cancel,
            caption,
            add: start.downgrade(),
        });
        let reset = {
            let owner = Rc::downgrade(&session);
            let weak = Rc::downgrade(&state);
            move || {
                if let (Some(s), Some(state)) = (owner.upgrade(), weak.upgrade()) {
                    state.invalidate(&s)
                }
            }
        };
        let changed = reset.clone();
        input.connect_changed(move |_| changed());
        let changed = reset.clone();
        browser.connect_selected_notify(move |_| changed());
        session.invalidate.replace(Some(Box::new(reset)));
        let source = session.clone();
        let config = move || AppConfig {
            output_dir: output_dir(&folder),
            cookies_from_browser: browser
                .selected()
                .checked_sub(1)
                .map(|i| BROWSERS[i as usize].into()),
            ..source.settings.borrow().clone()
        };
        let manager = session.clone();
        let url = input.clone();
        let settings = config.clone();
        probe.connect_clicked(move |button| {
            if button.is_sensitive() {
                state.analyze(
                    button,
                    manager.clone(),
                    url.text().trim().into(),
                    settings(),
                );
            }
        });
        start.connect_clicked(move |_| {
            let c = config();
            let (format_selector, title) = formats.request();
            let (mode, audio_format) = match formats.selected.get() {
                Selection::Audio(f) => (DownloadMode::AudioExtract, f),
                _ => (DownloadMode::Video, c.default_audio_format),
            };
            session.submit(Job::Download(
                DownloadRequest {
                    url: input.text().trim().into(),
                    mode,
                    audio_format,
                    format_selector,
                    output_dir: c.output_dir,
                    cookies_file: c.cookies_file,
                    cookies_from_browser: c.cookies_from_browser,
                    proxy_url: c.proxy_url,
                },
                title,
                formats.summary.text().to_string(),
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

struct Analysis {
    generation: Cell<u64>,
    formats: Rc<Selector>,
    preview: crate::preview::Preview,
    error: Feedback,
    spinner: gtk::Widget,
    cancel: gtk::Button,
    caption: Feedback,
    add: glib::WeakRef<gtk::Button>,
}
impl Analysis {
    fn invalidate(&self, session: &crate::session::Session) {
        self.generation.set(self.generation.get() + 1);
        session.cancel_probe();
        self.formats.update(None);
        self.preview.stack.set_visible(false);
        self.error.label.set_visible(false);
        if !self.cancel.is_visible() {
            self.caption
                .set(session.lang.current(), Message::Key(K::Probe));
        }
    }
    fn busy(&self, button: &gtk::Button, tr: Translator, active: bool) {
        button.set_sensitive(!active);
        if let Some(add) = self.add.upgrade() {
            add.set_sensitive(!active)
        }
        self.cancel.set_visible(active);
        let animate = active && button.settings().is_gtk_enable_animations();
        self.spinner.set_visible(animate);
        if let Some(spinner) = self.spinner.downcast_ref::<gtk::Spinner>() {
            spinner.set_spinning(animate)
        }
        self.caption.set(
            tr,
            Message::Key(if active { K::Analyzing } else { K::Probe }),
        );
    }
    fn analyze(
        self: &Rc<Self>,
        button: &gtk::Button,
        session: Rc<crate::session::Session>,
        url: String,
        config: AppConfig,
    ) {
        let token = session.begin_probe();
        let current = self.generation.get();
        self.busy(button, session.lang.current(), true);
        self.error.label.set_visible(false);
        self.formats.update(None);
        self.preview.loading();
        let proxy = config.proxy_url.clone();
        let button = button.clone();
        let state = self.clone();
        glib::spawn_future_local(async move {
            let result = run(Job::Probe(url, config), token.clone(), |_| {}).await;
            let tr = session.lang.current();
            state.busy(&button, tr, false);
            if state.generation.get() == current {
                match token.check().and(result) {
                    Ok(Outcome::Analyzed(item)) => {
                        state.preview.show(&item, proxy);
                        state.formats.update(Some(item));
                    }
                    Err(e) => {
                        state.preview.stack.set_visible(false);
                        state.error.set(tr, Message::Error(e));
                        state.error.label.set_visible(true);
                        state.caption.set(tr, Message::Key(K::Retry));
                    }
                    _ => unreachable!(),
                }
            }
            session.end_probe();
        });
    }
}
