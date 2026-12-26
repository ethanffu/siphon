//! Analysis feedback. Thumbnail requests are bounded and never receive cookies.
use crate::language::duration;
use crate::metadata::join;
use gtk4::{self as gtk, gdk, glib, prelude::*};
use siphon_core::MediaItem;
use std::time::Duration;

fn info_line(item: &MediaItem) -> String {
    let platform = match item.platform.as_deref().unwrap_or("—") {
        "Youtube" => "YouTube",
        "BiliBili" => "Bilibili",
        s => s,
    };
    join([
        item.uploader.as_deref().unwrap_or("—").to_owned(),
        platform.to_owned(),
        duration(item.duration_secs),
    ])
}

fn thumbnail(url: &str, proxy: Option<&str>) -> Option<image::RgbaImage> {
    let url = url
        .strip_prefix("http://")
        .map(|s| format!("https://{s}"))
        .unwrap_or_else(|| url.to_owned());
    let mut config = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(6)));
    if let Some(p) = proxy {
        config = config.proxy(Some(ureq::Proxy::new(p).ok()?))
    }
    let agent: ureq::Agent = config.build().into();
    let data = agent
        .get(&url)
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    Some(reader.decode().ok()?.thumbnail(240, 135).into_rgba8())
}

#[derive(Clone)]
pub struct Preview {
    pub stack: gtk::Stack,
    picture: gtk::Stack,
    title: gtk::Label,
    info: gtk::Label,
}
impl Preview {
    pub fn new(summary: &gtk::Label) -> Self {
        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(200)
            .visible(false)
            .vhomogeneous(false)
            .margin_top(12)
            .build();
        let line = || gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let bars = line();
        bars.add_tick_callback(|bars, clock| {
            if bars.settings().is_gtk_enable_animations() {
                bars.set_opacity(0.72 + 0.26 * (clock.frame_time() as f64 / 240000.).sin());
            } else {
                bars.set_opacity(1.)
            }
            glib::ControlFlow::Continue
        });
        let block = |width, height| {
            gtk::Box::builder()
                .width_request(width)
                .height_request(height)
                .css_classes(["card"])
                .opacity(0.9)
                .build()
        };
        bars.append(&block(96, 64));
        let lines = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .valign(gtk::Align::Center)
            .spacing(9)
            .hexpand(true)
            .build();
        lines.append(&block(80, 15));
        lines.append(&block(50, 10));
        let last = block(110, 10);
        last.set_halign(gtk::Align::Start);
        lines.append(&last);
        bars.append(&lines);
        stack.add_named(&bars, Some("loading"));
        let content = line();
        let picture = gtk::Stack::builder()
            .width_request(96)
            .height_request(64)
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Start)
            .transition_type(gtk::StackTransitionType::Crossfade)
            .css_classes(["card"])
            .overflow(gtk::Overflow::Hidden)
            .build();
        picture.add_named(
            &gtk::Image::from_icon_name("video-x-generic-symbolic"),
            Some("fallback"),
        );
        content.append(&picture);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let label = |css| {
            gtk::Label::builder()
                .xalign(0.)
                .hexpand(true)
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .css_classes([css])
                .build()
        };
        let title = label("title-3");
        let info = label("body");
        text.append(&title);
        text.append(&info);
        text.append(summary);
        content.append(&text);
        stack.add_named(&content, Some("result"));
        Self {
            stack,
            picture,
            title,
            info,
        }
    }
    pub fn loading(&self) {
        self.stack.set_visible_child_name("loading");
        self.stack.set_visible(true);
        self.picture.set_visible_child_name("fallback");
        if let Some(old) = self.picture.child_by_name("image") {
            self.picture.remove(&old)
        }
    }
    pub fn show(&self, item: &MediaItem, proxy: Option<String>) {
        self.title.set_text(&item.title);
        self.info.set_text(&info_line(item));
        self.stack.set_visible_child_name("result");
        let Some(url) = item.thumbnail_url.clone() else {
            return;
        };
        // Each result owns a fresh image. Late responses cannot change a newer preview.
        let view = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Cover)
            .build();
        self.picture.add_named(&view, Some("image"));
        let weak = view.downgrade();
        glib::spawn_future_local(async move {
            let Ok(Some(img)) =
                gtk::gio::spawn_blocking(move || thumbnail(&url, proxy.as_deref())).await
            else {
                return;
            };
            let Some(view) = weak.upgrade() else { return };
            let (w, h) = img.dimensions();
            let texture = gdk::MemoryTexture::new(
                w as i32,
                h as i32,
                gdk::MemoryFormat::R8g8b8a8,
                &glib::Bytes::from_owned(img.into_raw()),
                4 * w as usize,
            );
            view.set_paintable(Some(&texture));
            if let Some(stack) = view.parent().and_downcast::<gtk::Stack>() {
                stack.set_visible_child(&view)
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_info_uses_single_space_separator() {
        let item = MediaItem {
            id: "x".into(),
            url: String::new(),
            title: "City lights".into(),
            platform: Some("Youtube".into()),
            uploader: Some("Studio".into()),
            duration_secs: Some(756),
            thumbnail_url: None,
            formats: vec![],
        };
        assert_eq!(info_line(&item), "Studio · YouTube · 12:36");
        assert!(!info_line(&item).contains("  ·  "));
    }
}
