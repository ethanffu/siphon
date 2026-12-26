//! Each local form has an independent analysis and a queueable snapshot.
use crate::{
    flow::{self, AUDIO, Job, Outcome, choice, entry},
    language::{Feedback, Message, duration},
    session::Session,
};
use gtk4::{self as gtk, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{AppConfig, TextKey as K, engine::Cancellation};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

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
        let input = entry(&group, lang, if merge { K::VideoInput } else { K::Input });
        let audio = merge.then(|| entry(&group, lang, K::AudioInput));
        let track = choice(&group, lang, K::Track, &[], &[]);
        track.set_visible(false);
        let format = if merge {
            choice(&group, lang, K::Container, &["MKV", "MP4"], &[])
        } else {
            let row = choice(&group, lang, K::Format, &AUDIO.map(|f| f.label()), &[]);
            row.set_selected(flow::audio_index(defaults));
            row
        };
        let folder = entry(&group, lang, K::Destination);
        folder.set_text(&defaults.output_dir.to_string_lossy());
        let name = entry(&group, lang, K::Filename);
        let label = gtk::Label::builder()
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .xalign(0.)
            .selectable(true)
            .visible(false)
            .build();
        group.add(&label);
        let feedback = Feedback::new(lang, label, Message::Literal(String::new()));
        let warning = gtk::Label::builder()
            .wrap(true)
            .xalign(0.)
            .visible(false)
            .css_classes(["warning"])
            .build();
        lang.text(&warning, "label", K::Mismatch);
        group.add(&warning);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.set_margin_top(10);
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
            row.connect_changed(move |_| {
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
                result.label.set_visible(true);
                match token.check().and(outcome) {
                    Ok(Outcome::Inspected(media, second)) => {
                        caption.set(tr, Message::Key(K::Probe));
                        result.label.remove_css_class("error");
                        let time = |d: Option<f64>| duration(d.map(|d| d.round() as u64));
                        let summary = if let Some(second) = second {
                            mp4.set(media.check_merge(&second, true).is_ok());
                            warning.set_visible(media.mismatch(&second));
                            format!(
                                "{} · {}   /   {} · {}",
                                media.video.unwrap(),
                                time(media.duration),
                                second.audio[0].codec,
                                time(second.duration)
                            )
                        } else {
                            let list = gtk::StringList::new(&[]);
                            for (i, t) in media.audio.iter().enumerate() {
                                list.append(&format!(
                                    "{} · {} · {} · {} ch",
                                    i + 1,
                                    t.language,
                                    t.codec,
                                    t.channels
                                ));
                            }
                            tracks.set_model(Some(&list));
                            tracks.set_selected(0);
                            tracks.set_visible(true);
                            time(media.duration)
                        };
                        result.set(tr, Message::Literal(summary));
                        button.set_sensitive(true);
                    }
                    Err(e) => {
                        caption.set(tr, Message::Key(K::Retry));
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
            let folder = PathBuf::from(folder.text().as_str());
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
