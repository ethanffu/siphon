//! Each local form has an independent analysis and a queueable snapshot.
use crate::{
    flow::{self, AUDIO, Job, Outcome, choice, entry},
    language::{Feedback, Message, duration},
    session::Session,
};
use gtk4::{self as gtk, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{
    AppConfig, TextKey as K,
    engine::{Cancellation, MediaInfo, Track},
};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

fn source(
    group: &adw::PreferencesGroup,
    lang: &crate::language::Language,
    key: K,
) -> (adw::EntryRow, gtk::Label) {
    let row = adw::PreferencesRow::new();
    lang.text(&row, "title", key);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.set_margin_start(14);
    line.set_margin_end(14);
    line.set_margin_top(10);
    line.set_margin_bottom(10);
    let info = gtk::Box::new(gtk::Orientation::Vertical, 3);
    info.set_hexpand(true);
    let title = gtk::Label::builder().xalign(0.).build();
    lang.text(&title, "label", key);
    info.append(&title);
    let filename = gtk::Label::builder()
        .xalign(0.)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .visible(false)
        .build();
    info.append(&filename);
    let detail = gtk::Label::builder()
        .xalign(0.)
        .css_classes(["caption", "dim-label"])
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .build();
    detail
        .bind_property("label", &detail, "visible")
        .transform_to(|_, text: String| Some(!text.is_empty()))
        .sync_create()
        .build();
    info.append(&detail);
    line.append(&info);
    row.set_child(Some(&line));
    group.add(&row);
    let path = entry(group, lang, key);
    path.set_visible(false);
    let edit = gtk::ToggleButton::builder()
        .icon_name("document-edit-symbolic")
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .build();
    lang.text(&edit, "tooltip-text", K::EditPath);
    line.append(&edit);
    line.append(&flow::browse(&path, lang, key));
    let weak = path.downgrade();
    edit.connect_toggled(move |b| {
        if let Some(path) = weak.upgrade() {
            path.set_visible(b.is_active());
            if b.is_active() {
                path.grab_focus();
            }
        }
    });
    let weak = edit.downgrade();
    path.connect_entry_activated(move |_| {
        if let Some(b) = weak.upgrade() {
            b.set_active(false);
            b.grab_focus();
        }
    });
    row.connect_activate(move |_| edit.emit_clicked());
    path.connect_changed(move |path| {
        let text = path.text();
        let name = Path::new(text.as_str())
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&text);
        filename.set_text(name);
        filename.set_visible(!text.is_empty());
        filename.set_tooltip_text(Some(&text));
        if text.is_empty() {
            title.set_css_classes(&[])
        } else {
            title.set_css_classes(&["caption", "dim-label"])
        }
    });
    (path, detail)
}

fn track_text(index: usize, t: &Track, tr: siphon_core::Translator) -> String {
    let mut parts = vec![(index + 1).to_string(), t.codec.to_uppercase()];
    if !t.language.is_empty() && t.language != "und" {
        parts.push(t.language.to_uppercase());
    }
    match t.channels {
        0 => {}
        1 => parts.push(tr.get(K::Mono).into()),
        2 => parts.push(tr.get(K::Stereo).into()),
        n => parts.push(format!("{n} {}", tr.get(K::Channels))),
    }
    parts.join(" · ")
}

fn time(d: Option<f64>) -> String {
    duration(d.map(|d| d.round() as u64))
}

fn set_tracks(row: &adw::ComboRow, media: &MediaInfo, tr: siphon_core::Translator, selected: u32) {
    let model = gtk::StringList::new(&[]);
    for (i, t) in media.audio.iter().enumerate() {
        model.append(&track_text(i, t, tr));
    }
    row.set_model(Some(&model));
    row.set_selected(selected);
}

pub fn populate(page: &adw::PreferencesPage, session: Rc<Session>, defaults: &AppConfig) {
    for merge in [false, true] {
        let group = adw::PreferencesGroup::new();
        let lang = &session.lang;
        lang.text(
            &group,
            "title",
            if merge { K::Mux } else { K::AudioExtractTitle },
        );
        if merge {
            lang.text(&group, "description", K::Local)
        }
        page.add(&group);
        let inputs = adw::PreferencesGroup::new();
        lang.text(&inputs, "title", K::Inputs);
        group.add(&inputs);
        let (input, first) = source(&inputs, lang, if merge { K::VideoInput } else { K::Input });
        let (audio, second) = merge.then(|| source(&inputs, lang, K::AudioInput)).unzip();
        let output_group = adw::PreferencesGroup::new();
        output_group.set_margin_top(14);
        lang.text(&output_group, "title", K::Output);
        group.add(&output_group);
        let format = if merge {
            choice(&output_group, lang, K::Container, &["MKV", "MP4"], &[])
        } else {
            let row = choice(
                &output_group,
                lang,
                K::Format,
                &AUDIO.map(|f| f.label()),
                &[],
            );
            row.set_selected(flow::audio_index(defaults));
            row
        };
        let name = entry(&output_group, lang, K::Filename);
        let folder = flow::destination(&output_group, lang, &defaults.output_dir);
        let track = choice(&output_group, lang, K::Track, &[], &[]);
        track.set_visible(false);
        let streams = Rc::new(RefCell::new(None::<MediaInfo>));
        let data = streams.clone();
        let detail = first.clone();
        track.connect_selected_notify(move |row| {
            if let Some(media) = data.borrow().as_ref()
                && let Some(t) = media.audio.get(row.selected() as usize)
            {
                detail.set_text(&format!(
                    "{} · {}",
                    t.codec.to_uppercase(),
                    time(media.duration)
                ));
            }
        });
        let data = streams.clone();
        lang.bind(&track, move |row, tr| {
            if row.is_visible()
                && let Some(media) = data.borrow().as_ref()
            {
                set_tracks(row, media, tr, row.selected());
            }
        });
        name.connect_changed(|row| row.set_tooltip_text(Some(&row.text())));
        let label = gtk::Label::builder()
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .xalign(0.)
            .selectable(true)
            .visible(false)
            .build();
        label.set_margin_top(8);
        group.add(&label);
        let feedback = Feedback::new(lang, label, Message::Literal(String::new()));
        let warning = gtk::Label::builder()
            .wrap(true)
            .xalign(0.)
            .visible(false)
            .css_classes(["warning"])
            .build();
        lang.text(&warning, "label", K::Mismatch);
        warning.set_margin_top(8);
        inputs.add(&warning);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_margin_top(12);
        group.add(&actions);
        let analyze = gtk::Button::new();
        let caption = Feedback::new(lang, gtk::Label::new(None), Message::Key(K::Probe));
        analyze.set_child(Some(&caption.label));
        actions.append(&analyze);
        let cancel = gtk::Button::builder()
            .icon_name("process-stop-symbolic")
            .visible(false)
            .build();
        lang.text(&cancel, "tooltip-text", K::Cancel);
        actions.append(&cancel);
        let add = gtk::Button::builder()
            .hexpand(true)
            .sensitive(false)
            .css_classes(["suggested-action"])
            .build();
        lang.text(&add, "label", K::Add);
        actions.append(&add);
        let running = Rc::new(RefCell::new(None::<Cancellation>));
        let stop = {
            let running = running.clone();
            move || {
                if let Some(token) = running.borrow().as_ref() {
                    token.cancel()
                }
            }
        };
        let abort = stop.clone();
        cancel.connect_clicked(move |_| abort());
        let abort = stop.clone();
        group.connect_unrealize(move |_| abort());
        for row in std::iter::once(&input).chain(audio.iter()) {
            let (add, track, warning, label, abort) = (
                add.clone(),
                track.clone(),
                warning.clone(),
                feedback.label.clone(),
                stop.clone(),
            );
            let first = first.clone();
            let second = second.clone();
            row.connect_changed(move |_| {
                first.set_text("");
                if let Some(second) = &second {
                    second.set_text("");
                }
                abort();
                add.set_sensitive(false);
                track.set_visible(false);
                warning.set_visible(false);
                label.set_visible(false)
            });
        }
        let output = name.clone();
        input.connect_changed(move |row| {
            let path = PathBuf::from(row.text().as_str());
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            output.set_text(&format!("{stem}{}", if merge { "-mux" } else { "" }));
        });
        let paths = move || {
            (
                PathBuf::from(input.text().as_str()),
                audio.as_ref().map(|a| PathBuf::from(a.text().as_str())),
            )
        };
        let inspect = paths.clone();
        let (button, tracks, result) = (add.clone(), track.clone(), feedback.clone());
        let compatible = Rc::new(std::cell::Cell::new(true));
        let mp4 = compatible.clone();
        let owner = session.clone();
        analyze.connect_clicked(move |analyze| {
            let first = first.clone();
            let second_detail = second.clone();
            let streams = streams.clone();
            first.set_text("");
            if let Some(second) = &second_detail {
                second.set_text("");
            }
            let mp4 = mp4.clone();
            let (input, audio) = inspect();
            let token = Cancellation::default();
            running.replace(Some(token.clone()));
            let (running, button, tracks, result, caption, warning, cancel, analyze, owner) = (
                running.clone(),
                button.clone(),
                tracks.clone(),
                result.clone(),
                caption.clone(),
                warning.clone(),
                cancel.clone(),
                analyze.clone(),
                owner.clone(),
            );
            button.set_sensitive(false);
            analyze.set_sensitive(false);
            cancel.set_visible(true);
            tracks.set_visible(false);
            result.label.set_visible(false);
            warning.set_visible(false);
            caption.set(owner.lang.current(), Message::Key(K::Analyzing));
            glib::spawn_future_local(async move {
                let outcome = flow::run(Job::Inspect(input, audio), token.clone(), |_| {}).await;
                running.take();
                let tr = owner.lang.current();
                analyze.set_sensitive(true);
                cancel.set_visible(false);

                match token.check().and(outcome) {
                    Ok(Outcome::Inspected(media, second)) => {
                        caption.set(tr, Message::Key(K::Probe));
                        result.label.remove_css_class("error");

                        if let Some(second) = second {
                            mp4.set(media.check_merge(&second, true).is_ok());
                            warning.set_visible(media.mismatch(&second));
                            first.set_text(&format!(
                                "{} · {}",
                                media.video.unwrap().to_uppercase(),
                                time(media.duration)
                            ));
                            second_detail.unwrap().set_text(&format!(
                                "{} · {}",
                                second.audio[0].codec.to_uppercase(),
                                time(second.duration)
                            ));
                        } else {
                            streams.replace(Some(media));
                            set_tracks(&tracks, streams.borrow().as_ref().unwrap(), tr, 0);
                            tracks.notify("selected");
                            tracks.set_visible(true);
                        }
                        button.set_sensitive(true);
                    }
                    Err(e) => {
                        caption.set(tr, Message::Key(K::Retry));
                        result.label.set_visible(true);
                        result.label.add_css_class("error");
                        result.set(tr, Message::Error(e));
                    }
                    _ => unreachable!(),
                }
            });
        });
        let owner = session.clone();
        add.connect_clicked(move |b| {
            if !b.is_sensitive() {
                return;
            }
            let (input, audio) = paths();
            let index = format.selected() as usize;
            let format = AUDIO[index];
            let ext = if merge {
                ["mkv", "mp4"][index]
            } else {
                format.extension()
            };
            let stem = name.text();
            let folder = flow::output_dir(&folder);
            let problem = if merge && index == 1 && !compatible.get() {
                Some(K::BadMp4)
            } else if !folder.is_absolute() {
                Some(K::InvalidFolder)
            } else if stem.trim().is_empty()
                || Path::new(stem.as_str()).file_name() != Some(stem.as_str().as_ref())
            {
                Some(K::InvalidName)
            } else {
                None
            };
            if let Some(k) = problem {
                feedback.label.add_css_class("error");
                feedback.label.set_visible(true);
                feedback.set(owner.lang.current(), Message::Key(k));
                return;
            }
            if feedback.label.has_css_class("error") {
                feedback.label.set_visible(false);
            }
            owner.submit(Job::Local {
                input,
                audio,
                output: folder.join(format!("{stem}.{ext}")),
                track: track.selected() as usize,
                format,
            });
        });
    }
}
