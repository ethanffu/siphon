use crate::{flow, session::Session};
use gtk4 as gtk;
use libadwaita::{self as adw, prelude::*};
use siphon_core::deps::{self, ToolKind, ToolSource};
use siphon_core::{AppConfig, DownloadMode, Locale, TextKey as K, Translator, config};
use std::rc::Rc;

pub fn show(parent: &adw::ApplicationWindow, session: Rc<Session>) {
    let manager = session.clone();
    let lang = &manager.lang;
    let tr = lang.current();
    let c = session.settings.borrow();
    let dialog = adw::PreferencesDialog::new();
    lang.text(&dialog, "title", K::Preferences);
    let page = adw::PreferencesPage::new();
    dialog.add(&page);
    let group = adw::PreferencesGroup::new();
    lang.text(&group, "title", K::Defaults);
    page.add(&group);
    let folder = flow::entry(&group, lang, K::Destination);
    folder.set_text(&c.output_dir.to_string_lossy());
    let mode = flow::choice(
        &group,
        lang,
        K::Mode,
        &[tr.get(K::Video), tr.get(K::AudioOnly)],
        &[K::Video, K::AudioOnly],
    );
    mode.set_selected(u32::from(c.default_mode == DownloadMode::AudioExtract));
    let format = flow::choice(
        &group,
        lang,
        K::Format,
        &flow::AUDIO.map(|f| f.label()),
        &[],
    );
    format.set_selected(flow::audio_index(&c));
    let limit = adw::SpinRow::with_range(1., config::MAX_JOBS as f64, 1.);
    lang.text(&limit, "title", K::Limit);
    limit.set_value(c.max_concurrent_downloads as f64);
    group.add(&limit);
    let language = flow::choice(
        &group,
        lang,
        K::Language,
        &[tr.get(K::System), "English", "简体中文"],
        &[K::System],
    );
    let locales = [None, Some(Locale::En), Some(Locale::ZhCn)];
    language.set_selected(
        locales
            .iter()
            .position(|l| *l == c.locale_override)
            .unwrap() as u32,
    );
    let optional = adw::PreferencesGroup::new();
    lang.text(&optional, "title", K::SessionOnly);
    page.add(&optional);
    let cookies = flow::entry(&optional, lang, K::Cookies);
    if let Some(path) = &c.cookies_file {
        cookies.set_text(&path.to_string_lossy());
    }
    let proxy = adw::PasswordEntryRow::new();
    lang.text(&proxy, "title", K::Proxy);
    proxy.set_text(c.proxy_url.as_deref().unwrap_or_default());
    optional.add(&proxy);
    drop(c);
    let preview = session.clone();
    let handler = language.connect_selected_notify(move |row| {
        if let Some(locale) = locales.get(row.selected() as usize) {
            preview
                .lang
                .switch(Translator::new(locale.unwrap_or_else(Locale::detect)));
        }
    });
    let restore = session.clone();
    let saved = Rc::new(std::cell::Cell::new(false));
    let committed = saved.clone();
    let handler = std::cell::RefCell::new(Some(handler));
    let selector = language.clone();
    dialog.connect_closed(move |_| {
        if let Some(id) = handler.take() {
            selector.disconnect(id);
        }
        if !committed.get() {
            restore.lang.switch(tr);
        }
    });
    add_dependencies(&page, lang);

    let save = gtk::Button::new();
    lang.text(&save, "label", K::Apply);
    save.set_margin_top(12);
    save.add_css_class("suggested-action");
    optional.add(&save);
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
            cookies_file: (!cookies.text().is_empty()).then(|| cookies.text().as_str().into()),
            proxy_url: (!proxy.text().is_empty()).then(|| proxy.text().to_string()),
            cookies_from_browser: None,
        };
        if let Err(e) = config::save(&next) {
            dialog.add_toast(adw::Toast::new(session.lang.current().get(
                if e.kind() == std::io::ErrorKind::InvalidInput {
                    K::InvalidFolder
                } else {
                    K::SaveError
                },
            )));
            return;
        }
        saved.set(true);
        session.apply(next);
        dialog.close();
    });
    dialog.present(Some(parent));
}

// Discover on every open, including after the modal AppImage setup completes.
fn add_dependencies(page: &adw::PreferencesPage, lang: &crate::language::Language) {
    let group = adw::PreferencesGroup::new();
    lang.text(&group, "title", K::DependenciesGroupTitle);
    lang.text(&group, "description", K::DependenciesGroupDescription);
    let report = deps::locate_all();
    for kind in [ToolKind::YtDlp, ToolKind::Ffmpeg, ToolKind::Ffprobe] {
        let row = adw::ActionRow::builder()
            .title(kind.binary_name())
            .use_markup(false)
            .build();
        let badge = gtk::Label::new(None);
        badge.add_css_class("caption");
        let key = if let Some(tool) = report.get(kind) {
            row.set_subtitle(&tool.path.to_string_lossy());
            badge.add_css_class("success");
            match tool.source {
                ToolSource::AppImageBundle => K::DependencyFoundAppImage,
                ToolSource::UserManaged => K::DependencyFoundUserManaged,
                ToolSource::SystemPath => K::DependencyFoundSystemPath,
            }
        } else {
            lang.text(&row, "subtitle", K::DependencyMissing);
            badge.add_css_class("warning");
            K::DependencyMissing
        };
        lang.text(&badge, "label", key);
        row.add_suffix(&badge);
        group.add(&row);
    }
    page.add(&group);
}
