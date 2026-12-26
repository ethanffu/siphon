//! Core domain models for media metadata, download requests, task progress, and configuration.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::Locale;

/// Metadata about a probed remote media item (e.g. YouTube video or Bilibili BV/AV entry).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaItem {
    /// Platform-specific media identifier (e.g. YouTube video ID or Bilibili BV ID).
    pub id: String,
    /// Canonical or user-supplied URL of the media item.
    pub url: String,
    /// Display name supplied by the extractor.
    #[serde(default)]
    pub platform: Option<String>,
    /// Human-readable title.
    pub title: String,
    /// Channel, creator, or uploader name when available.
    pub uploader: Option<String>,
    /// Total duration in seconds when known.
    pub duration_secs: Option<u64>,
    /// Remote thumbnail URL when available.
    pub thumbnail_url: Option<String>,
    /// Available downloadable streams / format options.
    pub formats: Vec<FormatOption>,
}

/// A single downloadable stream or combined format reported by a [`crate::engine::DownloadEngine`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormatOption {
    /// Engine-specific format identifier (e.g. `yt-dlp` `format_id` such as `"137"` or `"30080"`).
    pub format_id: String,
    /// Container extension (e.g. `"mp4"`, `"webm"`, `"m4a"`).
    pub ext: String,
    /// Resolution string (e.g. `"1920x1080"` or `"audio only"`).
    pub resolution: Option<String>,
    /// Frame rate for video streams.
    pub fps: Option<f32>,
    /// Video codec identifier (e.g. `"av01"`, `"vp9"`, `"avc1"`), or `None` / `"none"`.
    pub vcodec: Option<String>,
    /// Audio codec identifier (e.g. `"opus"`, `"mp4a.40.2"`), or `None` / `"none"`.
    pub acodec: Option<String>,
    /// Approximate or exact stream size in bytes.
    pub filesize_bytes: Option<u64>,
    /// Optional platform note (e.g. `"1080p60"`, `"HDR"`).
    pub note: Option<String>,
}

impl FormatOption {
    /// Returns `true` when this stream carries video without audio (typical for DASH streams).
    #[must_use]
    pub fn is_video_only(&self) -> bool {
        self.has_video() && !self.has_audio()
    }

    /// Returns `true` when this stream carries audio without video.
    #[must_use]
    pub fn is_audio_only(&self) -> bool {
        !self.has_video() && self.has_audio()
    }

    /// Returns `true` if a non-`"none"` video codec is present.
    #[must_use]
    pub fn has_video(&self) -> bool {
        self.vcodec
            .as_deref()
            .is_some_and(|codec| !codec.is_empty() && !codec.eq_ignore_ascii_case("none"))
    }

    /// Returns `true` if a non-`"none"` audio codec is present.
    #[must_use]
    pub fn has_audio(&self) -> bool {
        self.acodec
            .as_deref()
            .is_some_and(|codec| !codec.is_empty() && !codec.eq_ignore_ascii_case("none"))
    }
}

/// High-level download workflow mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum DownloadMode {
    /// Download video (muxing separated video/audio streams when required).
    #[default]
    Video,
    /// Download and extract/transcode the audio track only.
    AudioExtract,
}

/// Supported target formats for audio extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AudioFormat {
    /// MPEG Layer-3 (widely compatible lossy audio).
    #[default]
    Mp3,
    /// Free Lossless Audio Codec.
    Flac,
    /// AAC audio inside an M4A container.
    M4a,
    /// Opus (high-efficiency modern lossy audio).
    Opus,
}

impl AudioFormat {
    /// File extension without leading dot.
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::M4a => "m4a",
            Self::Opus => "opus",
        }
    }

    /// Target encoder name for `ffmpeg` (`-c:a`).
    #[must_use]
    pub const fn ffmpeg_codec(self) -> &'static str {
        match self {
            Self::Mp3 => "libmp3lame",
            Self::Flac => "flac",
            Self::M4a => "aac",
            Self::Opus => "libopus",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::Flac => "FLAC",
            Self::M4a => "M4A (AAC)",
            Self::Opus => "Opus",
        }
    }
}

/// Lifecycle status of a queued or active download/extraction task.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TaskStatus {
    /// Task is queued and waiting for a worker slot.
    #[default]
    Pending,
    /// Resolving remote metadata and available formats.
    Probing,
    /// Actively downloading media streams.
    Downloading,
    /// Muxing streams or extracting/transcoding audio via `ffmpeg`.
    PostProcessing,
    /// Finished successfully.
    Completed,
    /// Terminated with an error message.
    Failed(String),
    /// Cancelled by the user.
    Cancelled,
}

impl TaskStatus {
    /// Returns `true` if the task is in a terminal state.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        matches!(self, Self::Completed | Self::Failed(_) | Self::Cancelled)
    }
}

/// Real-time progress snapshot emitted during probing, downloading, or post-processing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DownloadProgress {
    /// Current lifecycle state of the task.
    pub status: TaskStatus,
    /// Bytes downloaded so far.
    pub downloaded_bytes: u64,
    /// Expected total bytes when reported by the source.
    pub total_bytes: Option<u64>,
    /// The total includes at least one estimated stream size.
    #[serde(default)]
    pub estimated: bool,
    /// Instantaneous or smoothed throughput in bytes per second.
    pub speed_bytes_per_sec: Option<u64>,
    /// Estimated remaining time in seconds.
    pub eta_secs: Option<u64>,
    /// Normalized completion ratio in `[0.0, 1.0]` when determinable.
    pub fraction: Option<f64>,
    /// Optional status detail (e.g., current post-processing step).
    pub message: Option<String>,
}

impl DownloadProgress {
    /// Computes normalized completion progress in `[0.0, 1.0]`, preferring explicit `fraction`
    /// and falling back to `downloaded_bytes / total_bytes`.
    #[must_use]
    pub fn normalized_fraction(&self) -> Option<f64> {
        if let Some(fraction) = self.fraction {
            return Some(fraction.clamp(0.0, 1.0));
        }

        match self.total_bytes {
            Some(total) if total > 0 => {
                Some((self.downloaded_bytes as f64 / total as f64).clamp(0.0, 1.0))
            }
            _ => None,
        }
    }
}

/// Parameters for executing a download or audio extraction task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadRequest {
    /// Target media URL.
    pub url: String,
    /// Whether to download video or extract audio.
    pub mode: DownloadMode,
    /// Optional video format ID from the probe. Audio mode selects the best audio.
    pub format_selector: Option<String>,
    /// Target audio format when `mode == DownloadMode::AudioExtract`.
    pub audio_format: AudioFormat,
    /// Destination directory for the output file.
    pub output_dir: PathBuf,
    /// Optional proxy URL (`http://`, `https://`, `socks5://`).
    pub proxy_url: Option<String>,
    /// Optional browser profile name for `--cookies-from-browser` (e.g. `"firefox"`, `"chromium"`).
    pub cookies_from_browser: Option<String>,
    /// Optional Netscape `cookies.txt` file path for authenticated sites (e.g. Bilibili, YouTube).
    pub cookies_file: Option<PathBuf>,
}

/// Session configuration. Only preference fields are serialized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    /// Default directory where downloaded media files are saved.
    pub output_dir: PathBuf,
    /// Default download mode selected in the UI.
    pub default_mode: DownloadMode,
    /// Default target audio format for audio extraction.
    pub default_audio_format: AudioFormat,
    /// Maximum number of concurrent downloads in the queue.
    pub max_concurrent_downloads: usize,
    /// Optional HTTP/HTTPS/SOCKS5 proxy URL forwarded to `yt-dlp`.
    #[serde(skip)]
    pub proxy_url: Option<String>,
    /// Optional browser name used to load session cookies automatically.
    #[serde(skip)]
    pub cookies_from_browser: Option<String>,
    /// Optional explicit Netscape `cookies.txt` file path.
    #[serde(skip)]
    pub cookies_file: Option<PathBuf>,
    /// Optional manual UI locale override (`None` follows system locale).
    pub locale_override: Option<Locale>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            output_dir: default_downloads_dir(),
            default_mode: DownloadMode::Video,
            default_audio_format: AudioFormat::Mp3,
            max_concurrent_downloads: 3,
            proxy_url: None,
            cookies_from_browser: None,
            cookies_file: None,
            locale_override: None,
        }
    }
}

fn default_downloads_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_DOWNLOAD_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }

    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(home).join("Downloads");
    }

    PathBuf::from(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_option_stream_classification() {
        let video_only = FormatOption {
            format_id: "137".to_string(),
            ext: "mp4".to_string(),
            resolution: Some("1920x1080".to_string()),
            fps: Some(60.0),
            vcodec: Some("avc1.640028".to_string()),
            acodec: Some("none".to_string()),
            filesize_bytes: Some(120_000_000),
            note: Some("1080p60".to_string()),
        };
        assert!(video_only.is_video_only());
        assert!(!video_only.is_audio_only());

        let audio_only = FormatOption {
            format_id: "251".to_string(),
            ext: "webm".to_string(),
            resolution: None,
            fps: None,
            vcodec: Some("none".to_string()),
            acodec: Some("opus".to_string()),
            filesize_bytes: Some(4_500_000),
            note: None,
        };
        assert!(audio_only.is_audio_only());
        assert!(!audio_only.is_video_only());
    }

    #[test]
    fn audio_format_metadata_is_consistent() {
        assert_eq!(AudioFormat::Mp3.extension(), "mp3");
        assert_eq!(AudioFormat::Flac.extension(), "flac");
        assert_eq!(AudioFormat::M4a.extension(), "m4a");
        assert_eq!(AudioFormat::Opus.extension(), "opus");
        assert_eq!(AudioFormat::Opus.ffmpeg_codec(), "libopus");
    }

    #[test]
    fn download_progress_fraction_calculation_clamps_bounds() {
        let half = DownloadProgress {
            status: TaskStatus::Downloading,
            downloaded_bytes: 50,
            total_bytes: Some(100),
            ..DownloadProgress::default()
        };
        assert_eq!(half.normalized_fraction(), Some(0.5));

        let overflow = DownloadProgress {
            fraction: Some(1.4),
            ..DownloadProgress::default()
        };
        assert_eq!(overflow.normalized_fraction(), Some(1.0));
    }

    #[test]
    fn task_status_terminal_states() {
        assert!(!TaskStatus::Pending.is_terminal());
        assert!(!TaskStatus::Probing.is_terminal());
        assert!(!TaskStatus::Downloading.is_terminal());
        assert!(!TaskStatus::PostProcessing.is_terminal());
        assert!(TaskStatus::Completed.is_terminal());
        assert!(TaskStatus::Failed("network error".to_string()).is_terminal());
        assert!(TaskStatus::Cancelled.is_terminal());
    }
}
