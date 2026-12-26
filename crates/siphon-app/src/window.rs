//! Main `AdwApplicationWindow` shell with localized Download, Audio Extract, and Queue views.

use crate::flow;
use adw::prelude::*;
use gtk4 as gtk;
use gtk4::gio;
use libadwaita as adw;
use siphon_core::deps::{self, DependencyReport, ResolvedTool, ToolKind, ToolSource};
use siphon_core::i18n::{TextKey, Translator};

use crate::app::{APP_ID, REPOSITORY_URL};

/// Builds the main Siphon application window.
pub fn build_main_window(
    app: &adw::Application,
    tr: Translator,
    defaults: siphon_core::AppConfig,
) -> adw::ApplicationWindow {
    let stack = adw::ViewStack::new();
    stack.set_vexpand(true);

    let overlay = adw::ToastOverlay::new();
    let download_view = adw::PreferencesPage::new();
    let download_page = stack.add_titled_with_icon(
        &download_view,
        Some("download"),
        tr.get(TextKey::TabDownload),
        "folder-download-symbolic",
    );
    download_page.set_needs_attention(false);

    let audio_view = adw::PreferencesPage::new();
    stack.add_titled_with_icon(
        &audio_view,
        Some("audio"),
        tr.get(TextKey::TabAudioExtract),
        "audio-x-generic-symbolic",
    );

    let session = crate::session::Session::new(&stack, &overlay, tr, defaults.clone());
    flow::populate(&download_view, tr, session.clone(), &defaults, false);
    let mut group = add_dependencies(&download_view, tr, &deps::locate_all());
    flow::populate(&audio_view, tr, session.clone(), &defaults, true);
    let header_switcher = adw::ViewSwitcher::builder()
        .stack(&stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();

    let menu = gio::Menu::new();
    menu.append(Some(tr.get(TextKey::Preferences)), Some("win.preferences"));
    menu.append(Some(tr.get(TextKey::MenuAbout)), Some("win.about"));

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .tooltip_text(tr.get(TextKey::Menu))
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
    overlay.set_child(Some(&stack));
    toolbar_view.set_content(Some(&overlay));
    toolbar_view.add_bottom_bar(&bottom_switcher);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(tr.get(TextKey::AppName))
        .default_width(820)
        .default_height(620)
        .width_request(360)
        .height_request(480)
        .content(&toolbar_view)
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

    crate::setup::offer(&window, tr, move || {
        download_view.remove(&group);
        group = add_dependencies(&download_view, tr, &deps::locate_all());
    });
    session.guard_close(&window);
    let preferences = gio::SimpleAction::new("preferences", None);
    let weak = window.downgrade();
    preferences.connect_activate(move |_, _| {
        if let Some(win) = weak.upgrade() {
            crate::preferences::show(&win, tr, session.clone())
        }
    });
    window.add_action(&preferences);
    app.set_accels_for_action("win.preferences", &["<Control>comma"]);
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

fn add_dependencies(
    page: &adw::PreferencesPage,
    tr: Translator,
    deps_report: &DependencyReport,
) -> adw::PreferencesGroup {
    let deps_group = adw::PreferencesGroup::builder()
        .title(tr.get(TextKey::DependenciesGroupTitle))
        .description(tr.get(TextKey::DependenciesGroupDescription))
        .build();

    for kind in [ToolKind::YtDlp, ToolKind::Ffmpeg, ToolKind::Ffprobe] {
        gtk::glib::g_debug!("siphon", "Discovery {:?}", deps_report.get(kind));
        let row = build_dependency_row(kind, deps_report.get(kind), tr);
        deps_group.add(&row);
    }

    page.add(&deps_group);
    deps_group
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
        .use_markup(false)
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
