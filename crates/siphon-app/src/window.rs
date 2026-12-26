//! Main `AdwApplicationWindow` shell with localized Download, Tools, and Queue views.

use crate::flow;
use adw::prelude::*;
use gtk4 as gtk;
use gtk4::gio;
use libadwaita as adw;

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

    let tools_body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    tools_body.set_margin_top(12);
    tools_body.set_margin_bottom(12);
    tools_body.set_margin_start(12);
    tools_body.set_margin_end(12);
    let tools_clamp = adw::Clamp::builder()
        .maximum_size(600)
        .child(&tools_body)
        .build();
    let tools_view = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&tools_clamp)
        .build();
    let tools_page = stack.add_titled_with_icon(
        &tools_view,
        Some("tools"),
        tr.get(TextKey::Tools),
        "applications-engineering-symbolic",
    );

    let session = crate::session::Session::new(&stack, &overlay, tr, defaults.clone());
    flow::populate(&download_view, session.clone(), &defaults);
    session
        .lang
        .text(&download_page, "title", TextKey::TabDownload);
    session.lang.text(&tools_page, "title", TextKey::Tools);
    crate::tools::populate(&tools_body, session.clone(), &defaults);
    let header_switcher = adw::ViewSwitcher::builder()
        .stack(&stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();

    let menu = gio::Menu::new();
    session.lang.bind(&menu, |menu, tr| {
        menu.remove_all();
        menu.append(Some(tr.get(TextKey::Preferences)), Some("win.preferences"));
        menu.append(Some(tr.get(TextKey::MenuAbout)), Some("win.about"));
    });

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .primary(true)
        .build();

    session
        .lang
        .text(&menu_button, "tooltip-text", TextKey::Menu);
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

    crate::setup::offer(&window, tr);
    session.guard_close(&window);
    let preferences = gio::SimpleAction::new("preferences", None);
    let weak = window.downgrade();
    let manager = session.clone();
    preferences.connect_activate(move |_, _| {
        if let Some(win) = weak.upgrade() {
            crate::preferences::show(&win, manager.clone())
        }
    });
    window.add_action(&preferences);
    app.set_accels_for_action("win.preferences", &["<Control>comma"]);
    let about_action = gio::SimpleAction::new("about", None);
    let window_weak = window.downgrade();
    about_action.connect_activate(move |_, _| {
        if let Some(win) = window_weak.upgrade() {
            show_about_dialog(&win, session.lang.current());
        }
    });
    window.add_action(&about_action);

    window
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
