//! GTK-side queue driver. Only owned job data and cancellation cross threads.
use crate::flow::{self, Job, Outcome};
use crate::language::{Feedback, Language, Message, size};
use gtk4::{self as gtk, gio, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{
    AppConfig, DownloadMode, TaskStatus, TextKey as K, Translator,
    engine::Cancellation,
    queue::{Id, Queue, State},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

#[derive(Clone)]
struct Row {
    container: gtk::Box,
    status: Feedback,
    action_key: Rc<Cell<K>>,
    progress: gtk::ProgressBar,
    action: gtk::Button,
    open: gtk::Button,
    icon: gtk::Image,
    details: gtk::Expander,
    reason: Feedback,
    stats: gtk::Box,
    amount: gtk::Label,
    speed: gtk::Label,
    eta: Feedback,
    estimate: Rc<Cell<bool>>,
}
impl Row {
    fn phase(&self, tr: Translator, key: K) {
        let (icon, style) = match key {
            K::Pending => ("alarm-symbolic", "dim-label"),
            K::Saving | K::Working => ("folder-download-symbolic", "accent"),
            K::Processing => ("applications-engineering-symbolic", "accent"),
            K::Saved => ("object-select-symbolic", "success"),
            K::Failed => ("dialog-error-symbolic", "error"),
            _ => ("process-stop-symbolic", "warning"),
        };
        self.icon.set_icon_name(Some(icon));
        self.icon.set_css_classes(&[style]);
        self.status.label.set_css_classes(&[style, "heading"]);
        self.status.set(tr, Message::Key(key));
        self.progress
            .set_visible(matches!(key, K::Working | K::Saving | K::Processing));
        self.stats.set_visible(key == K::Saving);
        self.details.set_visible(key == K::Failed);
        self.open.set_visible(key == K::Saved);
    }

    fn set_action(&self, tr: Translator, key: K) {
        self.action_key.set(key);
        self.action.set_label(tr.get(key));
    }
}
pub struct Session {
    pub settings: RefCell<AppConfig>,
    pub lang: Language,
    pub browser: glib::WeakRef<adw::ComboRow>,
    queue: RefCell<Queue<Job>>,
    rows: RefCell<HashMap<Id, Row>>,
    list: gtk::Box,
    clear: gtk::Button,
    empty: adw::StatusPage,
    page: adw::ViewStackPage,
    overlay: glib::WeakRef<adw::ToastOverlay>,
    pub invalidate: RefCell<Option<Box<dyn Fn()>>>,
    probe: RefCell<Option<Cancellation>>,
    closing: Cell<bool>,
}
impl Session {
    pub fn new(
        stack: &adw::ViewStack,
        overlay: &adw::ToastOverlay,
        tr: Translator,
        c: AppConfig,
    ) -> Rc<Self> {
        let view = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let empty = adw::StatusPage::builder()
            .icon_name("view-list-symbolic")
            .vexpand(true)
            .build();
        view.append(&empty);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 12);
        list.set_margin_top(12);
        list.set_margin_bottom(12);
        list.set_margin_start(12);
        list.set_margin_end(12);
        let clamp = adw::Clamp::builder().child(&list).build();
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&clamp)
            .build();
        view.append(&scroll);
        empty
            .bind_property("visible", &scroll, "visible")
            .invert_boolean()
            .sync_create()
            .build();
        let clear = gtk::Button::builder()
            .halign(gtk::Align::Center)
            .margin_bottom(12)
            .visible(false)
            .build();
        view.append(&clear);
        let page = stack.add_titled_with_icon(
            &view,
            Some("queue"),
            tr.get(K::TabQueue),
            "view-list-symbolic",
        );
        let session = Rc::new(Self {
            lang: Language::new(tr),
            browser: Default::default(),
            queue: RefCell::new(Queue::new(c.max_concurrent_downloads)),
            settings: RefCell::new(c),
            rows: Default::default(),
            list,
            clear,
            empty,
            page,
            overlay: overlay.downgrade(),
            invalidate: Default::default(),
            probe: Default::default(),
            closing: Cell::new(false),
        });
        session.lang.text(&session.empty, "title", K::QueueTitle);
        session
            .lang
            .text(&session.empty, "description", K::QueueEmptyDescription);
        session.lang.text(&session.clear, "label", K::Clear);
        session.lang.text(&session.page, "title", K::TabQueue);
        let weak = Rc::downgrade(&session);
        session.clear.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade() {
                s.queue.borrow_mut().clear_finished();
                s.rows.borrow_mut().retain(|id, row| {
                    let keep = s.queue.borrow().state(*id).is_some();
                    if !keep {
                        s.list.remove(&row.container)
                    }
                    keep
                });
                s.refresh();
            }
        });
        session
    }
    pub fn sync_browser(&self) {
        if let Some(browser) = self.browser.upgrade() {
            let enabled = self.settings.borrow().cookies_file.is_none();
            if !enabled {
                browser.set_selected(0);
            }
            browser.set_sensitive(enabled);
        }
    }
    pub fn apply(self: &Rc<Self>, settings: AppConfig) {
        self.queue
            .borrow_mut()
            .set_limit(settings.max_concurrent_downloads);
        let old = self.settings.replace(settings);
        let changed = {
            let new = self.settings.borrow();
            old.proxy_url != new.proxy_url || old.cookies_file != new.cookies_file
        };
        if changed && let Some(reset) = self.invalidate.borrow().as_ref() {
            reset()
        }
        self.sync_browser();
        self.drive()
    }
    pub fn begin_probe(&self) -> Cancellation {
        let token = Cancellation::default();
        self.probe.replace(Some(token.clone()));
        token
    }
    pub fn cancel_probe(&self) {
        if let Some(token) = self.probe.borrow().as_ref() {
            token.cancel()
        }
    }
    pub fn end_probe(&self) {
        self.probe.replace(None);
        self.refresh()
    }
    fn toast(&self, text: &str) {
        if let Some(overlay) = self.overlay.upgrade() {
            overlay.add_toast(adw::Toast::new(text))
        }
    }
    pub fn submit(self: &Rc<Self>, job: Job) {
        let tr = self.lang.current();
        let (title, mode, metadata) = match &job {
            Job::Download(r, title, metadata) => (
                title.clone(),
                if r.mode == DownloadMode::AudioExtract {
                    K::AudioOnly
                } else {
                    K::Video
                },
                metadata.clone(),
            ),
            Job::Local {
                input,
                audio,
                output,
                ..
            } => (
                Some(
                    input
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ),
                if audio.is_some() {
                    K::Mux
                } else {
                    K::AudioExtractTitle
                },
                output
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_uppercase(),
            ),
            Job::Inspect(..) | Job::Probe(..) => unreachable!(),
        };
        let download = matches!(&job, Job::Download(..));
        let id = self.queue.borrow_mut().push(job);
        let container = gtk::Box::new(gtk::Orientation::Vertical, 8);
        container.add_css_class("card");
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.set_margin_top(12);
        header.set_margin_start(12);
        header.set_margin_end(12);
        let name = gtk::Label::builder()
            .xalign(0.)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .css_classes(["heading"])
            .build();
        self.lang.bind(&name, move |name, tr| {
            let title = title.as_deref().unwrap_or(tr.get(K::TabDownload));
            name.set_text(title);
            name.set_tooltip_text(Some(title));
        });
        header.append(&name);
        container.append(&header);
        let meta = gtk::Label::builder()
            .xalign(0.)
            .margin_start(12)
            .margin_end(12)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .build();
        self.lang.bind(&meta, move |label, tr| {
            label.set_text(&if metadata.is_empty() {
                tr.get(mode).to_owned()
            } else {
                format!("{} · {metadata}", tr.get(mode))
            })
        });
        if download {
            self.lang.text(&meta, "tooltip-text", K::Estimate);
        }
        container.append(&meta);
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        controls.set_margin_start(12);
        controls.set_margin_end(12);
        controls.set_margin_bottom(8);
        let icon = gtk::Image::new();
        controls.append(&icon);
        let status = gtk::Label::builder()
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .xalign(0.)
            .hexpand(true)
            .build();
        controls.append(&status);
        let open = gtk::Button::new();
        self.lang.text(&open, "label", K::Open);
        controls.append(&open);
        let action = gtk::Button::new();
        let action_key = Rc::new(Cell::new(K::Cancel));
        let key = action_key.clone();
        self.lang.bind(&action, move |action, tr| {
            action.set_label(tr.get(key.get()))
        });
        controls.append(&action);
        container.append(&controls);
        let details = gtk::Expander::builder()
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(12)
            .build();
        self.lang.text(&details, "label", K::Details);
        let reason = gtk::Label::builder()
            .xalign(0.)
            .selectable(true)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .build();
        details.set_child(Some(&reason));
        container.append(&details);
        let stats = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        stats.set_margin_start(12);
        stats.set_margin_end(12);
        let metric = |align| {
            let label = gtk::Label::builder()
                .xalign(align)
                .hexpand(true)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .css_classes(["numeric"])
                .build();
            stats.append(&label);
            label
        };
        let amount = metric(0.);
        let speed = metric(0.5);
        let eta = Feedback::new(&self.lang, metric(1.), Message::Eta(None));
        let estimate = Rc::new(Cell::new(false));
        let flag = estimate.clone();
        self.lang.bind(&amount, move |label, tr| {
            label.set_tooltip_text(flag.get().then(|| tr.get(K::Estimate)))
        });
        container.append(&stats);
        open.update_relation(&[gtk::accessible::Relation::DescribedBy(&[name.upcast_ref()])]);
        action.update_relation(&[gtk::accessible::Relation::DescribedBy(&[
            name.upcast_ref(),
            status.upcast_ref(),
        ])]);
        let progress = gtk::ProgressBar::new();
        progress.update_relation(&[gtk::accessible::Relation::LabelledBy(&[name.upcast_ref()])]);
        container.append(&progress);
        let weak = Rc::downgrade(self);
        action.connect_clicked(move |_| {
            if let Some(s) = weak.upgrade()
                && s.queue.borrow().state(id) != Some(State::Saved)
            {
                s.toggle(id)
            }
        });
        self.list.prepend(&container);
        let row = Row {
            container,
            action_key,
            status: Feedback::new(&self.lang, status, Message::Key(K::Pending)),
            progress,
            action,
            open,
            icon,
            details,
            reason: Feedback::new(&self.lang, reason, Message::Literal(String::new())),
            stats,
            amount,
            speed,
            eta,
            estimate,
        };
        row.phase(tr, K::Pending);
        self.rows.borrow_mut().insert(id, row);
        if let Some(overlay) = self.overlay.upgrade() {
            overlay.add_toast(
                adw::Toast::builder()
                    .title(tr.get(K::Added))
                    .timeout(1)
                    .build(),
            );
        }
        self.drive()
    }
    fn toggle(self: &Rc<Self>, id: Id) {
        let row = self.rows.borrow()[&id].clone();
        let tr = self.lang.current();
        let mut queue = self.queue.borrow_mut();
        if queue.retry(id) {
            row.phase(tr, K::Pending);
            row.set_action(tr, K::Cancel);
            row.progress.set_fraction(0.);
            row.details.set_expanded(false);
            self.list
                .reorder_child_after(&row.container, gtk::Widget::NONE);
        } else {
            queue.cancel(id);
            match queue.state(id) {
                Some(State::Stopping) => {
                    row.phase(tr, K::Stopping);
                    row.action.set_sensitive(false)
                }
                Some(State::Cancelled) => {
                    row.phase(tr, K::Stopped);
                    row.set_action(tr, K::Retry)
                }
                _ => {}
            }
        }
        drop(queue);
        self.drive()
    }
    fn drive(self: &Rc<Self>) {
        loop {
            let next = self.queue.borrow_mut().start_next();
            let Some((id, job, token)) = next else { break };
            let row = self.rows.borrow()[&id].clone();
            let tr = self.lang.current();
            row.phase(tr, K::Working);
            let session = self.clone();
            glib::spawn_future_local(async move {
                let result = flow::run(job, token, |p| {
                    if !row.action.is_sensitive() {
                        return;
                    }
                    let tr = session.lang.current();
                    let phase = if p.status == TaskStatus::Downloading {
                        K::Saving
                    } else {
                        K::Processing
                    };
                    row.phase(tr, phase);
                    if phase == K::Saving {
                        row.amount.set_text(&format!(
                            "{} / {}",
                            size(Some(p.downloaded_bytes)),
                            size(p.total_bytes)
                        ));
                        row.estimate.set(p.estimated);
                        row.amount
                            .set_tooltip_text(p.estimated.then(|| tr.get(K::Estimate)));
                        row.speed.set_text(
                            &p.speed_bytes_per_sec
                                .map_or_else(|| "—".into(), |v| format!("{}/s", size(Some(v)))),
                        );
                        row.eta.set(tr, Message::Eta(p.eta_secs));
                    }
                    if let Some(f) = p.normalized_fraction() {
                        row.progress.set_fraction(f);
                    } else {
                        row.progress.pulse()
                    }
                    row.status.set(tr, Message::Progress(phase, p));
                })
                .await;
                let tr = session.lang.current();
                session.queue.borrow_mut().complete(id, result.is_ok());
                row.action.set_sensitive(true);
                match result {
                    Ok(Outcome::Saved(path)) => {
                        row.progress.set_fraction(1.);
                        row.phase(tr, K::Saved);
                        let file = gio::File::for_path(&path);
                        let weak = Rc::downgrade(&session);
                        row.open.connect_clicked(move |button| {
                            let parent = button.root().and_downcast::<gtk::Window>();
                            let weak = weak.clone();
                            gtk::FileLauncher::new(Some(&file)).launch(
                                parent.as_ref(),
                                gio::Cancellable::NONE,
                                move |r| {
                                    if r.is_err()
                                        && let Some(s) = weak.upgrade()
                                    {
                                        s.toast(s.lang.current().get(K::OpenError))
                                    }
                                },
                            );
                        });
                        row.set_action(tr, K::Reveal);
                        let weak = Rc::downgrade(&session);
                        row.action.connect_clicked(move |button| {
                            let parent = button.root().and_downcast::<gtk::Window>();
                            let weak = weak.clone();
                            gtk::FileLauncher::new(Some(&gio::File::for_path(&path)))
                                .open_containing_folder(
                                    parent.as_ref(),
                                    gio::Cancellable::NONE,
                                    move |r| {
                                        if r.is_err()
                                            && let Some(s) = weak.upgrade()
                                        {
                                            s.toast(s.lang.current().get(K::RevealError))
                                        }
                                    },
                                );
                        });
                    }
                    Err(e) => {
                        if session.queue.borrow().state(id) == Some(State::Cancelled) {
                            row.phase(tr, K::Stopped)
                        } else {
                            row.phase(tr, K::Failed);
                            row.reason.set(tr, Message::Details(e));
                            row.details.set_expanded(true);
                        }
                        row.set_action(tr, K::Retry);
                    }
                    _ => unreachable!(),
                }
                session.drive();
            });
        }
        self.refresh()
    }
    fn busy(&self) -> bool {
        self.probe.borrow().is_some() || self.queue.borrow().unfinished() > 0
    }
    fn refresh(&self) {
        let count = self.queue.borrow().unfinished();
        self.page.set_badge_number(count as u32);
        self.empty.set_visible(self.rows.borrow().is_empty());
        self.clear.set_visible(self.rows.borrow().len() > count);
        if self.closing.get()
            && !self.busy()
            && let Some(window) = self
                .overlay
                .upgrade()
                .and_then(|o| o.root())
                .and_downcast::<gtk::Window>()
        {
            window.close()
        }
    }
    pub fn guard_close(self: &Rc<Self>, window: &adw::ApplicationWindow) {
        let s = self.clone();
        window.connect_close_request(move |window| {
            let tr = s.lang.current();
            if !s.busy() {
                return glib::Propagation::Proceed;
            }
            if !s.closing.get() {
                let dialog =
                    adw::AlertDialog::new(Some(tr.get(K::QuitTitle)), Some(tr.get(K::QuitBody)));
                dialog.add_response("keep", tr.get(K::Keep));
                dialog.add_response("quit", tr.get(K::Quit));
                dialog.set_close_response("keep");
                dialog.set_default_response(Some("keep"));
                dialog.set_response_appearance("quit", adw::ResponseAppearance::Destructive);
                let session = s.clone();
                let weak = window.downgrade();
                dialog.connect_response(Some("quit"), move |_, _| {
                    session.closing.set(true);
                    if let Some(w) = weak.upgrade() {
                        w.set_sensitive(false)
                    }
                    session.queue.borrow_mut().cancel_all();
                    session.cancel_probe();
                    session.refresh();
                });
                dialog.present(Some(window));
            }
            glib::Propagation::Stop
        });
    }
}
