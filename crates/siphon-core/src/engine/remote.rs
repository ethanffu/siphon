use super::{process::*, *};
use crate::TextKey;
use crate::{DownloadMode, FormatOption, SiphonError, TaskStatus};
use serde_json::Value;
use tokio::process::Command;

const TOOL: &str = "yt-dlp";
const PROGRESS: &str = "download:bytes %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.speed)s %(progress.eta)s %(progress.total_bytes_estimate)s %(info.format_id)s";

fn metadata(raw: &str, url: &str) -> Result<MediaItem> {
    let invalid = || SiphonError::ParseError {
        tool: TOOL,
        details: TextKey::Unreadable,
    };
    let v: Value = serde_json::from_str(raw).map_err(|_| invalid())?;
    if v.get("entries").is_some() {
        return Err(invalid());
    }
    let field = |obj: &Value, key: &str| obj[key].as_str().map(str::to_owned);
    let formats = v["formats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            if f["has_drm"] == true || f["ext"] == "mhtml" {
                return None;
            }
            Some(FormatOption {
                format_id: field(f, "format_id")?,
                ext: field(f, "ext")?,
                resolution: field(f, "resolution")
                    .or_else(|| Some(format!("{}p", f["height"].as_u64()?))),
                fps: f["fps"].as_f64().map(|n| n as f32),
                vcodec: field(f, "vcodec"),
                acodec: field(f, "acodec"),
                filesize_bytes: f["filesize"]
                    .as_u64()
                    .or_else(|| f["filesize_approx"].as_u64()),
                note: field(f, "format_note"),
            })
        })
        .collect();
    Ok(MediaItem {
        id: field(&v, "id").ok_or_else(invalid)?,
        url: url.into(),
        platform: field(&v, "extractor_key").or_else(|| field(&v, "webpage_url_domain")),
        title: field(&v, "title").ok_or_else(invalid)?,
        uploader: field(&v, "uploader").or_else(|| field(&v, "channel")),
        duration_secs: v["duration"].as_f64().map(|n| n as u64),
        thumbnail_url: field(&v, "thumbnail"),
        formats,
    })
}

// yt-dlp restarts its byte counter for each stream. Read the selected pair
// immediately before download, even when the user skipped analysis.
const STREAMS: &str = "before_dl:streams %(requested_formats.0.filesize)s %(requested_formats.0.filesize_approx)s %(requested_formats.1.filesize)s %(requested_formats.1.filesize_approx)s %(requested_formats.1.format_id)s";

#[derive(Default)]
struct Transfer {
    audio_id: Option<String>,
    video: Option<(u64, bool)>,
    audio: Option<(u64, bool)>,
    video_bytes: u64,
    last: DownloadProgress,
}

impl Transfer {
    fn progress(&mut self, line: &str) -> Option<DownloadProgress> {
        if line == "processing" {
            return Some(DownloadProgress {
                status: TaskStatus::PostProcessing,
                speed_bytes_per_sec: None,
                eta_secs: None,
                ..self.last.clone()
            });
        }
        let mut fields = line.split_whitespace();
        let kind = fields.next()?;
        let mut number = || {
            fields
                .next()?
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite() && *n >= 0.)
                .map(|n| n as u64)
        };
        if kind == "streams" {
            let mut size = || match (number(), number()) {
                (Some(n), _) => Some((n, false)),
                (_, Some(n)) => Some((n, true)),
                _ => None,
            };
            self.video = size();
            self.audio = size();
            self.audio_id = fields.next().filter(|id| *id != "NA").map(str::to_owned);
            return None;
        }
        if kind != "bytes" {
            return None;
        }
        let bytes = number()?;
        let exact = number();
        let speed = number().filter(|n| *n > 0);
        let mut eta = number();
        let approx = number();
        let mut total = exact;
        let mut estimated = false;
        let mut downloaded = bytes;
        if let Some(audio_id) = &self.audio_id {
            if fields.next() == Some(audio_id) {
                downloaded = self.video_bytes.saturating_add(bytes);
                let size = exact.or(approx).or(self.audio.map(|v| v.0));
                estimated =
                    exact.is_none() && (approx.is_some() || self.audio.is_some_and(|v| v.1));
                total = size.and_then(|n| self.video_bytes.checked_add(n));
            } else {
                self.video_bytes = bytes;
                let size = exact.or(approx).or(self.video.map(|v| v.0));
                total = size
                    .zip(self.audio)
                    .and_then(|(n, (a, _))| n.checked_add(a));
                estimated = self.audio.is_some_and(|v| v.1)
                    || (exact.is_none() && (approx.is_some() || self.video.is_some_and(|v| v.1)));
                eta = total
                    .zip(speed)
                    .map(|(n, s)| n.saturating_sub(bytes).div_ceil(s));
            }
        } else if exact.is_none() {
            total = approx;
            estimated = approx.is_some();
        }
        self.last = DownloadProgress {
            status: TaskStatus::Downloading,
            downloaded_bytes: downloaded,
            total_bytes: total.filter(|n| *n >= downloaded && *n > 0),
            estimated,
            speed_bytes_per_sec: speed,
            eta_secs: eta,
            ..Default::default()
        };
        Some(self.last.clone())
    }
}

fn valid_url(value: &str, proxy: bool) -> bool {
    !value.chars().any(char::is_whitespace)
        && url::Url::parse(value).is_ok_and(|u| {
            u.host().is_some()
                && (matches!(u.scheme(), "http" | "https") || proxy && u.scheme() == "socks5")
        })
}

impl YtDlpEngine {
    fn command(
        &self,
        url: &str,
        dir: &Path,
        proxy: Option<&str>,
        browser: Option<&str>,
        cookies: Option<&Path>,
    ) -> Result<Command> {
        if !valid_url(url, false) {
            return Err(SiphonError::InvalidUrl);
        }
        let mut cmd = Command::new(std::path::absolute(&self.binary_path)?);
        cmd.current_dir(dir).args([
            "--ignore-config",
            "--no-playlist",
            "--playlist-items",
            "1",
            "--no-overwrites",
            "--no-cache-dir",
        ]);
        if let Some(path) = &self.ffmpeg_path {
            cmd.arg("--ffmpeg-location").arg(std::path::absolute(path)?);
        }
        if let Some(p) = proxy {
            if !valid_url(p, true) {
                return Err(SiphonError::InvalidInput(TextKey::ProxyScheme));
            }
            cmd.arg("--proxy").arg(p);
        }
        if let Some(b) = browser {
            if cookies.is_some()
                || !matches!(b, "firefox" | "chromium" | "chrome" | "brave" | "edge")
            {
                return Err(SiphonError::InvalidInput(TextKey::OneCookieSource));
            }
            cmd.arg("--cookies-from-browser").arg(b);
        }
        if let Some(path) = cookies {
            if !path.is_file() {
                return Err(SiphonError::InvalidInput(TextKey::MissingCookies));
            }
            // yt-dlp writes its jar on exit. Never change the user's original.
            std::fs::copy(path, dir.join("cookies.txt"))?;
            cmd.args(["--cookies", "cookies.txt"]);
        }
        Ok(cmd)
    }
}

/// Best available video + best audio, merging separate streams, with combined fallback.
/// Audio prefers the best audio-only stream but falls back to the best combined stream,
/// which yt-dlp extracts without re-encoding through `--audio-format best`.
fn selector(mode: DownloadMode) -> &'static str {
    match mode {
        DownloadMode::Video => "bv*+ba/b",
        DownloadMode::AudioExtract => "ba/b",
    }
}

fn download_args(r: &DownloadRequest) -> Vec<&'static str> {
    let mut args = vec!["-f", selector(r.mode)];
    if r.mode == DownloadMode::AudioExtract {
        args.extend(["-x", "--audio-format", "best"]);
    } else {
        args.extend(["--merge-output-format", "mkv"]);
    }
    args
}

impl DownloadEngine for YtDlpEngine {
    fn name(&self) -> &'static str {
        TOOL
    }
    fn probe<'a>(&'a self, url: &'a str, c: &'a AppConfig) -> BoxFuture<'a, Result<MediaItem>> {
        Box::pin(async move {
            let tmp = stage(&std::env::temp_dir())?;
            let mut cmd = self.command(
                url,
                tmp.path(),
                c.proxy_url.as_deref(),
                c.cookies_from_browser.as_deref(),
                c.cookies_file.as_deref(),
            )?;
            cmd.args(["--dump-single-json", "--", url]);
            let mut raw = String::new();
            run(TOOL, &mut cmd, &self.cancel, |s| raw.push_str(s)).await?;
            metadata(&raw, url)
        })
    }
    fn download<'a>(
        &'a self,
        r: &'a DownloadRequest,
        report: ProgressCallback,
    ) -> BoxFuture<'a, Result<PathBuf>> {
        Box::pin(async move {
            if self.ffmpeg_path.is_none() {
                return Err(SiphonError::MissingDependency { tool: "ffmpeg" });
            }
            let tmp = stage(&r.output_dir)?;
            let mut cmd = self.command(
                &r.url,
                tmp.path(),
                r.proxy_url.as_deref(),
                r.cookies_from_browser.as_deref(),
                r.cookies_file.as_deref(),
            )?;
            cmd.args([
                "--no-simulate",
                "--newline",
                "--progress",
                "--progress-template",
                PROGRESS,
                "--print",
                STREAMS,
                "--progress-template",
                "postprocess:processing",
                "--print",
                "after_move:result %(filepath)j",
                "-o",
                "%(title).120B [%(id).50B].%(ext)s",
            ]);
            cmd.args(download_args(r));
            cmd.args(["--", &r.url]);
            let mut transfer = Transfer::default();
            let mut output = None;
            run(TOOL, &mut cmd, &self.cancel, |s| {
                if let Some(p) = transfer.progress(s) {
                    report(p);
                }
                if let Some(path) = s.strip_prefix("result ") {
                    output = serde_json::from_str::<PathBuf>(path).ok();
                }
            })
            .await?;
            let path = output
                .filter(|p| p.is_absolute() && p.parent() == Some(tmp.path()))
                .ok_or(SiphonError::ParseError {
                    tool: TOOL,
                    details: TextKey::UnexpectedPath,
                })?;
            let target = r.output_dir.join(path.file_name().unwrap());
            let file = publish(&path, target, &self.cancel)?;
            report(DownloadProgress {
                status: TaskStatus::Completed,
                fraction: Some(1.),
                ..Default::default()
            });
            Ok(file)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const URL: &str = "https://example.invalid/watch?v=example&list=1";

    #[test]
    fn parses_single_items() {
        let yt = metadata(include_str!("../../tests/fixtures/youtube.json"), URL).unwrap();
        assert_eq!(yt.duration_secs, Some(42));
        assert_eq!(yt.uploader.as_deref(), Some("Artist"));
        assert_eq!(yt.formats.len(), 3);
        assert!(yt.formats[0].is_audio_only());
        assert!(yt.formats[1].is_video_only());
        assert_eq!(yt.formats[1].filesize_bytes, Some(1234));
        assert!(yt.formats[2].has_video() && yt.formats[2].has_audio());
        let bv = metadata(include_str!("../../tests/fixtures/bilibili.json"), URL).unwrap();
        assert_eq!(bv.formats[1].note.as_deref(), Some("1080P高码率"));
        for bad in ["invalid", "{}", r#"{"id":"x","title":"x","entries":[]}"#] {
            assert!(metadata(bad, URL).is_err());
        }
    }

    #[test]
    fn parses_progress_with_unknown_totals() {
        let p = Transfer::default().progress("bytes 50 100 10.2 5").unwrap();
        assert_eq!(p.normalized_fraction(), Some(0.5));
        assert_eq!(p.speed_bytes_per_sec, Some(10));
        assert_eq!(
            Transfer::default()
                .progress("bytes 20 NA 0 NA")
                .unwrap()
                .total_bytes,
            None
        );
        assert!(Transfer::default().progress("bytes NA").is_none());
        assert_eq!(
            Transfer::default().progress("processing").unwrap().status,
            TaskStatus::PostProcessing
        );
    }

    #[test]
    fn split_streams_share_one_counter() {
        let mut t = Transfer::default();
        t.progress("streams 100 NA NA 20 a");
        let p = t.progress("bytes 100 100 10 0 NA v").unwrap();
        assert_eq!(
            (p.total_bytes, p.eta_secs, p.estimated),
            (Some(120), Some(2), true)
        );
        assert!(p.normalized_fraction().unwrap() < 1.);
        let p = t.progress("bytes 5 21 10 2 NA a").unwrap();
        assert_eq!(
            (p.downloaded_bytes, p.total_bytes, p.estimated),
            (105, Some(121), false)
        );
        assert_eq!(t.progress("processing").unwrap().downloaded_bytes, 105);
        t.progress("streams NA NA NA NA a");
        let p = t.progress("bytes 100 100 10 0 NA v").unwrap();
        assert_eq!((p.total_bytes, p.eta_secs), (None, None));
    }

    #[test]
    fn options_are_explicit() {
        let engine = YtDlpEngine::new("/bin/false".into(), Some("/path with spaces/ffmpeg".into()));
        let dir = tempfile::tempdir().unwrap();
        let build = |url: &str, p: Option<&str>, b: Option<&str>| {
            engine.command(url, dir.path(), p, b, None)
        };
        let default = build(URL, None, None).unwrap();
        let args: Vec<_> = default
            .as_std()
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect();
        assert!(args.contains(&"--ignore-config"));
        assert!(args.contains(&"/path with spaces/ffmpeg"));
        assert!(
            !args
                .iter()
                .any(|s| s.contains("cookies") || s.contains("proxy"))
        );
        let opted = build(URL, Some("socks5://localhost:1080"), Some("firefox")).unwrap();
        let args: Vec<_> = opted
            .as_std()
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect();
        assert!(args.ends_with(&[
            "--proxy",
            "socks5://localhost:1080",
            "--cookies-from-browser",
            "firefox"
        ]));
        assert!(build("--exec", None, None).is_err());
        assert!(build(URL, Some("file:///tmp"), None).is_err());
        assert!(build(URL, None, Some("invalid")).is_err());
    }

    #[test]
    fn selectors_always_pick_best_streams() {
        let request = |mode| DownloadRequest {
            url: URL.into(),
            mode,
            output_dir: PathBuf::from("/tmp"),
            proxy_url: None,
            cookies_from_browser: None,
            cookies_file: None,
        };
        assert_eq!(selector(DownloadMode::Video), "bv*+ba/b");
        assert_eq!(selector(DownloadMode::AudioExtract), "ba/b");
        assert_eq!(
            download_args(&request(DownloadMode::Video)),
            ["-f", "bv*+ba/b", "--merge-output-format", "mkv"]
        );
        let audio = download_args(&request(DownloadMode::AudioExtract));
        assert_eq!(audio, ["-f", "ba/b", "-x", "--audio-format", "best"]);
        assert!(!audio.iter().any(|arg| matches!(
            *arg,
            "mp3" | "flac" | "m4a" | "opus" | "libmp3lame" | "libopus"
        )));
    }
}
