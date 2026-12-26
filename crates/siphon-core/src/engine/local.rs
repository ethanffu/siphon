use super::{process::*, *};
use crate::{SiphonError, TaskStatus, TextKey as K};
use serde_json::Value;
use std::fs;
use tokio::process::Command;

#[derive(Debug)]
pub struct Track {
    pub codec: String,
    pub language: String,
    pub channels: u64,
}
#[derive(Debug)]
pub struct MediaInfo {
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
impl MediaInfo {
    fn parse(json: &str) -> Result<Self> {
        let v: Value = serde_json::from_str(json).map_err(|_| invalid(K::BadMedia))?;
        let streams = v["streams"]
            .as_array()
            .ok_or_else(|| invalid(K::BadMedia))?;
        let mut info = Self {
            audio: vec![],
            duration: v["format"]["duration"]
                .as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|n| n.is_finite() && *n > 0.),
        };
        for s in streams {
            if s["codec_type"].as_str() != Some("audio") {
                continue;
            }
            info.audio.push(Track {
                codec: s["codec_name"].as_str().unwrap_or("unknown").to_owned(),
                language: s["tags"]["language"]
                    .as_str()
                    .unwrap_or("und")
                    .chars()
                    .filter(char::is_ascii_alphanumeric)
                    .take(12)
                    .collect(),
                channels: s["channels"].as_u64().unwrap_or_default(),
            });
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
}
impl FfmpegProcessor {
    pub async fn inspect(&self, path: &Path) -> Result<MediaInfo> {
        let probe = self
            .ffprobe_path
            .as_ref()
            .ok_or(SiphonError::MissingDependency { tool: "ffprobe" })?;
        let mut cmd = Command::new(probe);
        const ENTRIES: &str =
            "stream=codec_name,codec_type,channels:stream_tags=language:format=duration";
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

/// The requested audio encoder for extraction, or a specific track on the input.
pub enum LocalOperation {
    Extract(AudioFormat),
    ExtractTrack(AudioFormat, usize),
}

impl FfmpegProcessor {
    /// Process local media while reporting progress from FFmpeg.
    pub async fn process(
        &self,
        input: &Path,
        operation: LocalOperation,
        output: &Path,
        report: ProgressCallback,
    ) -> Result<PathBuf> {
        let (format, index) = match operation {
            LocalOperation::Extract(format) => (format, 0),
            LocalOperation::ExtractTrack(format, index) => (format, index),
        };
        let ext = output
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        if ext != format.extension() {
            return Err(SiphonError::InvalidInput(K::OutputExtension));
        }
        self.cancel.check()?;
        match output.symlink_metadata() {
            Ok(_) => return Err(SiphonError::AlreadyExists),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        let input = readable(input, K::ChooseMedia)?;
        let media = self.inspect(&input).await?;
        let duration = media.duration;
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
        media.check_track(index)?;
        cmd.args([
            "-map",
            &format!("0:a:{index}"),
            "-vn",
            "-c:a",
            format.ffmpeg_codec(),
            "-map_chapters",
            "-1",
        ])
        .arg(&file);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_audio_tracks_and_rejects_unknown_codecs() {
        let info = MediaInfo::parse(
            r#"{"streams":[{"codec_type":"video","codec_name":"h264"},{"codec_type":"audio","codec_name":"flac","channels":2},{"codec_type":"audio","codec_name":"unknown"}]}"#,
        )
        .unwrap();
        assert_eq!(info.audio.len(), 2);
        assert_eq!(info.audio[0].codec, "flac");
        assert!(info.check_track(0).is_ok());
        assert!(info.check_track(1).is_err());
        assert!(info.check_track(2).is_err());
        let movie = MediaInfo::parse(r#"{"streams":[{"codec_type":"video","codec_name":"h264"}]}"#)
            .unwrap();
        assert!(movie.audio.is_empty());
        assert!(matches!(
            movie.check_track(0),
            Err(SiphonError::InvalidInput(K::NoAudio))
        ));
    }
}
