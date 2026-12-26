//! GTK-side queue driver. Only owned job data and cancellation cross threads.
use crate::flow::{self, Job, Outcome};
use crate::language::{Feedback, Language, Message};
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
}
impl Row {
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
        let (title, audio_format, mode) = match &job {
            Job::Download(r, title) => (
                title.clone(),
                (r.mode == DownloadMode::AudioExtract).then_some(r.audio_format),
                K::Video,
            ),
            Job::Local {
                input,
                audio,
                format,
                ..
            } => (
                Some(
                    input
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ),
                audio.is_none().then_some(*format),
                K::Mux,
            ),
            Job::Probe(..) => unreachable!(),
        };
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
            let title = format!(
                "{} · {}",
                title.as_deref().unwrap_or(tr.get(K::TabDownload)),
                audio_format.map_or(tr.get(mode), |f| f.label())
            );
            name.set_text(&format!("#{id} · {title}"));
            name.set_tooltip_text(Some(&title));
        });
        header.append(&name);
        let action = gtk::Button::new();
        let action_key = Rc::new(Cell::new(K::Cancel));
        let key = action_key.clone();
        self.lang.bind(&action, move |action, tr| {
            action.set_label(tr.get(key.get()))
        });
        header.append(&action);
        container.append(&header);
        let status = gtk::Label::builder()
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .selectable(true)
            .margin_start(12)
            .margin_end(12)
            .xalign(0.)
            .build();
        action.update_relation(&[gtk::accessible::Relation::DescribedBy(&[
            name.upcast_ref(),
            status.upcast_ref(),
        ])]);
        container.append(&status);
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
        self.list.append(&container);
        self.rows.borrow_mut().insert(
            id,
            Row {
                container,
                action_key,
                status: Feedback::new(&self.lang, status, Message::Key(K::Pending)),
                progress,
                action,
            },
        );
        self.toast(&format!("{} · #{id}", tr.get(K::Added)));
        self.drive()
    }
    fn toggle(self: &Rc<Self>, id: Id) {
        let row = self.rows.borrow()[&id].clone();
        let tr = self.lang.current();
        let mut queue = self.queue.borrow_mut();
        if queue.retry(id) {
            row.status.set(tr, Message::Key(K::Pending));
            row.set_action(tr, K::Cancel);
            row.progress.set_fraction(0.);
            if let Some(last) = self.list.last_child()
                && last != row.container
            {
                self.list.reorder_child_after(&row.container, Some(&last));
            }
        } else {
            queue.cancel(id);
            match queue.state(id) {
                Some(State::Stopping) => {
                    row.status.set(tr, Message::Key(K::Stopping));
                    row.action.set_sensitive(false)
                }
                Some(State::Cancelled) => {
                    row.status.set(tr, Message::Key(K::Stopped));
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
            row.status.set(tr, Message::Key(K::Working));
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
                        row.status.set(tr, Message::Saved(path.clone()));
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
                        let text = if session.queue.borrow().state(id) == Some(State::Cancelled) {
                            Message::Key(K::Stopped)
                        } else {
                            Message::Failed(e)
                        };
                        row.status.set(tr, text);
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
