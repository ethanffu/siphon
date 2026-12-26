//! Offer optional user-local tools only from the AppImage.
use gtk4::{gio, glib};
use libadwaita::{self as adw, prelude::*};
use siphon_core::{
    TextKey as K, Translator,
    deps::{self, ToolKind},
};
use std::{cell::Cell, env, path::PathBuf, rc::Rc};

fn missing() -> Vec<&'static str> {
    let report = deps::locate_all();
    [ToolKind::YtDlp, ToolKind::Ffmpeg, ToolKind::Ffprobe]
        .into_iter()
        // The AppImage first-run smoke test verifies the resolved paths after setup.
        .inspect(|kind| glib::g_debug!("siphon", "Discovery {:?}", report.get(*kind)))
        .filter(|kind| report.get(*kind).is_none())
        .map(|kind| kind.binary_name())
        .collect()
}

pub fn offer(window: &adw::ApplicationWindow, tr: Translator) {
    let Some(root) = env::var_os("APPDIR").map(PathBuf::from) else {
        return;
    };
    let helper = root.join("usr/lib/siphon/setup.py");
    if env::current_exe().ok() != Some(root.join("usr/bin/siphon")) || !helper.is_file() {
        return;
    }
    let window = window.clone();
    glib::spawn_future_local(async move {
        let mut retry = false;
        loop {
            let tools = missing();
            if tools.is_empty() || !window.is_visible() {
                break;
            }
            let body = format!(
                "{}\n\n{}",
                tools.join(", "),
                tr.get(if retry { K::SetupFailed } else { K::SetupBody })
            );
            let prompt = adw::AlertDialog::new(Some(tr.get(K::SetupTitle)), Some(&body));
            prompt.add_response("skip", tr.get(K::Cancel));
            prompt.add_response(
                "install",
                tr.get(if retry { K::Retry } else { K::SetupInstall }),
            );
            prompt.set_close_response("skip");
            prompt.set_default_response(Some("install"));
            prompt.set_response_appearance("install", adw::ResponseAppearance::Suggested);
            if prompt.choose_future(Some(&window)).await != "install" {
                break;
            }
            retry = true;
            let Some(bin) = deps::SearchEnv::from_process().user_bin_dir() else {
                continue;
            };
            let mut args = vec![
                "/usr/bin/python3".as_ref(),
                "-I".as_ref(),
                helper.as_os_str(),
                bin.as_os_str(),
            ];
            args.extend(tools.iter().map(std::ffi::OsStr::new));
            let Ok(child) = gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE) else {
                continue;
            };
            let progress = adw::AlertDialog::new(Some(tr.get(K::SetupProgress)), None);
            let spinner = gtk4::Spinner::new();
            spinner.start();
            progress.set_extra_child(Some(&spinner));
            progress.add_response("cancel", tr.get(K::Cancel));
            progress.set_close_response("cancel");
            let cancelled = Rc::new(Cell::new(false));
            let flag = cancelled.clone();
            let process = child.clone();
            progress.connect_response(None, move |_, _| {
                if process.identifier().is_some() {
                    flag.set(true);
                    process.send_signal(15);
                }
            });
            progress.present(Some(&window));
            let _ = child.wait_check_future().await;
            progress.force_close();

            if cancelled.get() {
                break;
            }
        }
    });
}
