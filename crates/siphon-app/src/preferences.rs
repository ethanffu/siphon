use crate::{flow, session::Session};
use gtk4 as gtk;
use libadwaita::{self as adw, prelude::*};
use siphon_core::{AppConfig, DownloadMode, Locale, TextKey as K, Translator, config};
use std::rc::Rc;

pub fn show(parent: &adw::ApplicationWindow, tr: Translator, session: Rc<Session>) {
    let c = session.settings.borrow();
    let dialog = adw::PreferencesDialog::builder()
        .title(tr.get(K::Preferences))
        .build();
    let page = adw::PreferencesPage::new();
    dialog.add(&page);
    let group = adw::PreferencesGroup::builder()
        .title(tr.get(K::Defaults))
        .description(tr.get(K::Restart))
        .build();
    page.add(&group);
    let folder = flow::entry(&group, tr, K::Destination);
    folder.set_text(&c.output_dir.to_string_lossy());
    let mode = flow::choice(
        &group,
        tr.get(K::Mode),
        &[tr.get(K::Video), tr.get(K::AudioOnly)],
    );
    mode.set_selected(u32::from(c.default_mode == DownloadMode::AudioExtract));
    let format = flow::choice(&group, tr.get(K::Format), &flow::AUDIO.map(|f| f.label()));
    format.set_selected(flow::audio_index(&c));
    let limit = adw::SpinRow::with_range(1., config::MAX_JOBS as f64, 1.);
    limit.set_title(tr.get(K::Limit));
    limit.set_value(c.max_concurrent_downloads as f64);
    group.add(&limit);
    let language = flow::choice(
        &group,
        tr.get(K::Language),
        &[tr.get(K::System), "English", "简体中文"],
    );
    let locales = [None, Some(Locale::En), Some(Locale::ZhCn)];
    language.set_selected(
        locales
            .iter()
            .position(|l| *l == c.locale_override)
            .unwrap() as u32,
    );
    drop(c);
    let save = gtk::Button::with_label(tr.get(K::Apply));
    save.add_css_class("suggested-action");
    group.add(&save);
    let weak = dialog.downgrade();
    save.connect_clicked(move |_| {
        let Some(dialog) = weak.upgrade() else { return };
        let next = AppConfig {
            output_dir: folder.text().as_str().into(),
            default_mode: if mode.selected() == 0 {
                DownloadMode::Video
            } else {
                DownloadMode::AudioExtract
            },
            default_audio_format: flow::AUDIO[format.selected() as usize],
            max_concurrent_downloads: limit.value() as usize,
            locale_override: locales[language.selected() as usize],
            ..Default::default()
        };
        if let Err(e) = config::save(&next) {
            dialog.add_toast(adw::Toast::new(tr.get(
                if e.kind() == std::io::ErrorKind::InvalidInput {
                    K::InvalidFolder
                } else {
                    K::SaveError
                },
            )));
            return;
        }
        session.apply(next);
        dialog.close();
    });
    dialog.present(Some(parent));
}
