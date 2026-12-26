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
    Preferences,
    Language,
    System,
    Defaults,
    Format,
    Limit,
    Apply,
    SessionOnly,
    InvalidFolder,
    SaveError,
    Add,
    Added,
    Clear,
    Pending,
    Stopping,
    Retry,
    SetupTitle,
    SetupBody,
    SetupInstall,
    SetupProgress,
    SetupFailed,
    Reveal,
    RevealError,
    QuitTitle,
    QuitBody,
    Keep,
    Quit,
    Menu,
    Audio,
    EditPath,
    Channels,
    Inputs,
    Mono,
    Stereo,
    Track,
    Container,
    VideoInput,
    NeedAudio,
    NeedVideo,
    NoAudio,
    NoVideo,
    Same,
    BadMedia,
    BadCodec,
    BadMp4,
    Mismatch,
    Denied,
    Full,
    Details,
    Open,
    OpenError,
    Estimate,
    Back,
    Filename,
    InvalidName,
    Install,
    WriteError,
    AudioOnly,
    Probe,
    Best,
    Analyzing,
    Eta,
    Source,
    Output,
    Transfer,
    Mode,
    Video,
    Destination,
    Proxy,
    Cookies,
    Browser,
    Off,
    Local,
    Input,
    AudioInput,
    Mux,
    Start,
    Cancel,
    Working,
    Saving,
    Processing,
    Saved,
    Stopped,
    Failed,
    Browse,
    Collision,
    BadUrl,
    OutputExtension,
    NoMedia,
    ProxyScheme,
    OneCookieSource,
    MissingCookies,
    ChooseQuality,
    ChooseMedia,
    CheckInput,
    AccessDenied,
    Unavailable,
    Network,
    MissingTrack,
    Unreadable,
    UnexpectedPath,
    FolderRequired,
    CheckFiles,
    AppName,
    AppSummary,
    TabDownload,
    Tools,
    TabQueue,
    MenuAbout,
    UrlEntryTitle,
    UrlEntryPlaceholder,
    DownloadActionLabel,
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
            Self::Preferences,
            Self::Language,
            Self::System,
            Self::Defaults,
            Self::Format,
            Self::Limit,
            Self::Apply,
            Self::SessionOnly,
            Self::InvalidFolder,
            Self::SaveError,
            Self::Add,
            Self::Added,
            Self::Clear,
            Self::Pending,
            Self::Stopping,
            Self::Retry,
            Self::SetupTitle,
            Self::SetupBody,
            Self::SetupInstall,
            Self::SetupProgress,
            Self::SetupFailed,
            Self::Reveal,
            Self::RevealError,
            Self::QuitTitle,
            Self::QuitBody,
            Self::Keep,
            Self::Quit,
            Self::Menu,
            Self::Audio,
            Self::EditPath,
            Self::Channels,
            Self::Inputs,
            Self::Mono,
            Self::Stereo,
            Self::Track,
            Self::Container,
            Self::VideoInput,
            Self::NeedAudio,
            Self::NeedVideo,
            Self::NoAudio,
            Self::NoVideo,
            Self::Same,
            Self::BadMedia,
            Self::BadCodec,
            Self::BadMp4,
            Self::Mismatch,
            Self::Denied,
            Self::Full,
            Self::Details,
            Self::Open,
            Self::OpenError,
            Self::Estimate,
            Self::Back,
            Self::Filename,
            Self::InvalidName,
            Self::Install,
            Self::WriteError,
            Self::AudioOnly,
            Self::Probe,
            Self::Best,
            Self::Analyzing,
            Self::Eta,
            Self::Source,
            Self::Output,
            Self::Transfer,
            Self::Mode,
            Self::Video,
            Self::Destination,
            Self::Proxy,
            Self::Cookies,
            Self::Browser,
            Self::Off,
            Self::Local,
            Self::Input,
            Self::AudioInput,
            Self::Mux,
            Self::Start,
            Self::Cancel,
            Self::Working,
            Self::Saving,
            Self::Processing,
            Self::Saved,
            Self::Stopped,
            Self::Failed,
            Self::Browse,
            Self::Collision,
            Self::BadUrl,
            Self::OutputExtension,
            Self::NoMedia,
            Self::ProxyScheme,
            Self::OneCookieSource,
            Self::MissingCookies,
            Self::ChooseQuality,
            Self::ChooseMedia,
            Self::CheckInput,
            Self::AccessDenied,
            Self::Unavailable,
            Self::Network,
            Self::MissingTrack,
            Self::Unreadable,
            Self::UnexpectedPath,
            Self::FolderRequired,
            Self::CheckFiles,
            Self::AppName,
            Self::AppSummary,
            Self::TabDownload,
            Self::Tools,
            Self::TabQueue,
            Self::MenuAbout,
            Self::UrlEntryTitle,
            Self::UrlEntryPlaceholder,
            Self::DownloadActionLabel,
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
        (Locale::En, TextKey::Audio) => "Audio",
        (Locale::ZhCn, TextKey::Audio) => "音频",
        (Locale::En, TextKey::EditPath) => "Edit path",
        (Locale::ZhCn, TextKey::EditPath) => "编辑路径",
        (Locale::En, TextKey::Channels) => "channels",
        (Locale::ZhCn, TextKey::Channels) => "声道",
        (Locale::En, TextKey::Inputs) => "Input",
        (Locale::ZhCn, TextKey::Inputs) => "输入",
        (Locale::En, TextKey::Mono) => "Mono",
        (Locale::ZhCn, TextKey::Mono) => "单声道",
        (Locale::En, TextKey::Stereo) => "Stereo",
        (Locale::ZhCn, TextKey::Stereo) => "立体声",
        (Locale::En, TextKey::Track) => "Audio track",
        (Locale::ZhCn, TextKey::Track) => "音轨",
        (Locale::En, TextKey::Container) => "Container",
        (Locale::ZhCn, TextKey::Container) => "封装格式",
        (Locale::En, TextKey::VideoInput) => "Video file",
        (Locale::ZhCn, TextKey::VideoInput) => "视频文件",
        (Locale::En, TextKey::NeedAudio) => "Choose a readable separate audio file.",
        (Locale::ZhCn, TextKey::NeedAudio) => "请选择可读取的独立音频文件。",
        (Locale::En, TextKey::NeedVideo) => "Choose a readable video file.",
        (Locale::ZhCn, TextKey::NeedVideo) => "请选择可读取的视频文件。",
        (Locale::En, TextKey::NoAudio) => "No audio track. Choose a file with audio.",
        (Locale::ZhCn, TextKey::NoAudio) => "没有音轨，请选择含音频的文件。",
        (Locale::En, TextKey::NoVideo) => "No video track. Choose a file with video.",
        (Locale::ZhCn, TextKey::NoVideo) => "没有视频轨道，请选择含视频的文件。",
        (Locale::En, TextKey::Same) => "Choose two different files to merge.",
        (Locale::ZhCn, TextKey::Same) => "请选择两个不同的文件进行合并。",
        (Locale::En, TextKey::BadMedia) => {
            "Cannot read this media. Check the file for damage or try another format."
        }
        (Locale::ZhCn, TextKey::BadMedia) => "无法读取媒体，请检查文件是否损坏或尝试其他格式。",
        (Locale::En, TextKey::BadCodec) => {
            "Unsupported codec. Try a different track or update FFmpeg."
        }
        (Locale::ZhCn, TextKey::BadCodec) => "不支持此编解码器，请尝试其他轨道或更新 FFmpeg。",
        (Locale::En, TextKey::BadMp4) => {
            "For MP4 use H.264, HEVC, MPEG-4 or AV1 with AAC, MP3 or ALAC. Otherwise choose MKV."
        }
        (Locale::ZhCn, TextKey::BadMp4) => {
            "MP4 需使用 H.264、HEVC、MPEG-4 或 AV1 视频和 AAC、MP3 或 ALAC 音频，否则请选择 MKV。"
        }
        (Locale::En, TextKey::Mismatch) => "Durations differ. The shorter track will end early.",
        (Locale::ZhCn, TextKey::Mismatch) => "时长不一致，较短的轨道将提前结束。",
        (Locale::En, TextKey::Denied) => {
            "Permission denied. Check read access and choose a writable folder."
        }
        (Locale::ZhCn, TextKey::Denied) => "权限不足，请检查读取权限并选择可写文件夹。",
        (Locale::En, TextKey::Full) => "Disk full. Free space or choose another drive.",
        (Locale::ZhCn, TextKey::Full) => "磁盘已满，请释放空间或选择其他磁盘。",
        (Locale::En, TextKey::Details) => "Details",
        (Locale::ZhCn, TextKey::Details) => "详情",
        (Locale::En, TextKey::Open) => "Open",
        (Locale::ZhCn, TextKey::Open) => "打开",
        (Locale::En, TextKey::OpenError) => {
            "Could not open the file. Check your default media player."
        }
        (Locale::ZhCn, TextKey::OpenError) => "无法打开文件，请检查默认播放器。",
        (Locale::En, TextKey::Estimate) => {
            "Estimated transfer size. The final file size may differ."
        }
        (Locale::ZhCn, TextKey::Estimate) => "预计传输大小，最终文件大小可能不同。",
        (Locale::En, TextKey::Back) => "Back",
        (Locale::ZhCn, TextKey::Back) => "返回",
        (Locale::En, TextKey::Filename) => "Output name",
        (Locale::ZhCn, TextKey::Filename) => "输出文件名",
        (Locale::En, TextKey::InvalidName) => "Enter a file name without a folder path.",
        (Locale::ZhCn, TextKey::InvalidName) => "请输入不包含路径的文件名。",
        (Locale::En, TextKey::Install) => "Install the missing tool on PATH and retry.",
        (Locale::ZhCn, TextKey::Install) => "请在系统 PATH 中安装缺少的工具后重试。",
        (Locale::En, TextKey::WriteError) => "Cannot save here. Try another writable local folder.",
        (Locale::ZhCn, TextKey::WriteError) => "无法在此保存，请尝试其他可写的本地文件夹。",
        (Locale::En, TextKey::AudioOnly) => "Audio only",
        (Locale::ZhCn, TextKey::AudioOnly) => "仅音频",
        (Locale::En, TextKey::Menu) => "Main menu",
        (Locale::ZhCn, TextKey::Menu) => "主菜单",
        (Locale::En, TextKey::Quit) => "Cancel and close",
        (Locale::ZhCn, TextKey::Quit) => "取消任务并关闭",
        (Locale::En, TextKey::Keep) => "Keep working",
        (Locale::ZhCn, TextKey::Keep) => "继续运行",
        (Locale::En, TextKey::QuitBody) => {
            "Closing stops analysis and cancels running and waiting jobs. The queue is only kept for this session."
        }
        (Locale::ZhCn, TextKey::QuitBody) => {
            "关闭会停止解析并取消正在运行和等待中的任务。队列仅在本次会话中保留。"
        }
        (Locale::En, TextKey::QuitTitle) => "Cancel unfinished work?",
        (Locale::ZhCn, TextKey::QuitTitle) => "取消未完成的任务？",
        (Locale::En, TextKey::RevealError) => "Could not open the output folder.",
        (Locale::ZhCn, TextKey::RevealError) => "无法打开输出文件夹。",
        (Locale::En, TextKey::Reveal) => "Open Folder",
        (Locale::ZhCn, TextKey::Reveal) => "打开文件夹",
        (Locale::En, TextKey::SetupTitle) => "Set up missing media tools?",
        (Locale::ZhCn, TextKey::SetupTitle) => "安装缺少的媒体工具？",
        (Locale::En, TextKey::SetupBody) => {
            "Download from GitHub (up to 106 MB), verify SHA-256 and install for your account only. Cancel to continue offline. Reopen Siphon to try again."
        }
        (Locale::ZhCn, TextKey::SetupBody) => {
            "从 GitHub 下载（最多 106 MB），校验 SHA-256 后仅为当前用户安装。取消后可离线使用，重新打开 Siphon 即可重试。"
        }
        (Locale::En, TextKey::SetupInstall) => "Download and install",
        (Locale::ZhCn, TextKey::SetupInstall) => "下载并安装",
        (Locale::En, TextKey::SetupProgress) => "Downloading and verifying tools…",
        (Locale::ZhCn, TextKey::SetupProgress) => "正在下载并校验工具…",
        (Locale::En, TextKey::SetupFailed) => {
            "Setup failed. Check your connection, Python 3, disk space and permissions. Retry or cancel to continue offline and reopen Siphon later."
        }
        (Locale::ZhCn, TextKey::SetupFailed) => {
            "安装失败。请检查网络、Python 3、磁盘空间和权限。可重试或取消以离线使用，稍后重新打开 Siphon。"
        }
        (Locale::En, TextKey::Retry) => "Retry",
        (Locale::ZhCn, TextKey::Retry) => "重试",
        (Locale::En, TextKey::Stopping) => "Cancelling…",
        (Locale::ZhCn, TextKey::Stopping) => "正在取消…",
        (Locale::En, TextKey::Pending) => "Waiting",
        (Locale::ZhCn, TextKey::Pending) => "等待中",
        (Locale::En, TextKey::Clear) => "Clear finished",
        (Locale::ZhCn, TextKey::Clear) => "清除已结束的任务",
        (Locale::En, TextKey::Added) => "Added to queue",
        (Locale::ZhCn, TextKey::Added) => "已加入队列",
        (Locale::En, TextKey::Add) => "Add to queue",
        (Locale::ZhCn, TextKey::Add) => "加入队列",
        (Locale::En, TextKey::SaveError) => {
            "Could not save preferences. Check your configuration folder."
        }
        (Locale::ZhCn, TextKey::SaveError) => "无法保存偏好设置，请检查配置文件夹。",
        (Locale::En, TextKey::InvalidFolder) => {
            "Choose an existing writable folder using an absolute path."
        }
        (Locale::ZhCn, TextKey::InvalidFolder) => "请选择可写的现有文件夹，并使用绝对路径。",
        (Locale::En, TextKey::SessionOnly) => "This session only",
        (Locale::ZhCn, TextKey::SessionOnly) => "仅本次会话有效",
        (Locale::En, TextKey::Apply) => "Save preferences",
        (Locale::ZhCn, TextKey::Apply) => "保存偏好设置",
        (Locale::En, TextKey::Limit) => "Concurrent jobs",
        (Locale::ZhCn, TextKey::Limit) => "并行任务数",
        (Locale::En, TextKey::Format) => "Audio format",
        (Locale::ZhCn, TextKey::Format) => "音频格式",
        (Locale::En, TextKey::Defaults) => "Defaults",
        (Locale::ZhCn, TextKey::Defaults) => "默认设置",
        (Locale::En, TextKey::System) => "System default",
        (Locale::ZhCn, TextKey::System) => "跟随系统",
        (Locale::En, TextKey::Language) => "Language",
        (Locale::ZhCn, TextKey::Language) => "语言",
        (Locale::En, TextKey::Preferences) => "Preferences",
        (Locale::ZhCn, TextKey::Preferences) => "偏好设置",
        (Locale::En, TextKey::Probe) => "Analyze",
        (Locale::ZhCn, TextKey::Probe) => "解析",
        (Locale::En, TextKey::Best) => "Best quality",
        (Locale::ZhCn, TextKey::Best) => "最佳画质",
        (Locale::En, TextKey::Analyzing) => "Analyzing…",
        (Locale::ZhCn, TextKey::Analyzing) => "解析中…",
        (Locale::En, TextKey::Eta) => "ETA",
        (Locale::ZhCn, TextKey::Eta) => "剩余时间",
        (Locale::En, TextKey::Source) => "Source",
        (Locale::ZhCn, TextKey::Source) => "来源",
        (Locale::En, TextKey::Output) => "Output",
        (Locale::ZhCn, TextKey::Output) => "输出",
        (Locale::En, TextKey::Transfer) => "Download",
        (Locale::ZhCn, TextKey::Transfer) => "下载量",
        (Locale::En, TextKey::Mode) => "Save as",
        (Locale::ZhCn, TextKey::Mode) => "保存为",
        (Locale::En, TextKey::Video) => "Video",
        (Locale::ZhCn, TextKey::Video) => "视频",
        (Locale::En, TextKey::Destination) => "Output folder",
        (Locale::ZhCn, TextKey::Destination) => "输出文件夹",
        (Locale::En, TextKey::Proxy) => "Proxy URL (optional)",
        (Locale::ZhCn, TextKey::Proxy) => "代理链接（可选）",
        (Locale::En, TextKey::Cookies) => "Cookies file (optional)",
        (Locale::ZhCn, TextKey::Cookies) => "Cookies 文件（可选）",
        (Locale::En, TextKey::Browser) => "Browser cookies",
        (Locale::ZhCn, TextKey::Browser) => "浏览器 Cookies",
        (Locale::En, TextKey::Off) => "Off",
        (Locale::ZhCn, TextKey::Off) => "关闭",
        (Locale::En, TextKey::Local) => {
            "Copy the first video and audio tracks without re-encoding."
        }
        (Locale::ZhCn, TextKey::Local) => "复制首个视频轨道和音频轨道，不重新编码。",
        (Locale::En, TextKey::Input) => "Media file",
        (Locale::ZhCn, TextKey::Input) => "媒体文件",
        (Locale::En, TextKey::AudioInput) => "Separate audio file",
        (Locale::ZhCn, TextKey::AudioInput) => "独立音频文件",
        (Locale::En, TextKey::Mux) => "Merge Video and Audio",
        (Locale::ZhCn, TextKey::Mux) => "合并视频和音频",
        (Locale::En, TextKey::Start) => "Start",
        (Locale::ZhCn, TextKey::Start) => "开始",
        (Locale::En, TextKey::Cancel) => "Cancel",
        (Locale::ZhCn, TextKey::Cancel) => "取消",
        (Locale::En, TextKey::Working) => "Working…",
        (Locale::ZhCn, TextKey::Working) => "处理中…",
        (Locale::En, TextKey::Saving) => "Downloading…",
        (Locale::ZhCn, TextKey::Saving) => "下载中…",
        (Locale::En, TextKey::Processing) => "Processing media…",
        (Locale::ZhCn, TextKey::Processing) => "正在处理媒体…",
        (Locale::En, TextKey::Saved) => "Saved",
        (Locale::ZhCn, TextKey::Saved) => "已保存",
        (Locale::En, TextKey::Stopped) => "Cancelled",
        (Locale::ZhCn, TextKey::Stopped) => "已取消",
        (Locale::En, TextKey::Failed) => "Failed",
        (Locale::ZhCn, TextKey::Failed) => "操作失败",
        (Locale::En, TextKey::Browse) => "Browse",
        (Locale::ZhCn, TextKey::Browse) => "浏览",
        (Locale::En, TextKey::Collision) => {
            "File already exists. Choose another name or output folder."
        }
        (Locale::ZhCn, TextKey::Collision) => "文件已存在，请更改文件名或输出文件夹。",
        (Locale::En, TextKey::BadUrl) => "Enter an HTTP or HTTPS media URL.",
        (Locale::ZhCn, TextKey::BadUrl) => "请输入 HTTP 或 HTTPS 媒体链接。",
        (Locale::En, TextKey::OutputExtension) => "Choose a matching output extension.",
        (Locale::ZhCn, TextKey::OutputExtension) => "请选择匹配的输出扩展名。",
        (Locale::En, TextKey::NoMedia) => "No media was produced.",
        (Locale::ZhCn, TextKey::NoMedia) => "未生成媒体文件。",
        (Locale::En, TextKey::ProxyScheme) => "Use an HTTP, HTTPS or SOCKS5 proxy.",
        (Locale::ZhCn, TextKey::ProxyScheme) => "请使用 HTTP、HTTPS 或 SOCKS5 代理。",
        (Locale::En, TextKey::OneCookieSource) => {
            "Choose one supported browser or one cookie file."
        }
        (Locale::ZhCn, TextKey::OneCookieSource) => {
            "请选择受支持的浏览器或一个 Cookies 文件，不能同时使用。"
        }
        (Locale::En, TextKey::MissingCookies) => "Cookie file not found.",
        (Locale::ZhCn, TextKey::MissingCookies) => "找不到 Cookies 文件。",
        (Locale::En, TextKey::ChooseQuality) => "Choose a video format from the analyzed list.",
        (Locale::ZhCn, TextKey::ChooseQuality) => "请从解析结果中选择视频格式。",
        (Locale::En, TextKey::ChooseMedia) => "Choose a media file.",
        (Locale::ZhCn, TextKey::ChooseMedia) => "请选择媒体文件。",
        (Locale::En, TextKey::CheckInput) => "Check the URL or media streams and installed codecs.",
        (Locale::ZhCn, TextKey::CheckInput) => "请检查链接、媒体轨道和已安装的编解码器。",
        (Locale::En, TextKey::AccessDenied) => "Access denied. Check cookies and site permissions.",
        (Locale::ZhCn, TextKey::AccessDenied) => "访问被拒绝。请检查 Cookies 和网站权限。",
        (Locale::En, TextKey::Unavailable) => {
            "Format unavailable. Analyze again or choose best quality."
        }
        (Locale::ZhCn, TextKey::Unavailable) => "该格式不可用。请重新解析或选择最佳画质。",
        (Locale::En, TextKey::Network) => "Check the network and proxy settings.",
        (Locale::ZhCn, TextKey::Network) => "请检查网络和代理设置。",
        (Locale::En, TextKey::MissingTrack) => "Required audio or video track missing.",
        (Locale::ZhCn, TextKey::MissingTrack) => "缺少所需的音频或视频轨道。",
        (Locale::En, TextKey::Unreadable) => "Expected a single media item with an ID and title.",
        (Locale::ZhCn, TextKey::Unreadable) => "无法解析单个媒体的 ID 和标题。",
        (Locale::En, TextKey::UnexpectedPath) => "Missing or unexpected final media path.",
        (Locale::ZhCn, TextKey::UnexpectedPath) => "最终媒体路径缺失或异常。",
        (Locale::En, TextKey::FolderRequired) => "Choose an output folder.",
        (Locale::ZhCn, TextKey::FolderRequired) => "请选择输出文件夹。",
        (Locale::En, TextKey::CheckFiles) => "Check file paths, disk space and permissions.",
        (Locale::ZhCn, TextKey::CheckFiles) => "请检查文件路径、磁盘空间和权限。",
        (Locale::En, TextKey::AppName) | (Locale::ZhCn, TextKey::AppName) => "Siphon",

        (Locale::En, TextKey::AppSummary) => "Linux-native video downloader and audio extractor",
        (Locale::ZhCn, TextKey::AppSummary) => "Linux 原生视频下载与音频提取工具",

        (Locale::En, TextKey::TabDownload) => "Download",
        (Locale::ZhCn, TextKey::TabDownload) => "视频下载",

        (Locale::En, TextKey::Tools) => "Tools",
        (Locale::ZhCn, TextKey::Tools) => "工具",

        (Locale::En, TextKey::TabQueue) => "Queue",
        (Locale::ZhCn, TextKey::TabQueue) => "任务队列",

        (Locale::En, TextKey::MenuAbout) => "About Siphon",
        (Locale::ZhCn, TextKey::MenuAbout) => "关于 Siphon",

        (Locale::En, TextKey::UrlEntryTitle) => "Media URL",
        (Locale::ZhCn, TextKey::UrlEntryTitle) => "媒体链接",

        (Locale::En, TextKey::UrlEntryPlaceholder) => "https://www.youtube.com/watch?v=...",
        (Locale::ZhCn, TextKey::UrlEntryPlaceholder) => "https://www.bilibili.com/video/BV...",

        (Locale::En, TextKey::DownloadActionLabel) => "Download",
        (Locale::ZhCn, TextKey::DownloadActionLabel) => "下载",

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

        (Locale::En, TextKey::AudioExtractTitle) => "Extract Audio",
        (Locale::ZhCn, TextKey::AudioExtractTitle) => "提取音频",

        (Locale::En, TextKey::AudioExtractDescription) => {
            "Convert remote videos or local media into MP3, FLAC, M4A, or Opus using ffmpeg."
        }
        (Locale::ZhCn, TextKey::AudioExtractDescription) => {
            "通过 ffmpeg 将在线视频或本地媒体提取转换为 MP3、FLAC、M4A 或 Opus 音频。"
        }

        (Locale::En, TextKey::AudioFormatsGroupTitle) => "Supported Audio Formats",
        (Locale::ZhCn, TextKey::AudioFormatsGroupTitle) => "支持的音频格式",

        (Locale::En, TextKey::QueueTitle) => "No jobs yet",
        (Locale::ZhCn, TextKey::QueueTitle) => "暂无任务",

        (Locale::En, TextKey::QueueEmptyDescription) => {
            "Add a download or local media job to see its progress here."
        }
        (Locale::ZhCn, TextKey::QueueEmptyDescription) => {
            "添加下载或本地媒体任务后，即可在此查看进度。"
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
