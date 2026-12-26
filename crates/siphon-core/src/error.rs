//! Error types shared across Siphon core modules and engine implementations.

use std::path::PathBuf;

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
    #[error("invalid media URL: {url}")]
    InvalidUrl { url: String },

    /// A subprocess exited with a non-zero status code.
    #[error("{tool} failed with exit code {code:?}: {stderr}")]
    ProcessFailed {
        tool: &'static str,
        code: Option<i32>,
        stderr: String,
    },

    /// Parsing metadata or progress output from an external tool failed.
    #[error("failed to parse output from {tool}: {details}")]
    ParseError { tool: &'static str, details: String },

    /// Filesystem or process I/O error.
    #[error("I/O error at {path:?}: {source}")]
    Io {
        path: Option<PathBuf>,
        #[source]
        source: std::io::Error,
    },

    /// The task was cancelled by the user before completion.
    #[error("operation cancelled")]
    Cancelled,

    /// Placeholder error returned by scaffolded M1 engine stubs until M2 implements execution.
    #[error("not yet implemented: {0}")]
    NotImplemented(&'static str),
}
