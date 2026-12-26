//! Error types shared across Siphon core modules and engine implementations.

use std::path::PathBuf;

use crate::{Locale, TextKey, tr};
use thiserror::Error;

/// Convenience result alias for Siphon core operations.
pub type Result<T> = std::result::Result<T, SiphonError>;

/// Structured error type for download, media processing, and configuration failures.
#[derive(Debug, Error)]
pub enum SiphonError {
    /// A required external tool (`yt-dlp`, `ffmpeg`, or `ffprobe`) could not be located.
    #[error("required external tool not found: {tool}")]
    MissingDependency { tool: &'static str },

    /// The supplied URL is empty or syntactically unsupported.
    #[error("Enter a valid HTTP or HTTPS media URL")]
    InvalidUrl,

    /// A subprocess exited with a non-zero status code.
    #[error("{tool} failed with exit code {code:?}: {}",tr(Locale::En, *.hint))]
    ProcessFailed {
        tool: &'static str,
        code: Option<i32>,
        hint: TextKey,
    },

    /// Parsing metadata or progress output from an external tool failed.
    #[error("failed to parse output from {tool}: {}",tr(Locale::En, *.details))]
    ParseError {
        tool: &'static str,
        details: TextKey,
    },

    /// Filesystem or process I/O error.
    #[error("I/O error: {source}")]
    Io {
        path: Option<PathBuf>,
        #[source]
        source: std::io::Error,
    },

    /// The task was cancelled by the user before completion.
    #[error("operation cancelled")]
    Cancelled,

    #[error("{}",tr(Locale::En, *.0))]
    InvalidInput(TextKey),
    #[error("Destination already exists. Choose another name or directory.")]
    AlreadyExists,
}
impl From<std::io::Error> for SiphonError {
    fn from(source: std::io::Error) -> Self {
        if source.kind() == std::io::ErrorKind::AlreadyExists {
            Self::AlreadyExists
        } else {
            Self::Io { path: None, source }
        }
    }
}
