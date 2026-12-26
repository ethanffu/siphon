//! Pluggable async engine abstractions for media downloading and post-processing.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use crate::domain::{AppConfig, AudioFormat, DownloadProgress, DownloadRequest, MediaItem};
use crate::error::{Result, SiphonError};

/// Boxed `Send` future alias used to keep engine traits dyn-compatible without proc-macro crates.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Callback invoked with progress updates during a download task.
pub type ProgressCallback = Box<dyn Fn(DownloadProgress) + Send + Sync>;

/// Abstraction over a remote media probing and downloading backend (e.g. `yt-dlp`).
pub trait DownloadEngine: Send + Sync {
    /// Human-readable backend identifier (e.g. `"yt-dlp"`).
    fn name(&self) -> &'static str;

    /// Fetches metadata and available format streams for a media URL without downloading it.
    fn probe<'a>(&'a self, url: &'a str, config: &'a AppConfig)
    -> BoxFuture<'a, Result<MediaItem>>;

    /// Downloads media according to `request`, reporting progress via `on_progress`
    /// and returning the final output file path.
    fn download<'a>(
        &'a self,
        request: &'a DownloadRequest,
        on_progress: ProgressCallback,
    ) -> BoxFuture<'a, Result<PathBuf>>;
}

/// Abstraction over a local media processing backend (e.g. `ffmpeg` / `ffprobe`).
pub trait MediaProcessor: Send + Sync {
    /// Human-readable backend identifier (e.g. `"ffmpeg"`).
    fn name(&self) -> &'static str;

    /// Extracts or transcodes the audio track from `input` into `output` using `format`.
    fn extract_audio<'a>(
        &'a self,
        input: &'a Path,
        output: &'a Path,
        format: AudioFormat,
    ) -> BoxFuture<'a, Result<PathBuf>>;

    /// Muxes separate video and audio stream files into a single container at `output`.
    fn mux_streams<'a>(
        &'a self,
        video_input: &'a Path,
        audio_input: &'a Path,
        output: &'a Path,
    ) -> BoxFuture<'a, Result<PathBuf>>;
}

/// `yt-dlp`-backed [`DownloadEngine`] handle.
///
/// Full subprocess probing, progress parsing, YouTube/Bilibili DASH handling,
/// cookie authentication, and proxy forwarding will be implemented in Milestone 2.
#[derive(Debug, Clone)]
pub struct YtDlpEngine {
    binary_path: PathBuf,
    ffmpeg_path: Option<PathBuf>,
}

impl YtDlpEngine {
    /// Creates a new `yt-dlp` engine using resolved binary paths.
    #[must_use]
    pub fn new(binary_path: PathBuf, ffmpeg_path: Option<PathBuf>) -> Self {
        Self {
            binary_path,
            ffmpeg_path,
        }
    }

    /// Returns the resolved `yt-dlp` executable path.
    #[must_use]
    pub fn binary_path(&self) -> &Path {
        &self.binary_path
    }

    /// Returns the optional resolved `ffmpeg` executable path passed via `--ffmpeg-location`.
    #[must_use]
    pub fn ffmpeg_path(&self) -> Option<&Path> {
        self.ffmpeg_path.as_deref()
    }
}

impl DownloadEngine for YtDlpEngine {
    fn name(&self) -> &'static str {
        "yt-dlp"
    }

    fn probe<'a>(
        &'a self,
        _url: &'a str,
        _config: &'a AppConfig,
    ) -> BoxFuture<'a, Result<MediaItem>> {
        Box::pin(async {
            Err(SiphonError::NotImplemented(
                "YtDlpEngine::probe (planned for M2)",
            ))
        })
    }

    fn download<'a>(
        &'a self,
        _request: &'a DownloadRequest,
        _on_progress: ProgressCallback,
    ) -> BoxFuture<'a, Result<PathBuf>> {
        Box::pin(async {
            Err(SiphonError::NotImplemented(
                "YtDlpEngine::download (planned for M2)",
            ))
        })
    }
}

/// `ffmpeg`-backed [`MediaProcessor`] handle.
///
/// Full audio extraction and stream muxing subprocess logic will be implemented in Milestone 2.
#[derive(Debug, Clone)]
pub struct FfmpegProcessor {
    ffmpeg_path: PathBuf,
    ffprobe_path: Option<PathBuf>,
}

impl FfmpegProcessor {
    /// Creates a new `ffmpeg` processor using resolved binary paths.
    #[must_use]
    pub fn new(ffmpeg_path: PathBuf, ffprobe_path: Option<PathBuf>) -> Self {
        Self {
            ffmpeg_path,
            ffprobe_path,
        }
    }

    /// Returns the resolved `ffmpeg` executable path.
    #[must_use]
    pub fn ffmpeg_path(&self) -> &Path {
        &self.ffmpeg_path
    }

    /// Returns the optional resolved `ffprobe` executable path.
    #[must_use]
    pub fn ffprobe_path(&self) -> Option<&Path> {
        self.ffprobe_path.as_deref()
    }
}

impl MediaProcessor for FfmpegProcessor {
    fn name(&self) -> &'static str {
        "ffmpeg"
    }

    fn extract_audio<'a>(
        &'a self,
        _input: &'a Path,
        _output: &'a Path,
        _format: AudioFormat,
    ) -> BoxFuture<'a, Result<PathBuf>> {
        Box::pin(async {
            Err(SiphonError::NotImplemented(
                "FfmpegProcessor::extract_audio (planned for M2)",
            ))
        })
    }

    fn mux_streams<'a>(
        &'a self,
        _video_input: &'a Path,
        _audio_input: &'a Path,
        _output: &'a Path,
    ) -> BoxFuture<'a, Result<PathBuf>> {
        Box::pin(async {
            Err(SiphonError::NotImplemented(
                "FfmpegProcessor::mux_streams (planned for M2)",
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_are_dyn_compatible() {
        let download_engine: Box<dyn DownloadEngine> =
            Box::new(YtDlpEngine::new(PathBuf::from("/usr/bin/yt-dlp"), None));
        assert_eq!(download_engine.name(), "yt-dlp");

        let media_processor: Box<dyn MediaProcessor> =
            Box::new(FfmpegProcessor::new(PathBuf::from("/usr/bin/ffmpeg"), None));
        assert_eq!(media_processor.name(), "ffmpeg");
    }
}
