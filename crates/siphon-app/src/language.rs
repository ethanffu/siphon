//! Window-local translations. Bindings never own their target widgets.
use gtk4::{glib, prelude::*};
use siphon_core::{SiphonError, TextKey as K, Translator};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

type Update = Rc<dyn Fn(Translator)>;
pub struct Language {
    current: Cell<Translator>,
    updates: Rc<RefCell<BTreeMap<usize, Update>>>,
    next: Cell<usize>,
}
impl Language {
    pub fn new(tr: Translator) -> Self {
        Self {
            current: Cell::new(tr),
            updates: Default::default(),
            next: Default::default(),
        }
    }
    pub fn current(&self) -> Translator {
        self.current.get()
    }
    pub fn switch(&self, tr: Translator) {
        if self.current.replace(tr).locale() != tr.locale() {
            // GTK signals can dispose widgets while the translations are applied.
            let updates: Vec<_> = self.updates.borrow().values().cloned().collect();
            for update in updates {
                update(tr);
            }
        }
    }
    pub fn bind<T: IsA<glib::Object>>(
        &self,
        target: &T,
        render: impl Fn(&T, Translator) + 'static,
    ) {
        render(target, self.current());
        let weak = target.downgrade();
        let id = self.next.get();
        self.next.set(id + 1);
        self.updates.borrow_mut().insert(
            id,
            Rc::new(move |tr| {
                if let Some(target) = weak.upgrade() {
                    render(&target, tr);
                }
            }),
        );
        // Release captured data as soon as a queue row or dialog is destroyed.
        let updates = Rc::downgrade(&self.updates);
        target.add_weak_ref_notify_local(move || {
            if let Some(updates) = updates.upgrade() {
                updates.borrow_mut().remove(&id);
            }
        });
    }
    pub fn text(&self, target: &impl IsA<glib::Object>, property: &'static str, key: K) {
        self.bind(target, move |w, tr| w.set_property(property, tr.get(key)));
    }
}

pub enum Message {
    Key(K),
    Progress(K, siphon_core::DownloadProgress),
    Saved(std::path::PathBuf),
    Error(SiphonError),
    Failed(SiphonError),
    Literal(String),
}
impl Message {
    fn render(&self, tr: Translator) -> String {
        match self {
            Self::Key(k) => tr.get(*k).into(),
            Self::Progress(k, p) => {
                let percent = p.normalized_fraction().map_or_else(
                    || "—".into(),
                    |f| {
                        format!(
                            "{}{}%",
                            if p.estimated { "≈" } else { "" },
                            (100. * f).floor() as u32
                        )
                    },
                );
                let stage = tr.get(*k);
                if *k != K::Saving {
                    return format!("{stage}  {percent}");
                }
                let total = size(p.total_bytes, p.estimated);
                let done = size(Some(p.downloaded_bytes), false);
                let speed = p
                    .speed_bytes_per_sec
                    .map_or_else(|| "—".into(), |n| format!("{}/s", size(Some(n), false)));
                format!(
                    "{stage}  {percent}\n{done} / {total}\n{speed}  ·  {} {}",
                    tr.get(K::Eta),
                    duration(p.eta_secs)
                )
            }
            Self::Saved(path) => format!("{} · {}", tr.get(K::Saved), path.display()),
            Self::Error(e) => crate::flow::error(tr, e),
            Self::Failed(e) => format!("{} · {}", tr.get(K::Failed), crate::flow::error(tr, e)),
            Self::Literal(s) => s.clone(),
        }
    }
}

/// Keep the underlying message so completed jobs and probe feedback can be translated again.
#[derive(Clone)]
pub struct Feedback {
    pub label: gtk4::Label,
    message: Rc<RefCell<Message>>,
}
impl Feedback {
    pub fn new(lang: &Language, label: gtk4::Label, initial: Message) -> Self {
        let message = Rc::new(RefCell::new(initial));
        let weak = Rc::downgrade(&message);
        lang.bind(&label, move |label, tr| {
            if let Some(msg) = weak.upgrade() {
                label.set_text(&msg.borrow().render(tr))
            }
        });
        Self { label, message }
    }
    pub fn set(&self, tr: Translator, msg: Message) {
        self.label.set_text(&msg.render(tr));
        self.message.replace(msg);
    }
}

pub fn size(bytes: Option<u64>, estimate: bool) -> String {
    let Some(n) = bytes else { return "—".into() };
    let prefix = if estimate { "≈" } else { "" };
    if n < 1024 {
        return format!("{prefix}{n} B");
    }
    let mut v = n as f64;
    for unit in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        v /= 1024.;
        if v < 1024. {
            return format!("{prefix}{v:.1} {unit}");
        }
    }
    unreachable!()
}
pub fn duration(seconds: Option<u64>) -> String {
    match seconds {
        None => "—".into(),
        Some(s) if s >= 3600 => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
        Some(s) => format!("{}:{:02}", s / 60, s % 60),
    }
}

#[test]
fn localized_transfer() {
    use siphon_core::{DownloadProgress, Locale};
    let msg = Message::Progress(
        K::Saving,
        DownloadProgress {
            downloaded_bytes: 1024,
            total_bytes: Some(2048),
            estimated: true,
            ..Default::default()
        },
    );
    assert!(
        msg.render(Translator::new(Locale::En))
            .contains("≈50%\n1.0 KiB / ≈2.0 KiB\n—  ·  ETA —")
    );
    assert!(
        msg.render(Translator::new(Locale::ZhCn))
            .contains("剩余时间 —")
    );
    assert_eq!(duration(Some(3661)), "1:01:01");
}
