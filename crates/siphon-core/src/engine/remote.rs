use super::{process::*, *};
use crate::TextKey;
use crate::{DownloadMode, FormatOption, SiphonError, TaskStatus};
use serde_json::Value;
use tokio::process::Command;

const TOOL: &str = "yt-dlp";
const PROGRESS: &str = "download:bytes %(progress.downloaded_bytes)s %(progress.total_bytes,progress.total_bytes_estimate)s %(progress.speed)s %(progress.eta)s";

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
        title: field(&v, "title").ok_or_else(invalid)?,
        uploader: field(&v, "uploader").or_else(|| field(&v, "channel")),
        duration_secs: v["duration"].as_f64().map(|n| n as u64),
        thumbnail_url: field(&v, "thumbnail"),
        formats,
    })
}

fn progress(line: &str) -> Option<DownloadProgress> {
    if line == "processing" {
        return Some(DownloadProgress {
            status: TaskStatus::PostProcessing,
            ..Default::default()
        });
    }
    let mut fields = line.strip_prefix("bytes ")?.split_whitespace();
    let mut number = || fields.next()?.parse::<f64>().ok().map(|v| v as u64);
    Some(DownloadProgress {
        status: TaskStatus::Downloading,
        downloaded_bytes: number()?,
        total_bytes: number(),
        speed_bytes_per_sec: number(),
        eta_secs: number(),
        ..Default::default()
    })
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

fn selector(r: &DownloadRequest) -> Result<String> {
    if r.mode == DownloadMode::AudioExtract {
        return Ok("ba/b".into());
    }
    let Some(id) = &r.format_selector else {
        return Ok("bv+ba/b".into());
    };
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err(SiphonError::InvalidInput(TextKey::ChooseQuality));
    }
    Ok(format!(
        "{id}[vcodec!=none][acodec=none]+ba/{id}[vcodec!=none][acodec!=none]"
    ))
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
                "--progress-template",
                "postprocess:processing",
                "--print",
                "after_move:result %(filepath)j",
                "-o",
                "%(title).120B [%(id).50B].%(ext)s",
                "-f",
                &selector(r)?,
            ]);
            if r.mode == DownloadMode::AudioExtract {
                cmd.args(["-x", "--audio-format", r.audio_format.extension()]);
            } else {
                cmd.args(["--merge-output-format", "mkv"]);
            }
            cmd.args(["--", &r.url]);
            let mut output = None;
            run(TOOL, &mut cmd, &self.cancel, |s| {
                if let Some(p) = progress(s) {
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
        let p = progress("bytes 50 100 10.2 5").unwrap();
        assert_eq!(p.normalized_fraction(), Some(0.5));
        assert_eq!(p.speed_bytes_per_sec, Some(10));
        assert_eq!(progress("bytes 20 NA 0 NA").unwrap().total_bytes, None);
        assert!(progress("bytes NA").is_none());
        assert_eq!(
            progress("processing").unwrap().status,
            TaskStatus::PostProcessing
        );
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
}
