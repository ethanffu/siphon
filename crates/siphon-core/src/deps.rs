//! External runtime tool discovery (`yt-dlp`, `ffmpeg`, `ffprobe`).
//!
//! Search order:
//! 1. `$APPDIR/usr/bin/<binary>` (AppImage bundled binary)
//! 2. `$XDG_DATA_HOME/siphon/bin/<binary>` (or `$HOME/.local/share/siphon/bin/<binary>`)
//! 3. `$PATH` (system package installation, e.g. `.deb`, `.rpm`, `.pacman`)

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// External runtime binaries used by Siphon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolKind {
    YtDlp,
    Ffmpeg,
    Ffprobe,
}

impl ToolKind {
    /// Executable filename on Linux/Unix.
    #[must_use]
    pub const fn binary_name(self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "ffmpeg",
            Self::Ffprobe => "ffprobe",
        }
    }
}

/// Origin from which an external tool binary was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolSource {
    /// Bundled inside an AppImage (`$APPDIR/usr/bin`).
    AppImageBundle,
    /// User-managed tool directory (`$XDG_DATA_HOME/siphon/bin`).
    UserManaged,
    /// Standard system `$PATH`.
    SystemPath,
}

/// A resolved executable binary along with its discovery source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedTool {
    pub kind: ToolKind,
    pub path: PathBuf,
    pub source: ToolSource,
}

/// Summary of all external runtime dependencies required by Siphon.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DependencyReport {
    pub yt_dlp: Option<ResolvedTool>,
    pub ffmpeg: Option<ResolvedTool>,
    pub ffprobe: Option<ResolvedTool>,
}

impl DependencyReport {
    /// Returns `true` when both primary engines (`yt-dlp` and `ffmpeg`) are available.
    #[must_use]
    pub const fn is_ready(&self) -> bool {
        self.yt_dlp.is_some() && self.ffmpeg.is_some()
    }

    /// Returns the resolved tool entry for a given [`ToolKind`].
    #[must_use]
    pub const fn get(&self, kind: ToolKind) -> Option<&ResolvedTool> {
        match kind {
            ToolKind::YtDlp => self.yt_dlp.as_ref(),
            ToolKind::Ffmpeg => self.ffmpeg.as_ref(),
            ToolKind::Ffprobe => self.ffprobe.as_ref(),
        }
    }
}

/// Environment snapshot used to locate external binaries deterministically.
#[derive(Debug, Clone, Default)]
pub struct SearchEnv {
    pub appdir: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub path: Option<OsString>,
}

impl SearchEnv {
    /// Captures the current process environment (`APPDIR`, `XDG_DATA_HOME`, `HOME`, `PATH`).
    #[must_use]
    pub fn from_process() -> Self {
        Self {
            appdir: non_empty_path("APPDIR"),
            xdg_data_home: non_empty_path("XDG_DATA_HOME"),
            home: non_empty_path("HOME"),
            path: env::var_os("PATH").filter(|v| !v.is_empty()),
        }
    }

    /// Returns the user-managed Siphon binary directory (`$XDG_DATA_HOME/siphon/bin`,
    /// falling back to `$HOME/.local/share/siphon/bin`).
    #[must_use]
    pub fn user_bin_dir(&self) -> Option<PathBuf> {
        if let Some(xdg) = &self.xdg_data_home {
            return Some(xdg.join("siphon").join("bin"));
        }

        self.home
            .as_ref()
            .map(|home| home.join(".local").join("share").join("siphon").join("bin"))
    }
}

/// Locates a single tool using the current process environment.
#[must_use]
pub fn locate(kind: ToolKind) -> Option<ResolvedTool> {
    locate_in(kind, &SearchEnv::from_process())
}

/// Locates all Siphon external tools using the current process environment.
#[must_use]
pub fn locate_all() -> DependencyReport {
    locate_all_in(&SearchEnv::from_process())
}

/// Locates a single tool using an explicit [`SearchEnv`].
#[must_use]
pub fn locate_in(kind: ToolKind, search_env: &SearchEnv) -> Option<ResolvedTool> {
    let bin_name = kind.binary_name();

    // 1. $APPDIR/usr/bin/<binary>
    if let Some(appdir) = &search_env.appdir {
        let candidate = appdir.join("usr").join("bin").join(bin_name);
        if is_executable_file(&candidate) {
            return Some(ResolvedTool {
                kind,
                path: candidate,
                source: ToolSource::AppImageBundle,
            });
        }
    }

    // 2. $XDG_DATA_HOME/siphon/bin/<binary> (or $HOME/.local/share/siphon/bin/<binary>)
    if let Some(user_bin_dir) = search_env.user_bin_dir() {
        let candidate = user_bin_dir.join(bin_name);
        if is_executable_file(&candidate) {
            return Some(ResolvedTool {
                kind,
                path: candidate,
                source: ToolSource::UserManaged,
            });
        }
    }

    // 3. $PATH
    if let Some(path_var) = &search_env.path {
        for dir in env::split_paths(path_var) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join(bin_name);
            if is_executable_file(&candidate) {
                return Some(ResolvedTool {
                    kind,
                    path: candidate,
                    source: ToolSource::SystemPath,
                });
            }
        }
    }

    None
}

/// Locates all external tools using an explicit [`SearchEnv`].
#[must_use]
pub fn locate_all_in(search_env: &SearchEnv) -> DependencyReport {
    DependencyReport {
        yt_dlp: locate_in(ToolKind::YtDlp, search_env),
        ffmpeg: locate_in(ToolKind::Ffmpeg, search_env),
        ffprobe: locate_in(ToolKind::Ffprobe, search_env),
    }
}

fn non_empty_path(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };

    if !metadata.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }

    #[cfg(not(unix))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(label: &str) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "siphon-deps-test-{label}-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp test dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn create_binary(path: &Path, executable: bool) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dir");
        }
        fs::write(path, "#!/bin/sh\nexit 0\n").expect("write dummy binary");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = if executable { 0o755 } else { 0o644 };
            fs::set_permissions(path, fs::Permissions::from_mode(mode))
                .expect("set file permissions");
        }
    }

    #[test]
    fn precedence_prefers_appdir_over_xdg_over_path() {
        let dir = TestDir::new("precedence");
        let appdir = dir.path().join("appdir");
        let xdg = dir.path().join("xdg");
        let sys_bin = dir.path().join("sysbin");

        let app_ytdlp = appdir.join("usr/bin/yt-dlp");
        let xdg_ytdlp = xdg.join("siphon/bin/yt-dlp");
        let sys_ytdlp = sys_bin.join("yt-dlp");

        create_binary(&app_ytdlp, true);
        create_binary(&xdg_ytdlp, true);
        create_binary(&sys_ytdlp, true);

        let env_all = SearchEnv {
            appdir: Some(appdir),
            xdg_data_home: Some(xdg.clone()),
            home: None,
            path: Some(OsString::from(&sys_bin)),
        };

        let resolved = locate_in(ToolKind::YtDlp, &env_all).expect("should find yt-dlp");
        assert_eq!(resolved.source, ToolSource::AppImageBundle);
        assert_eq!(resolved.path, app_ytdlp);

        // Without APPDIR, falls back to XDG_DATA_HOME/siphon/bin.
        let env_no_appdir = SearchEnv {
            appdir: None,
            xdg_data_home: Some(xdg),
            home: None,
            path: Some(OsString::from(&sys_bin)),
        };

        let resolved = locate_in(ToolKind::YtDlp, &env_no_appdir).expect("should find yt-dlp");
        assert_eq!(resolved.source, ToolSource::UserManaged);
        assert_eq!(resolved.path, xdg_ytdlp);

        // Without APPDIR or XDG, falls back to PATH.
        let env_path_only = SearchEnv {
            appdir: None,
            xdg_data_home: None,
            home: None,
            path: Some(OsString::from(&sys_bin)),
        };

        let resolved = locate_in(ToolKind::YtDlp, &env_path_only).expect("should find yt-dlp");
        assert_eq!(resolved.source, ToolSource::SystemPath);
        assert_eq!(resolved.path, sys_ytdlp);
    }

    #[test]
    fn falls_back_to_home_local_share_when_xdg_data_home_unset() {
        let dir = TestDir::new("home-fallback");
        let home = dir.path().join("home");
        let expected = home.join(".local/share/siphon/bin/ffmpeg");
        create_binary(&expected, true);

        let search_env = SearchEnv {
            appdir: None,
            xdg_data_home: None,
            home: Some(home),
            path: None,
        };

        let resolved = locate_in(ToolKind::Ffmpeg, &search_env).expect("should find ffmpeg");
        assert_eq!(resolved.source, ToolSource::UserManaged);
        assert_eq!(resolved.path, expected);
    }

    #[test]
    fn skips_non_executable_files_and_directories() {
        let dir = TestDir::new("non-exec");
        let first_path = dir.path().join("bin1");
        let second_path = dir.path().join("bin2");

        // Directory with the same name in bin1
        fs::create_dir_all(first_path.join("ffprobe")).expect("create conflicting dir");
        // Non-executable file in XDG
        let xdg = dir.path().join("xdg");
        create_binary(&xdg.join("siphon/bin/ffprobe"), false);
        // Valid executable in bin2
        let valid = second_path.join("ffprobe");
        create_binary(&valid, true);

        let joined_path = env::join_paths([&first_path, &second_path]).expect("join PATH");
        let search_env = SearchEnv {
            appdir: None,
            xdg_data_home: Some(xdg),
            home: None,
            path: Some(joined_path),
        };

        let resolved = locate_in(ToolKind::Ffprobe, &search_env).expect("should find ffprobe");
        assert_eq!(resolved.source, ToolSource::SystemPath);
        assert_eq!(resolved.path, valid);
    }

    #[test]
    fn locate_all_reports_missing_and_present_tools() {
        let dir = TestDir::new("report");
        let sys_bin = dir.path().join("bin");
        create_binary(&sys_bin.join("ffmpeg"), true);
        create_binary(&sys_bin.join("ffprobe"), true);

        let search_env = SearchEnv {
            appdir: None,
            xdg_data_home: None,
            home: None,
            path: Some(OsString::from(&sys_bin)),
        };

        let report = locate_all_in(&search_env);
        assert!(report.yt_dlp.is_none());
        assert!(report.ffmpeg.is_some());
        assert!(report.ffprobe.is_some());
        assert!(!report.is_ready());
    }
}
