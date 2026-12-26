//! GTK-side queue driver. Only owned job data and cancellation cross threads.
use crate::flow::{self, Job, Outcome};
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
    status: gtk::Label,
    progress: gtk::ProgressBar,
    action: gtk::Button,
}
pub struct Session {
    pub settings: RefCell<AppConfig>,
    tr: Translator,
    queue: RefCell<Queue<Job>>,
    rows: RefCell<HashMap<Id, Row>>,
    list: gtk::Box,
    clear: gtk::Button,
    empty: adw::StatusPage,
    page: adw::ViewStackPage,
    overlay: glib::WeakRef<adw::ToastOverlay>,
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
            .title(tr.get(K::QueueTitle))
            .description(tr.get(K::QueueEmptyDescription))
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
            .label(tr.get(K::Clear))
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
            tr,
            queue: RefCell::new(Queue::new(c.max_concurrent_downloads)),
            settings: RefCell::new(c),
            rows: Default::default(),
            list,
            clear,
            empty,
            page,
            overlay: overlay.downgrade(),
            probe: Default::default(),
            closing: Cell::new(false),
        });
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
    pub fn apply(self: &Rc<Self>, settings: AppConfig) {
        self.queue
            .borrow_mut()
            .set_limit(settings.max_concurrent_downloads);
        self.settings.replace(settings);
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
        let tr = self.tr;
        let title = match &job {
            Job::Download(r, title) => format!(
                "{} · {}",
                title.as_deref().unwrap_or(tr.get(K::TabDownload)),
                if r.mode == DownloadMode::Video {
                    tr.get(K::Video)
                } else {
                    r.audio_format.label()
                }
            ),
            Job::Local {
                input,
                audio,
                format,
                ..
            } => format!(
                "{} · {}",
                input.file_name().unwrap_or_default().to_string_lossy(),
                if audio.is_some() {
                    tr.get(K::Mux)
                } else {
                    format.label()
                }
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
            .label(format!("#{id} · {title}"))
            .tooltip_text(&title)
            .xalign(0.)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .css_classes(["heading"])
            .build();
        header.append(&name);
        let action = gtk::Button::with_label(tr.get(K::Cancel));
        header.append(&action);
        container.append(&header);
        let status = gtk::Label::builder()
            .label(tr.get(K::Pending))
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
                status,
                progress,
                action,
            },
        );
        self.toast(&format!("{} · #{id}", tr.get(K::Added)));
        self.drive()
    }
    fn toggle(self: &Rc<Self>, id: Id) {
        let row = self.rows.borrow()[&id].clone();
        let mut queue = self.queue.borrow_mut();
        if queue.retry(id) {
            row.status.set_text(self.tr.get(K::Pending));
            row.action.set_label(self.tr.get(K::Cancel));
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
                    row.status.set_text(self.tr.get(K::Stopping));
                    row.action.set_sensitive(false)
                }
                Some(State::Cancelled) => {
                    row.status.set_text(self.tr.get(K::Stopped));
                    row.action.set_label(self.tr.get(K::Retry))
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
            let tr = self.tr;
            row.status.set_text(tr.get(K::Working));
            let session = self.clone();
            glib::spawn_future_local(async move {
                let result = flow::run(job, token, |p| {
                    if !row.action.is_sensitive() {
                        return;
                    }
                    let phase = tr.get(if p.status == TaskStatus::Downloading {
                        K::Saving
                    } else {
                        K::Processing
                    });
                    if let Some(f) = p.normalized_fraction() {
                        row.progress.set_fraction(f);
                        row.status.set_text(&format!("{phase} {:.0}%", 100. * f));
                    } else {
                        row.status.set_text(phase);
                        row.progress.pulse()
                    }
                })
                .await;
                session.queue.borrow_mut().complete(id, result.is_ok());
                row.action.set_sensitive(true);
                match result {
                    Ok(Outcome::Saved(path)) => {
                        row.progress.set_fraction(1.);
                        row.status
                            .set_text(&format!("{} · {}", tr.get(K::Saved), path.display()));
                        row.action.set_label(tr.get(K::Reveal));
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
                                            s.toast(tr.get(K::RevealError))
                                        }
                                    },
                                );
                        });
                    }
                    Err(e) => {
                        let text = if session.queue.borrow().state(id) == Some(State::Cancelled) {
                            tr.get(K::Stopped).into()
                        } else {
                            format!("{} · {}", tr.get(K::Failed), flow::error(tr, e))
                        };
                        row.status.set_text(&text);
                        row.action.set_label(tr.get(K::Retry));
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
        let tr = self.tr;
        window.connect_close_request(move |window| {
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
