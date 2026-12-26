//! Core domain models, engine abstractions, external binary discovery,
//! and bilingual localization for Siphon.

pub mod deps;
pub mod domain;
pub mod engine;
pub mod error;
pub mod i18n;

pub use domain::{
    AppConfig, AudioFormat, DownloadMode, DownloadProgress, DownloadRequest, FormatOption,
    MediaItem, TaskStatus,
};
pub use engine::{BoxFuture, DownloadEngine, FfmpegProcessor, MediaProcessor, YtDlpEngine};
pub use error::{Result, SiphonError};
pub use i18n::{Locale, TextKey, Translator, tr};
pub mod config;
pub mod queue;
