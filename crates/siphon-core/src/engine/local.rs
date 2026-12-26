use super::{process::*, *};
use crate::{SiphonError, TaskStatus, TextKey as K};
use serde_json::Value;
use std::{fs, os::unix::fs::MetadataExt};
use tokio::process::Command;

#[derive(Debug)]
pub struct Track {
    pub codec: String,
    pub language: String,
    pub channels: u64,
}
#[derive(Debug)]
pub struct MediaInfo {
    pub video: Option<String>,
    pub audio: Vec<Track>,
    pub duration: Option<f64>,
}
fn invalid(k: K) -> SiphonError {
    SiphonError::InvalidInput(k)
}
pub fn readable(path: &Path, key: K) -> Result<PathBuf> {
    let check = |e: std::io::Error| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            invalid(K::Denied)
        } else {
            invalid(key)
        }
    };
    let path = path.canonicalize().map_err(check)?;
    if !path.is_file() {
        return Err(invalid(key));
    }
    fs::File::open(&path).map_err(check)?;
    Ok(path)
}
pub fn distinct(first: &Path, second: &Path) -> Result<()> {
    let a = first.metadata()?;
    let b = second.metadata()?;
    if a.dev() == b.dev() && a.ino() == b.ino() {
        return Err(invalid(K::Same));
    }
    Ok(())
}
impl MediaInfo {
    fn parse(json: &str) -> Result<Self> {
        let v: Value = serde_json::from_str(json).map_err(|_| invalid(K::BadMedia))?;
        let streams = v["streams"]
            .as_array()
            .ok_or_else(|| invalid(K::BadMedia))?;
        let mut info = Self {
            video: None,
            audio: vec![],
            duration: v["format"]["duration"]
                .as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|n| n.is_finite() && *n > 0.),
        };
        for s in streams {
            let codec = s["codec_name"].as_str().unwrap_or("unknown").to_owned();
            match s["codec_type"].as_str() {
                Some("video") if info.video.is_none() && s["disposition"]["attached_pic"] != 1 => {
                    info.video = Some(codec)
                }
                Some("audio") => info.audio.push(Track {
                    codec,
                    language: s["tags"]["language"]
                        .as_str()
                        .unwrap_or("und")
                        .chars()
                        .filter(char::is_ascii_alphanumeric)
                        .take(12)
                        .collect(),
                    channels: s["channels"].as_u64().unwrap_or_default(),
                }),
                _ => {}
            }
        }
        Ok(info)
    }
    pub fn check_track(&self, index: usize) -> Result<()> {
        let track = self.audio.get(index).ok_or_else(|| invalid(K::NoAudio))?;
        if track.codec == "unknown" {
            return Err(invalid(K::BadCodec));
        }
        Ok(())
    }
    pub fn check_merge(&self, audio: &Self, mp4: bool) -> Result<()> {
        let video = self.video.as_deref().ok_or_else(|| invalid(K::NoVideo))?;
        audio.check_track(0)?;
        if matches!(video, "unknown" | "rawvideo") {
            return Err(invalid(K::BadCodec));
        }
        if mp4
            && (!matches!(video, "h264" | "hevc" | "av1" | "mpeg4")
                || !matches!(audio.audio[0].codec.as_str(), "aac" | "alac" | "mp3"))
        {
            return Err(invalid(K::BadMp4));
        }
        Ok(())
    }
    pub fn mismatch(&self, other: &Self) -> bool {
        self.duration
            .zip(other.duration)
            .is_some_and(|(a, b)| (a - b).abs() > 2.0_f64.max(0.01 * a.max(b)))
    }
}
impl FfmpegProcessor {
    pub async fn inspect(&self, path: &Path) -> Result<MediaInfo> {
        let probe = self
            .ffprobe_path
            .as_ref()
            .ok_or(SiphonError::MissingDependency { tool: "ffprobe" })?;
        let mut cmd = Command::new(probe);
        const ENTRIES: &str = concat!(
            "stream=codec_name,codec_type,channels:stream_tags=language:",
            "stream_disposition=attached_pic:format=duration"
        );
        cmd.args([
            "-v",
            "error",
            "-show_entries",
            ENTRIES,
            "-of",
            "json",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(path.canonicalize()?);
        let mut json = String::new();
        run("ffprobe", &mut cmd, &self.cancel, |line| {
            json.push_str(line)
        })
        .await?;
        MediaInfo::parse(&json)
    }
}

/// The secondary input for muxing or the requested audio encoder for extraction.
pub enum LocalOperation<'a> {
    Extract(AudioFormat),
    ExtractTrack(AudioFormat, usize),
    Mux(&'a Path),
}

impl FfmpegProcessor {
    /// Process local media while reporting progress from FFmpeg.
    pub async fn process(
        &self,
        input: &Path,
        operation: LocalOperation<'_>,
        output: &Path,
        report: ProgressCallback,
    ) -> Result<PathBuf> {
        let ext = output
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        let matches_operation = match operation {
            LocalOperation::Mux(_) => matches!(ext, "mp4" | "mkv"),
            LocalOperation::ExtractTrack(format, _) | LocalOperation::Extract(format) => {
                ext == format.extension()
            }
        };
        if !matches_operation {
            return Err(SiphonError::InvalidInput(K::OutputExtension));
        }
        self.cancel.check()?;
        match output.symlink_metadata() {
            Ok(_) => return Err(SiphonError::AlreadyExists),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let input = readable(
            input,
            if matches!(operation, LocalOperation::Mux(_)) {
                K::NeedVideo
            } else {
                K::ChooseMedia
            },
        )?;
        let media = self.inspect(&input).await?;
        let mut duration = media.duration;
        let parent = std::path::absolute(output)?;
        let folder = parent.parent().ok_or_else(|| invalid(K::FolderRequired))?;
        if !folder.is_dir() {
            return Err(invalid(K::InvalidFolder));
        }
        let tmp = stage(folder)?;
        let file = tmp.path().join(format!("media.{ext}"));
        let mut cmd = Command::new(&self.ffmpeg_path);
        cmd.args([
            "-nostdin",
            "-n",
            "-v",
            "error",
            "-progress",
            "pipe:1",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(&input);
        match operation {
            LocalOperation::Mux(path) => {
                let path = readable(path, K::NeedAudio)?;
                distinct(&input, &path)?;
                let audio = self.inspect(&path).await?;
                media.check_merge(&audio, ext == "mp4")?;
                duration = duration.zip(audio.duration).map(|(a, b)| a.max(b));
                cmd.args(["-protocol_whitelist", "file", "-i"])
                    .arg(path)
                    .args(["-map", "0:V:0", "-map", "1:a:0", "-c", "copy"]);
            }
            LocalOperation::Extract(format) | LocalOperation::ExtractTrack(format, _) => {
                let index = if let LocalOperation::ExtractTrack(_, index) = operation {
                    index
                } else {
                    0
                };
                media.check_track(index)?;
                cmd.args([
                    "-map",
                    &format!("0:a:{index}"),
                    "-vn",
                    "-c:a",
                    format.ffmpeg_codec(),
                ]);
            }
        }
        cmd.args(["-map_chapters", "-1"]).arg(&file);
        run("ffmpeg", &mut cmd, &self.cancel, |s| {
            if let Some(us) = s
                .strip_prefix("out_time_us=")
                .and_then(|s| s.parse::<f64>().ok())
            {
                report(DownloadProgress {
                    status: TaskStatus::PostProcessing,
                    fraction: duration.map(|d| (us / 1e6 / d).clamp(0., 1.)),
                    ..Default::default()
                });
            }
        })
        .await?;
        publish(&file, output.into(), &self.cancel)
    }
}
impl MediaProcessor for FfmpegProcessor {
    fn name(&self) -> &'static str {
        "ffmpeg"
    }
    fn extract_audio<'a>(
        &'a self,
        input: &'a Path,
        output: &'a Path,
        format: AudioFormat,
    ) -> BoxFuture<'a, Result<PathBuf>> {
        Box::pin(self.process(
            input,
            LocalOperation::Extract(format),
            output,
            Box::new(|_| {}),
        ))
    }
    fn mux_streams<'a>(
        &'a self,
        video: &'a Path,
        audio: &'a Path,
        output: &'a Path,
    ) -> BoxFuture<'a, Result<PathBuf>> {
        Box::pin(self.process(video, LocalOperation::Mux(audio), output, Box::new(|_| {})))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_cover_art_or_unsupported_stream_copy() {
        let info=MediaInfo::parse(r#"{"streams":[{"codec_type":"video","codec_name":"mjpeg","disposition":{"attached_pic":1}},{"codec_type":"audio","codec_name":"flac"}]}"#).unwrap();
        assert!(info.video.is_none());
        assert!(info.check_track(1).is_err());
        let movie = MediaInfo::parse(r#"{"streams":[{"codec_type":"video","codec_name":"h264"}]}"#)
            .unwrap();
        assert!(movie.check_merge(&info, false).is_ok());
        assert!(matches!(
            movie.check_merge(&info, true),
            Err(SiphonError::InvalidInput(K::BadMp4))
        ));
    }
    #[test]
    fn duration_tolerance() {
        let mut info = MediaInfo {
            video: None,
            audio: vec![],
            duration: Some(1000.),
        };
        let other = MediaInfo {
            video: None,
            audio: vec![],
            duration: Some(991.),
        };
        assert!(!info.mismatch(&other));
        info.duration = Some(1010.);
        assert!(info.mismatch(&other));
        info.duration = None;
        assert!(!info.mismatch(&other));
    }
}
