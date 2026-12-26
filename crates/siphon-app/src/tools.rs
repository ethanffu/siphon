//! Local audio extraction with automatic stream analysis and a compact card layout.
use crate::{
    flow::{self, AUDIO, Job, Outcome},
    language::{Feedback, Message, duration},
    metadata::{channels, codec_label, container_label, join, track},
    session::Session,
};
use gtk4::{self as gtk, gdk, gio, glib, prelude::*};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{
    AppConfig, TextKey as K, Translator,
    engine::{Cancellation, MediaInfo},
};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

const DROP_CSS: &str = "
.siphon-drop {
  border: 2px dashed alpha(@window_fg_color, 0.28);
  border-radius: 12px;
  background-color: alpha(@window_fg_color, 0.03);
}
.siphon-drop.drop-hover {
  border-color: @accent_bg_color;
  background-color: alpha(@accent_bg_color, 0.10);
}
.siphon-summary {
  padding: 12px;
}
.siphon-summary.drop-hover {
  box-shadow: 0 0 0 2px alpha(@accent_bg_color, 0.55);
}
.siphon-meta {
  color: @window_fg_color;
}
.siphon-field-entry {
  min-height: 0;
  padding-left: 0;
  padding-right: 0;
  background: none;
  box-shadow: none;
}
";

fn install_css() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_bytes(&glib::Bytes::from_static(DROP_CSS.as_bytes()));
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

enum State {
    Empty,
    Loading,
    Ready { path: PathBuf, media: MediaInfo },
    Failed { path: PathBuf },
}

struct Ui {
    session: Rc<Session>,
    empty: gtk::Box,
    summary: gtk::Box,
    leading: gtk::Stack,
    spinner: gtk::Spinner,
    name: gtk::Label,
    meta: gtk::Label,
    error_box: gtk::Box,
    error: Feedback,
    retry: gtk::Button,
    error_change: gtk::Button,
    change: gtk::Button,
    choose: gtk::Button,
    settings: adw::PreferencesGroup,
    format: adw::ComboRow,
    track: adw::ComboRow,
    name_row: gtk::Entry,
    folder_row: gtk::Entry,
    invalid: Feedback,
    add: gtk::Button,
    state: RefCell<State>,
    generation: Cell<u64>,
    running: RefCell<Option<Cancellation>>,
}

fn time(media: &MediaInfo) -> String {
    duration(media.duration.map(|d| d.round() as u64))
}

impl Ui {
    fn meta_text(&self, tr: Translator) -> String {
        match &*self.state.borrow() {
            State::Empty => String::new(),
            State::Loading => tr.get(K::Analyzing).into(),
            State::Failed { .. } => tr.get(K::Failed).into(),
            State::Ready { path, media } => {
                let container = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map_or_else(|| "—".into(), container_label);
                let selected = self.track.selected() as usize;
                let (codec, channel_layout) = media
                    .audio
                    .get(selected)
                    .or_else(|| media.audio.first())
                    .map_or_else(
                        || ("—".into(), "—".into()),
                        |track| (codec_label(&track.codec), channels(track.channels, tr)),
                    );
                join([container, time(media), codec, channel_layout])
            }
        }
    }
    fn render_meta(&self) {
        let tr = self.session.lang.current();
        self.meta.set_text(&self.meta_text(tr));
    }
    fn refresh_tracks(&self, tr: Translator) {
        let state = self.state.borrow();
        let State::Ready { media, .. } = &*state else {
            return;
        };
        let model = gtk::StringList::new(&[]);
        for (index, audio) in media.audio.iter().enumerate() {
            model.append(&track(index, audio, tr));
        }
        let current = self.track.selected();
        let selected = if current < media.audio.len() as u32 {
            current
        } else {
            0
        };
        self.track.set_model(Some(&model));
        self.track.set_selected(selected);
    }
    fn start_inspect(self: &Rc<Self>, path: PathBuf, reset_name: bool) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        if let Some(token) = self.running.borrow_mut().take() {
            token.cancel();
        }
        if reset_name {
            let stem = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.name_row.set_text(&stem);
        }
        let filename = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        self.name.set_text(&filename);
        self.name.set_tooltip_text(Some(&path.to_string_lossy()));
        self.empty.set_visible(false);
        self.summary.set_visible(true);
        self.error_box.set_visible(false);
        self.settings.set_visible(false);
        self.add.set_visible(false);
        self.add.set_sensitive(false);
        self.track.set_visible(false);
        self.track.set_selected(0);
        self.invalid.label.set_visible(false);
        self.spinner.set_spinning(true);
        self.leading.set_visible_child_name("spinner");
        self.state.replace(State::Loading);
        self.render_meta();
        let token = Cancellation::default();
        self.running.replace(Some(token.clone()));
        let ui = self.clone();
        glib::spawn_future_local(async move {
            let result = flow::run(Job::Inspect(path.clone()), token.clone(), |_| {}).await;
            if ui.generation.get() != generation {
                return;
            }
            ui.running.replace(None);
            match token.check().and(result) {
                Ok(Outcome::Inspected(media)) => ui.ready(path, media),
                Ok(_) => unreachable!(),
                Err(siphon_core::SiphonError::Cancelled) => {}
                Err(error) => ui.failed(path, error),
            }
        });
    }
    fn select_file(self: &Rc<Self>, path: PathBuf) {
        self.start_inspect(path, true);
    }
    fn ready(self: &Rc<Self>, path: PathBuf, media: MediaInfo) {
        self.spinner.set_spinning(false);
        self.leading.set_visible_child_name("icon");
        let multiple = media.audio.len() > 1;
        self.state.replace(State::Ready { path, media });
        self.refresh_tracks(self.session.lang.current());
        self.track.set_visible(multiple);
        self.render_meta();
        self.error_box.set_visible(false);
        self.invalid.label.set_visible(false);
        self.settings.set_visible(true);
        self.add.set_visible(true);
        self.add.set_sensitive(true);
    }
    fn failed(self: &Rc<Self>, path: PathBuf, error: siphon_core::SiphonError) {
        self.spinner.set_spinning(false);
        self.leading.set_visible_child_name("icon");
        self.state.replace(State::Failed { path });
        self.render_meta();
        let tr = self.session.lang.current();
        self.error.set(tr, Message::Error(error));
        self.error_box.set_visible(true);
        self.settings.set_visible(false);
        self.add.set_visible(false);
        self.add.set_sensitive(false);
        self.track.set_visible(false);
        self.invalid.label.set_visible(false);
    }
    fn add_to_queue(self: &Rc<Self>) {
        let path = match &*self.state.borrow() {
            State::Ready { path, .. } => path.clone(),
            _ => return,
        };
        let tr = self.session.lang.current();
        let format = AUDIO
            .get(self.format.selected() as usize)
            .copied()
            .unwrap_or_default();
        let stem = self.name_row.text();
        let folder = flow::expand_home(Path::new(self.folder_row.text().as_str()));
        let problem = if !folder.is_absolute() {
            Some(K::InvalidFolder)
        } else if stem.trim().is_empty()
            || Path::new(stem.as_str()).file_name() != Some(stem.as_str().as_ref())
        {
            Some(K::InvalidName)
        } else {
            None
        };
        if let Some(key) = problem {
            self.invalid.label.set_visible(true);
            self.invalid.set(tr, Message::Key(key));
            return;
        }
        self.invalid.label.set_visible(false);
        self.session.submit(Job::Local {
            input: path,
            output: folder.join(format!("{stem}.{}", format.extension())),
            track: self.track.selected() as usize,
            format,
        });
    }
}

fn field_label(lang: &crate::language::Language, key: K) -> gtk::Label {
    let label = gtk::Label::builder()
        .xalign(0.)
        .css_classes(["caption", "dim-label"])
        .build();
    lang.text(&label, "label", key);
    label
}

fn name_row(
    group: &adw::PreferencesGroup,
    lang: &crate::language::Language,
) -> (adw::PreferencesRow, gtk::Entry) {
    let row = adw::PreferencesRow::new();
    lang.text(&row, "title", K::Filename);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.set_margin_top(6);
    body.set_margin_bottom(6);
    let title = field_label(lang, K::Filename);
    let entry = gtk::Entry::builder()
        .has_frame(false)
        .css_classes(["flat", "siphon-field-entry"])
        .hexpand(true)
        .xalign(0.)
        .build();
    entry.update_relation(&[gtk::accessible::Relation::LabelledBy(&[title.upcast_ref()])]);
    entry.connect_changed(|entry| entry.set_tooltip_text(Some(&entry.text())));
    body.append(&title);
    body.append(&entry);
    row.set_child(Some(&body));
    group.add(&row);
    (row, entry)
}

fn folder_row(
    group: &adw::PreferencesGroup,
    lang: &crate::language::Language,
    path: &Path,
) -> (adw::PreferencesRow, gtk::Entry) {
    let row = adw::PreferencesRow::new();
    lang.text(&row, "title", K::Destination);
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.set_margin_top(6);
    body.set_margin_bottom(6);
    let title = field_label(lang, K::Destination);
    let entry = gtk::Entry::builder()
        .has_frame(false)
        .css_classes(["flat", "siphon-field-entry"])
        .hexpand(true)
        .xalign(0.)
        .build();
    entry.update_relation(&[gtk::accessible::Relation::LabelledBy(&[title.upcast_ref()])]);
    entry.connect_changed(|entry| {
        let path = flow::expand_home(Path::new(entry.text().as_str()));
        entry.set_tooltip_text(Some(&path.to_string_lossy()));
    });
    entry.set_text(&flow::abbreviate_home(path).to_string_lossy());
    let focus = gtk::EventControllerFocus::new();
    let weak = entry.downgrade();
    focus.connect_leave(move |_| {
        if let Some(entry) = weak.upgrade() {
            let path = flow::expand_home(Path::new(entry.text().as_str()));
            if path.is_absolute() {
                entry.set_text(&flow::abbreviate_home(&path).to_string_lossy());
            }
        }
    });
    entry.add_controller(focus);
    let browse = gtk::Button::builder()
        .icon_name("folder-open-symbolic")
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    lang.text(&browse, "tooltip-text", K::Browse);
    let weak = entry.downgrade();
    browse.connect_clicked(move |button| {
        let Some(entry) = weak.upgrade() else {
            return;
        };
        let parent = button.root().and_downcast::<gtk::Window>();
        let dialog = gtk::FileDialog::new();
        let current = flow::expand_home(Path::new(entry.text().as_str()));
        if current.is_absolute() {
            dialog.set_initial_folder(Some(&gio::File::for_path(current)));
        }
        let weak = entry.downgrade();
        dialog.select_folder(parent.as_ref(), gio::Cancellable::NONE, move |result| {
            if let Some(entry) = weak.upgrade()
                && let Some(path) = result.ok().and_then(|file| file.path())
            {
                entry.set_text(&flow::abbreviate_home(&path).to_string_lossy());
            }
        });
    });
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    text.set_hexpand(true);
    text.append(&title);
    text.append(&entry);
    body.append(&text);
    body.append(&browse);
    row.set_child(Some(&body));
    group.add(&row);
    (row, entry)
}

fn pick_file(ui: &Rc<Ui>, anchor: &impl IsA<gtk::Widget>) {
    let parent = anchor.root().and_downcast::<gtk::Window>();
    let dialog = gtk::FileDialog::new();
    let ui = ui.clone();
    dialog.open(parent.as_ref(), gio::Cancellable::NONE, move |result| {
        if let Ok(file) = result
            && let Some(path) = file.path()
        {
            ui.select_file(path);
        }
    });
}

fn attach_drop(widget: &impl IsA<gtk::Widget>, ui: &Rc<Ui>) {
    let set_hover = |ui: &Ui, hover: bool| {
        for card in [&ui.empty, &ui.summary] {
            if hover {
                card.add_css_class("drop-hover");
            } else {
                card.remove_css_class("drop-hover");
            }
        }
    };
    let file_target = gtk::DropTarget::builder()
        .actions(gdk::DragAction::COPY)
        .formats(&gdk::ContentFormats::for_type(gio::File::static_type()))
        .name("siphon-drop-file")
        .build();
    let list_target = gtk::DropTarget::builder()
        .actions(gdk::DragAction::COPY)
        .formats(&gdk::ContentFormats::for_type(gdk::FileList::static_type()))
        .name("siphon-drop-list")
        .build();
    for target in [file_target, list_target] {
        let weak = Rc::downgrade(ui);
        target.connect_enter(move |_, _, _| {
            if let Some(ui) = weak.upgrade() {
                set_hover(&ui, true);
            }
            gdk::DragAction::COPY
        });
        let weak = Rc::downgrade(ui);
        target.connect_leave(move |_| {
            if let Some(ui) = weak.upgrade() {
                set_hover(&ui, false);
            }
        });
        let weak = Rc::downgrade(ui);
        let is_list = target.name().as_deref() == Some("siphon-drop-list");
        target.connect_drop(move |_, value, _, _| {
            let Some(ui) = weak.upgrade() else {
                return false;
            };
            set_hover(&ui, false);
            let path = if is_list {
                value
                    .get::<gdk::FileList>()
                    .ok()
                    .and_then(|list| list.files().into_iter().find_map(|file| file.path()))
            } else {
                value.get::<gio::File>().ok().and_then(|file| file.path())
            };
            if let Some(path) = path {
                ui.select_file(path);
                true
            } else {
                false
            }
        });
        widget.add_controller(target);
    }
}

pub fn populate(page: &gtk::Box, session: Rc<Session>, defaults: &AppConfig) {
    install_css();
    let lang = &session.lang;

    let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
    root.set_margin_bottom(24);

    let drop_icon = gtk::Image::builder()
        .icon_name("video-x-generic-symbolic")
        .pixel_size(48)
        .build();
    let drop_label = gtk::Label::builder().css_classes(["title-4"]).build();
    lang.text(&drop_label, "label", K::DropHere);
    let or_label = gtk::Label::builder().css_classes(["dim-label"]).build();
    lang.text(&or_label, "label", K::Or);
    let choose = gtk::Button::new();
    lang.text(&choose, "label", K::ChooseFile);
    let drop_content = gtk::Box::new(gtk::Orientation::Vertical, 8);
    drop_content.set_halign(gtk::Align::Center);
    drop_content.set_valign(gtk::Align::Center);
    drop_content.append(&drop_icon);
    drop_content.append(&drop_label);
    drop_content.append(&or_label);
    drop_content.append(&choose);
    let empty = gtk::Box::new(gtk::Orientation::Vertical, 0);
    empty.add_css_class("siphon-drop");
    empty.set_hexpand(true);
    empty.set_valign(gtk::Align::Start);
    let empty_margin = gtk::Box::new(gtk::Orientation::Vertical, 0);
    empty_margin.set_margin_top(28);
    empty_margin.set_margin_bottom(28);
    empty_margin.set_margin_start(16);
    empty_margin.set_margin_end(16);
    empty_margin.append(&drop_content);
    empty.append(&empty_margin);

    let leading = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(150)
        .vhomogeneous(false)
        .hhomogeneous(false)
        .valign(gtk::Align::Center)
        .build();
    let summary_icon = gtk::Image::builder()
        .icon_name("video-x-generic-symbolic")
        .pixel_size(32)
        .build();
    leading.add_named(&summary_icon, Some("icon"));
    let spinner = gtk::Spinner::new();
    spinner.set_size_request(32, 32);
    spinner.set_halign(gtk::Align::Center);
    spinner.set_valign(gtk::Align::Center);
    leading.add_named(&spinner, Some("spinner"));
    let name = gtk::Label::builder()
        .xalign(0.)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .css_classes(["heading"])
        .build();
    let meta = gtk::Label::builder()
        .xalign(0.)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .css_classes(["caption", "siphon-meta"])
        .build();
    let media_file = field_label(lang, K::MediaFile);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    text.append(&media_file);
    text.append(&name);
    text.append(&meta);
    let change = gtk::Button::builder()
        .icon_name("document-open-symbolic")
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    lang.text(&change, "tooltip-text", K::ChangeFile);
    let summary_inner = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    summary_inner.append(&leading);
    summary_inner.append(&text);
    summary_inner.append(&change);
    let summary = gtk::Box::new(gtk::Orientation::Vertical, 0);
    summary.add_css_class("card");
    summary.add_css_class("siphon-summary");
    summary.set_visible(false);
    summary.append(&summary_inner);

    let error_label = gtk::Label::builder()
        .xalign(0.)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .css_classes(["error"])
        .build();
    let error = Feedback::new(lang, error_label.clone(), Message::Literal(String::new()));
    let error_actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    error_actions.set_halign(gtk::Align::End);
    let error_change = gtk::Button::new();
    let error_change_content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    error_change_content.append(&gtk::Image::from_icon_name("document-open-symbolic"));
    let error_change_label = gtk::Label::new(None);
    lang.text(&error_change_label, "label", K::ChangeFile);
    error_change_content.append(&error_change_label);
    error_change.set_child(Some(&error_change_content));
    error_change.update_relation(&[gtk::accessible::Relation::LabelledBy(&[
        error_change_label.upcast_ref()
    ])]);
    let retry = gtk::Button::new();
    lang.text(&retry, "label", K::Retry);
    error_actions.append(&error_change);
    error_actions.append(&retry);
    let error_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    error_box.set_margin_start(12);
    error_box.set_margin_end(12);
    error_box.set_visible(false);
    error_box.append(&error_label);
    error_box.append(&error_actions);

    let settings = adw::PreferencesGroup::new();
    let format = flow::inline_choice(
        &settings,
        lang,
        K::OutputFormat,
        &AUDIO.map(|f| f.label()),
        &[],
    );
    format.set_selected(flow::audio_index(defaults));
    let track = flow::inline_choice(&settings, lang, K::Track, &[], &[]);
    track.set_visible(false);
    let (_name_row_widget, name_row) = name_row(&settings, lang);
    let (_folder_row_widget, folder_row) = folder_row(&settings, lang, &defaults.output_dir);
    settings.set_visible(false);

    let invalid_label = gtk::Label::builder()
        .xalign(0.)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .selectable(true)
        .css_classes(["error"])
        .visible(false)
        .build();
    invalid_label.set_margin_start(12);
    invalid_label.set_margin_end(12);
    let invalid = Feedback::new(lang, invalid_label.clone(), Message::Key(K::InvalidFolder));

    let add = gtk::Button::builder()
        .hexpand(true)
        .sensitive(false)
        .css_classes(["suggested-action"])
        .visible(false)
        .build();
    lang.text(&add, "label", K::Add);

    root.append(&empty);
    root.append(&summary);
    root.append(&error_box);
    root.append(&settings);
    root.append(&invalid.label);
    root.append(&add);
    page.append(&root);

    let ui = Rc::new(Ui {
        session,
        empty,
        summary,
        leading,
        spinner,
        name,
        meta,
        error_box,
        error,
        retry,
        error_change,
        change,
        choose,
        settings,
        format,
        track,
        name_row,
        folder_row,
        invalid,
        add,
        state: RefCell::new(State::Empty),
        generation: Cell::new(0),
        running: RefCell::new(None),
    });

    for button in [&ui.choose, &ui.change, &ui.error_change] {
        let weak = Rc::downgrade(&ui);
        button.connect_clicked(move |button| {
            if let Some(ui) = weak.upgrade() {
                pick_file(&ui, button);
            }
        });
    }
    let weak = Rc::downgrade(&ui);
    ui.retry.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            let path = match &*ui.state.borrow() {
                State::Failed { path } => Some(path.clone()),
                _ => None,
            };
            if let Some(path) = path {
                ui.start_inspect(path, false);
            }
        }
    });
    let weak = Rc::downgrade(&ui);
    ui.add.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.add_to_queue();
        }
    });
    let weak = Rc::downgrade(&ui);
    ui.track.connect_selected_notify(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.render_meta();
        }
    });
    let weak = Rc::downgrade(&ui);
    ui.session.lang.bind(&ui.meta, move |label, tr| {
        if let Some(ui) = weak.upgrade() {
            label.set_text(&ui.meta_text(tr));
        }
    });
    let weak = Rc::downgrade(&ui);
    ui.session.lang.bind(&ui.track, move |_, tr| {
        if let Some(ui) = weak.upgrade() {
            ui.refresh_tracks(tr);
        }
    });
    attach_drop(&root, &ui);
    let owner = ui.clone();
    root.connect_unrealize(move |_| {
        if let Some(token) = owner.running.borrow_mut().take() {
            token.cancel();
        }
    });
}
