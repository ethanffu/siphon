//! Main `AdwApplicationWindow` shell with localized Download, Audio Extract, and Queue views.

use adw::prelude::*;
use gtk4 as gtk;
use gtk4::gio;
use libadwaita as adw;
use siphon_core::deps::{self, DependencyReport, ResolvedTool, ToolKind, ToolSource};
use siphon_core::domain::AudioFormat;
use siphon_core::i18n::{TextKey, Translator};

use crate::app::{APP_ID, REPOSITORY_URL};

/// Builds the main Siphon application window.
pub fn build_main_window(app: &adw::Application, tr: Translator) -> adw::ApplicationWindow {
    let toast_overlay = adw::ToastOverlay::new();
    let stack = adw::ViewStack::new();
    stack.set_vexpand(true);

    let deps_report = deps::locate_all();

    let download_view = build_download_view(tr, &deps_report, &toast_overlay);
    let download_page = stack.add_titled_with_icon(
        &download_view,
        Some("download"),
        tr.get(TextKey::TabDownload),
        "folder-download-symbolic",
    );
    download_page.set_needs_attention(false);

    let audio_view = build_audio_extract_view(tr);
    stack.add_titled_with_icon(
        &audio_view,
        Some("audio"),
        tr.get(TextKey::TabAudioExtract),
        "audio-x-generic-symbolic",
    );

    let queue_view = build_queue_view(tr);
    stack.add_titled_with_icon(
        &queue_view,
        Some("queue"),
        tr.get(TextKey::TabQueue),
        "view-list-symbolic",
    );

    let header_switcher = adw::ViewSwitcher::builder()
        .stack(&stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();

    let menu = gio::Menu::new();
    menu.append(Some(tr.get(TextKey::MenuAbout)), Some("win.about"));

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .primary(true)
        .build();

    let header_bar = adw::HeaderBar::builder()
        .title_widget(&header_switcher)
        .build();
    header_bar.pack_end(&menu_button);

    let bottom_switcher = adw::ViewSwitcherBar::builder()
        .stack(&stack)
        .reveal(false)
        .build();

    let toolbar_view = adw::ToolbarView::new();
    toolbar_view.add_top_bar(&header_bar);
    toolbar_view.set_content(Some(&stack));
    toolbar_view.add_bottom_bar(&bottom_switcher);

    toast_overlay.set_child(Some(&toolbar_view));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(tr.get(TextKey::AppName))
        .default_width(820)
        .default_height(620)
        .width_request(360)
        .height_request(480)
        .content(&toast_overlay)
        .build();

    // Switch to bottom view switcher bar on narrow windows per GNOME HIG.
    let narrow_condition = adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        550.0,
        adw::LengthUnit::Sp,
    );
    let breakpoint = adw::Breakpoint::new(narrow_condition);
    let header_title = adw::WindowTitle::new(tr.get(TextKey::AppName), "");
    breakpoint.add_setter(&bottom_switcher, "reveal", Some(&true.to_value()));
    breakpoint.add_setter(&header_bar, "title-widget", Some(&header_title.to_value()));
    window.add_breakpoint(breakpoint);

    let about_action = gio::SimpleAction::new("about", None);
    let window_weak = window.downgrade();
    about_action.connect_activate(move |_, _| {
        if let Some(win) = window_weak.upgrade() {
            show_about_dialog(&win, tr);
        }
    });
    window.add_action(&about_action);

    window
}

fn build_download_view(
    tr: Translator,
    deps_report: &DependencyReport,
    toast_overlay: &adw::ToastOverlay,
) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let download_group = adw::PreferencesGroup::builder()
        .title(tr.get(TextKey::DownloadTitle))
        .description(tr.get(TextKey::DownloadDescription))
        .build();

    let url_entry = adw::EntryRow::builder()
        .title(tr.get(TextKey::UrlEntryTitle))
        .show_apply_button(false)
        .build();
    url_entry.set_tooltip_text(Some(tr.get(TextKey::UrlEntryPlaceholder)));

    let action_button = gtk::Button::builder()
        .label(tr.get(TextKey::DownloadActionLabel))
        .valign(gtk::Align::Center)
        .css_classes(["suggested-action"])
        .build();

    let overlay_ref = toast_overlay.clone();
    let hint_text = tr.get(TextKey::DownloadActionPlaceholderHint);
    action_button.connect_clicked(move |_| {
        let toast = adw::Toast::new(hint_text);
        overlay_ref.add_toast(toast);
    });

    url_entry.add_suffix(&action_button);
    download_group.add(&url_entry);
    page.add(&download_group);

    let deps_group = adw::PreferencesGroup::builder()
        .title(tr.get(TextKey::DependenciesGroupTitle))
        .description(tr.get(TextKey::DependenciesGroupDescription))
        .build();

    for kind in [ToolKind::YtDlp, ToolKind::Ffmpeg, ToolKind::Ffprobe] {
        let row = build_dependency_row(kind, deps_report.get(kind), tr);
        deps_group.add(&row);
    }

    page.add(&deps_group);
    page
}

fn build_dependency_row(
    kind: ToolKind,
    resolved: Option<&ResolvedTool>,
    tr: Translator,
) -> adw::ActionRow {
    let (subtitle, status_label, css_class) = match resolved {
        Some(tool) => {
            let source_text = match tool.source {
                ToolSource::AppImageBundle => tr.get(TextKey::DependencyFoundAppImage),
                ToolSource::UserManaged => tr.get(TextKey::DependencyFoundUserManaged),
                ToolSource::SystemPath => tr.get(TextKey::DependencyFoundSystemPath),
            };
            (tool.path.display().to_string(), source_text, "success")
        }
        None => (
            tr.get(TextKey::DependencyMissing).to_string(),
            tr.get(TextKey::DependencyMissing),
            "warning",
        ),
    };

    let row = adw::ActionRow::builder()
        .title(kind.binary_name())
        .subtitle(&subtitle)
        .build();

    let badge = gtk::Label::builder()
        .label(status_label)
        .valign(gtk::Align::Center)
        .css_classes(["caption", css_class])
        .build();

    row.add_suffix(&badge);
    row
}

fn build_audio_extract_view(tr: Translator) -> adw::PreferencesPage {
    let page = adw::PreferencesPage::new();

    let hero = adw::StatusPage::builder()
        .icon_name("audio-x-generic-symbolic")
        .title(tr.get(TextKey::AudioExtractTitle))
        .description(tr.get(TextKey::AudioExtractDescription))
        .build();

    let hero_group = adw::PreferencesGroup::new();
    hero_group.add(&hero);
    page.add(&hero_group);

    let formats_group = adw::PreferencesGroup::builder()
        .title(tr.get(TextKey::AudioFormatsGroupTitle))
        .build();

    for format in [
        AudioFormat::Mp3,
        AudioFormat::Flac,
        AudioFormat::M4a,
        AudioFormat::Opus,
    ] {
        let row = adw::ActionRow::builder()
            .title(format.label())
            .subtitle(format!(
                ".{} · {}",
                format.extension(),
                format.ffmpeg_codec()
            ))
            .build();
        formats_group.add(&row);
    }

    page.add(&formats_group);
    page
}

fn build_queue_view(tr: Translator) -> adw::StatusPage {
    adw::StatusPage::builder()
        .icon_name("view-list-symbolic")
        .title(tr.get(TextKey::QueueTitle))
        .description(tr.get(TextKey::QueueEmptyDescription))
        .build()
}

fn show_about_dialog(parent: &adw::ApplicationWindow, tr: Translator) {
    let dialog = adw::AboutDialog::builder()
        .application_name(tr.get(TextKey::AppName))
        .application_icon(APP_ID)
        .version(env!("CARGO_PKG_VERSION"))
        .developer_name("Siphon Contributors")
        .website(REPOSITORY_URL)
        .issue_url(format!("{REPOSITORY_URL}/issues"))
        .comments(tr.get(TextKey::AboutComments))
        .license_type(gtk::License::MitX11)
        .copyright("© 2026 Siphon Contributors")
        .build();

    dialog.present(Some(parent));
}
