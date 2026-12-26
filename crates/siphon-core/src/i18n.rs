//! Bilingual (`en_US` / `zh_CN`) localization with system-locale auto-detection.
//!
//! Translations are compiled statically into the binary so portable AppImage builds
//! work reliably without external `.mo` search paths.

use std::env;

use serde::{Deserialize, Serialize};

/// Supported UI locales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Locale {
    /// English (`en_US`).
    #[default]
    En,
    /// Simplified Chinese (`zh_CN`).
    ZhCn,
}

impl Locale {
    /// Canonical POSIX/BCP-style locale identifier.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "en_US",
            Self::ZhCn => "zh_CN",
        }
    }

    /// Detects the active UI locale from the current process environment
    /// following POSIX precedence: `LC_ALL` -> `LC_MESSAGES` -> `LANG`.
    #[must_use]
    pub fn detect() -> Self {
        let lc_all = env::var("LC_ALL").ok();
        let lc_messages = env::var("LC_MESSAGES").ok();
        let lang = env::var("LANG").ok();
        Self::detect_from_env(lc_all.as_deref(), lc_messages.as_deref(), lang.as_deref())
    }

    /// Detects the UI locale from explicit environment variable values.
    #[must_use]
    pub fn detect_from_env(
        lc_all: Option<&str>,
        lc_messages: Option<&str>,
        lang: Option<&str>,
    ) -> Self {
        for raw in [lc_all, lc_messages, lang].into_iter().flatten() {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(locale) = Self::parse(trimmed) {
                return locale;
            }
        }

        Self::En
    }

    /// Parses a POSIX locale string (e.g. `"zh_CN.UTF-8"`, `"zh-Hans"`, `"en_US.UTF-8"`, `"C"`).
    #[must_use]
    pub fn parse(tag: &str) -> Option<Self> {
        let cleaned = tag
            .trim()
            .split(['.', '@'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();

        if cleaned.is_empty() {
            return None;
        }

        if cleaned == "c"
            || cleaned == "posix"
            || cleaned == "en"
            || cleaned.starts_with("en_")
            || cleaned.starts_with("en-")
        {
            return Some(Self::En);
        }

        if cleaned == "zh" || cleaned.starts_with("zh_") || cleaned.starts_with("zh-") {
            return Some(Self::ZhCn);
        }

        None
    }
}

/// Compile-time-checked translation keys shared across the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextKey {
    AppName,
    AppSummary,
    TabDownload,
    TabAudioExtract,
    TabQueue,
    MenuAbout,
    DownloadTitle,
    DownloadDescription,
    UrlEntryTitle,
    UrlEntryPlaceholder,
    DownloadActionLabel,
    DownloadActionPlaceholderHint,
    DependenciesGroupTitle,
    DependenciesGroupDescription,
    DependencyFoundAppImage,
    DependencyFoundUserManaged,
    DependencyFoundSystemPath,
    DependencyMissing,
    AudioExtractTitle,
    AudioExtractDescription,
    AudioFormatsGroupTitle,
    QueueTitle,
    QueueEmptyDescription,
    AboutComments,
    AboutLicenseNote,
}

impl TextKey {
    /// Returns every defined translation key (useful for completeness tests).
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::AppName,
            Self::AppSummary,
            Self::TabDownload,
            Self::TabAudioExtract,
            Self::TabQueue,
            Self::MenuAbout,
            Self::DownloadTitle,
            Self::DownloadDescription,
            Self::UrlEntryTitle,
            Self::UrlEntryPlaceholder,
            Self::DownloadActionLabel,
            Self::DownloadActionPlaceholderHint,
            Self::DependenciesGroupTitle,
            Self::DependenciesGroupDescription,
            Self::DependencyFoundAppImage,
            Self::DependencyFoundUserManaged,
            Self::DependencyFoundSystemPath,
            Self::DependencyMissing,
            Self::AudioExtractTitle,
            Self::AudioExtractDescription,
            Self::AudioFormatsGroupTitle,
            Self::QueueTitle,
            Self::QueueEmptyDescription,
            Self::AboutComments,
            Self::AboutLicenseNote,
        ]
    }
}

/// Looks up the localized string for `key` in `locale`.
#[must_use]
pub const fn tr(locale: Locale, key: TextKey) -> &'static str {
    match (locale, key) {
        (Locale::En, TextKey::AppName) | (Locale::ZhCn, TextKey::AppName) => "Siphon",

        (Locale::En, TextKey::AppSummary) => "Linux-native video downloader and audio extractor",
        (Locale::ZhCn, TextKey::AppSummary) => "Linux 原生视频下载与音频提取工具",

        (Locale::En, TextKey::TabDownload) => "Download",
        (Locale::ZhCn, TextKey::TabDownload) => "视频下载",

        (Locale::En, TextKey::TabAudioExtract) => "Audio Extract",
        (Locale::ZhCn, TextKey::TabAudioExtract) => "音频提取",

        (Locale::En, TextKey::TabQueue) => "Queue",
        (Locale::ZhCn, TextKey::TabQueue) => "任务队列",

        (Locale::En, TextKey::MenuAbout) => "About Siphon",
        (Locale::ZhCn, TextKey::MenuAbout) => "关于 Siphon",

        (Locale::En, TextKey::DownloadTitle) => "Download Video & Media",
        (Locale::ZhCn, TextKey::DownloadTitle) => "下载视频与媒体",

        (Locale::En, TextKey::DownloadDescription) => {
            "Paste a YouTube, Bilibili, or other supported media URL to probe formats and download."
        }
        (Locale::ZhCn, TextKey::DownloadDescription) => {
            "粘贴 YouTube、Bilibili 或其他受支持站点的链接以解析格式并下载。"
        }

        (Locale::En, TextKey::UrlEntryTitle) => "Media URL",
        (Locale::ZhCn, TextKey::UrlEntryTitle) => "媒体链接",

        (Locale::En, TextKey::UrlEntryPlaceholder) => "https://www.youtube.com/watch?v=...",
        (Locale::ZhCn, TextKey::UrlEntryPlaceholder) => "https://www.bilibili.com/video/BV...",

        (Locale::En, TextKey::DownloadActionLabel) => "Analyze & Download",
        (Locale::ZhCn, TextKey::DownloadActionLabel) => "解析并下载",

        (Locale::En, TextKey::DownloadActionPlaceholderHint) => {
            "Download engine execution arrives in Milestone 2."
        }
        (Locale::ZhCn, TextKey::DownloadActionPlaceholderHint) => {
            "下载引擎执行功能将在里程碑 2 中接入。"
        }

        (Locale::En, TextKey::DependenciesGroupTitle) => "Runtime Tools",
        (Locale::ZhCn, TextKey::DependenciesGroupTitle) => "运行时工具",

        (Locale::En, TextKey::DependenciesGroupDescription) => {
            "Resolved in order: AppImage bundle, user data directory, then system PATH."
        }
        (Locale::ZhCn, TextKey::DependenciesGroupDescription) => {
            "按优先级检测：AppImage 内置目录、用户数据目录、系统 PATH。"
        }

        (Locale::En, TextKey::DependencyFoundAppImage) => "Bundled (AppImage)",
        (Locale::ZhCn, TextKey::DependencyFoundAppImage) => "已就绪（AppImage 内置）",

        (Locale::En, TextKey::DependencyFoundUserManaged) => "Ready (User-managed)",
        (Locale::ZhCn, TextKey::DependencyFoundUserManaged) => "已就绪（用户目录）",

        (Locale::En, TextKey::DependencyFoundSystemPath) => "Ready (System PATH)",
        (Locale::ZhCn, TextKey::DependencyFoundSystemPath) => "已就绪（系统 PATH）",

        (Locale::En, TextKey::DependencyMissing) => "Not found",
        (Locale::ZhCn, TextKey::DependencyMissing) => "未检测到",

        (Locale::En, TextKey::AudioExtractTitle) => "Extract Audio Tracks",
        (Locale::ZhCn, TextKey::AudioExtractTitle) => "提取音频轨道",

        (Locale::En, TextKey::AudioExtractDescription) => {
            "Convert remote videos or local media into MP3, FLAC, M4A, or Opus using ffmpeg."
        }
        (Locale::ZhCn, TextKey::AudioExtractDescription) => {
            "通过 ffmpeg 将在线视频或本地媒体提取转换为 MP3、FLAC、M4A 或 Opus 音频。"
        }

        (Locale::En, TextKey::AudioFormatsGroupTitle) => "Supported Audio Formats",
        (Locale::ZhCn, TextKey::AudioFormatsGroupTitle) => "支持的音频格式",

        (Locale::En, TextKey::QueueTitle) => "Download Queue",
        (Locale::ZhCn, TextKey::QueueTitle) => "下载队列",

        (Locale::En, TextKey::QueueEmptyDescription) => {
            "No active or completed tasks yet. Added downloads will appear here with live progress."
        }
        (Locale::ZhCn, TextKey::QueueEmptyDescription) => {
            "当前没有进行中或已完成的任务，添加下载后将在此显示实时进度。"
        }

        (Locale::En, TextKey::AboutComments) => {
            "Native Linux video downloader and audio extractor powered by Rust, GTK4, libadwaita, yt-dlp, and ffmpeg."
        }
        (Locale::ZhCn, TextKey::AboutComments) => {
            "基于 Rust、GTK4、libadwaita、yt-dlp 与 ffmpeg 构建的 Linux 原生视频下载与音频提取工具。"
        }

        (Locale::En, TextKey::AboutLicenseNote) => "MIT License",
        (Locale::ZhCn, TextKey::AboutLicenseNote) => "MIT 开源许可证",
    }
}

/// Stateful lookup helper bound to a chosen [`Locale`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Translator {
    locale: Locale,
}

impl Translator {
    /// Creates a translator for an explicit locale.
    #[must_use]
    pub const fn new(locale: Locale) -> Self {
        Self { locale }
    }

    /// Creates a translator automatically detecting the system locale.
    #[must_use]
    pub fn from_system() -> Self {
        Self::new(Locale::detect())
    }

    /// Returns the active locale.
    #[must_use]
    pub const fn locale(self) -> Locale {
        self.locale
    }

    /// Looks up a localized UI string.
    #[must_use]
    pub const fn get(self, key: TextKey) -> &'static str {
        tr(self.locale, key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_priority_respects_lc_all_then_lc_messages_then_lang() {
        assert_eq!(
            Locale::detect_from_env(
                Some("zh_CN.UTF-8"),
                Some("en_US.UTF-8"),
                Some("en_US.UTF-8")
            ),
            Locale::ZhCn
        );
        assert_eq!(
            Locale::detect_from_env(
                Some("en_US.UTF-8"),
                Some("zh_CN.UTF-8"),
                Some("zh_CN.UTF-8")
            ),
            Locale::En
        );
        assert_eq!(
            Locale::detect_from_env(Some(""), Some("zh_CN.UTF-8"), Some("en_US.UTF-8")),
            Locale::ZhCn
        );
        assert_eq!(
            Locale::detect_from_env(None, None, Some("zh_CN.UTF-8")),
            Locale::ZhCn
        );
    }

    #[test]
    fn parses_posix_and_chinese_variants() {
        assert_eq!(Locale::parse("C"), Some(Locale::En));
        assert_eq!(Locale::parse("POSIX"), Some(Locale::En));
        assert_eq!(Locale::parse("en_GB.UTF-8"), Some(Locale::En));
        assert_eq!(Locale::parse("zh_CN.UTF-8"), Some(Locale::ZhCn));
        assert_eq!(Locale::parse("zh-Hans"), Some(Locale::ZhCn));
        assert_eq!(Locale::parse("zh_SG"), Some(Locale::ZhCn));
        assert_eq!(Locale::parse("fr_FR.UTF-8"), None);
    }

    #[test]
    fn unrecognized_or_empty_env_defaults_to_english() {
        assert_eq!(Locale::detect_from_env(None, None, None), Locale::En);
        assert_eq!(
            Locale::detect_from_env(Some(""), Some("   "), Some("ja_JP.UTF-8")),
            Locale::En
        );
    }

    #[test]
    fn all_translation_keys_are_non_empty_in_both_locales() {
        let en = Translator::new(Locale::En);
        let zh = Translator::new(Locale::ZhCn);

        for &key in TextKey::all() {
            assert!(
                !en.get(key).trim().is_empty(),
                "empty En string for {key:?}"
            );
            assert!(
                !zh.get(key).trim().is_empty(),
                "empty ZhCn string for {key:?}"
            );
        }

        assert_eq!(en.locale().code(), "en_US");
        assert_eq!(zh.locale().code(), "zh_CN");
        assert_eq!(zh.get(TextKey::TabDownload), "视频下载");
        assert_eq!(en.get(TextKey::TabDownload), "Download");
    }
}
