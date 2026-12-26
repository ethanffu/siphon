# Siphon Architecture

This document defines the architecture, module boundaries, dependency strategy, localization model, and packaging/release plan for **Siphon**.

---

## 1. Design Principles

1. **Linux-native first**: Pure Rust with GTK4 and libadwaita (`gtk4-rs` / `libadwaita-rs`), adhering to GNOME Human Interface Guidelines (HIG), Wayland/X11 compatibility, and automatic system color-scheme integration.
2. **Strict UI/Core separation**: All domain models, download orchestration, media processing abstractions, binary discovery, and translations live in `siphon-core` with zero GTK/GUI dependencies so business logic is fast to compile, headless-testable, and reusable.
3. **Pragmatic external engines**: Delegate site extraction and media muxing/transcoding to battle-tested `yt-dlp` and `ffmpeg` behind narrow async Rust traits (`DownloadEngine`, `MediaProcessor`), keeping Siphon maintainable as upstream video platforms change.
4. **Portable & distro-friendly**: Support both native Linux packages (`.deb`, `.rpm`, `.pkg.tar.zst`) using system packages and portable `AppImage` distributions with self-contained or user-managed tools.

---

## 2. Cargo Workspace Layout

Siphon is structured as a two-crate Cargo workspace:

```text
siphon/
├── Cargo.toml
├── crates/
│   ├── siphon-core/
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs         # Public crate exports
│   │       ├── domain.rs      # MediaItem, FormatOption, DownloadMode, AudioFormat, TaskStatus, DownloadProgress, DownloadRequest, AppConfig
│   │       ├── queue.rs       # Headless session scheduler and cancellation state
│   │       ├── config.rs      # Validated XDG preferences and atomic replacement
│   │       ├── engine.rs      # DownloadEngine & MediaProcessor traits + yt-dlp/ffmpeg engine handles
│   │       ├── engine/        # remote.rs, local.rs and shared process.rs
│   │       ├── deps.rs        # External binary locator ($APPDIR -> $XDG_DATA_HOME -> $PATH)
│   │       ├── i18n.rs        # Bilingual en_US / zh_CN locale detection & compile-time-checked lookup
│   │       └── error.rs       # Typed SiphonError & Result alias
│   └── siphon-app/
│       ├── Cargo.toml
│       └── src/
│           ├── main.rs        # Entrypoint (`siphon` binary)
│           ├── app.rs         # AdwApplication lifecycle, theme setup, actions & About dialog
│           ├── flow.rs        # GTK forms and worker channel bridge
│           ├── language.rs    # Live window translations and feedback messages
│           ├── session.rs     # Queue rows, dispatch and close confirmation
│           ├── preferences.rs # Preferences dialog
│           └── window.rs      # AdwApplicationWindow, HeaderBar, ViewStack/ViewSwitcher views
└── data/
    ├── io.github.ethanffu.Siphon.desktop
    └── io.github.ethanffu.Siphon.metainfo.xml
```

### Crate Responsibilities

- **`siphon-core`**:
  - No dependency on `gtk4`, `libadwaita`, or X11/Wayland libraries.
  - Owns all serializable domain models, configuration structures, error types, trait boundaries, subprocess orchestration (M2+), dependency lookup, and i18n tables.
  - Fully covered by `cargo test -p siphon-core` in headless environments.
- **`siphon-app`**:
  - Thin GTK4 + libadwaita presentation layer producing the `siphon` executable (`io.github.ethanffu.Siphon`).
  - Bridges GTK's GLib main loop with async `siphon-core` operations via bounded channels (M2/M3).
  - Never shells out to `yt-dlp` or `ffmpeg` directly.

---

## 3. Engine Abstraction (`DownloadEngine` & `MediaProcessor`)

### Trait Boundaries

`siphon-core::engine` defines two dyn-compatible async traits:

- **`DownloadEngine`**:
  - `probe(url, config) -> Result<MediaItem>`: Inspects a remote URL (e.g., `yt-dlp --dump-single-json --no-playlist`) and returns normalized metadata and available `FormatOption` entries.
  - `download(request, on_progress) -> Result<PathBuf>`: Executes a download according to `DownloadMode` (`Video` or `AudioExtract`), streaming structured progress updates (`DownloadProgress`) back to the caller.
- **`MediaProcessor`**:
  - `extract_audio(input, output, format) -> Result<PathBuf>`: Extracts or transcodes audio from a local media file to `Mp3`, `Flac`, `M4a`, or `Opus`.

### Session scheduling and cancellation

Each window owns a FIFO queue of immutable request snapshots. The GTK driver fills available slots (1–8, default 3) after each change. Running cancellations keep their slot until cleanup returns. Retry moves the entry to the back with a fresh cancellation token. Lowering the limit never preempts work. One independent probe can run even with a full queue.

Each operation runs on a worker thread with a current-thread Tokio runtime. The GLib main loop consumes a bounded channel of progress snapshots and a separate one-shot result. A busy UI can skip intermediate snapshots without losing the final result. A close request during active work opens a confirmation dialog. Confirming cancels all pending entries, workers and the probe. The window stays alive until all results arrive.

Only the output folder, Download format, Tools audio format, concurrency and language are persisted. Preferences holds the optional cookie file and masked proxy in window memory. A cookie file disables the Download browser selector. Each new probe or queued download snapshots the current options. Serde skips cookie and proxy fields on both read and write. The config module writes a private temporary file in the XDG config directory and atomically renames it over preferences.json. Missing or malformed settings use defaults. Invalid output folders fall back to a writable Downloads folder, the home directory or an empty field.

Both engines accept a per-job `Cancellation` through `with_cancellation`. Each child starts in its own Unix process group with stdin closed and both output pipes drained concurrently. Cancellation kills the group and waits for the direct child. Dropping the running future also signals the group. Tool failures expose an exit code and a localized hint. Raw commands, metadata dumps and stderr are never logged by Siphon.

**Output format** offers exactly two modes. Video always requests the best available video plus best audio (`bv*+ba/b`) and merges separated streams into MKV; combined formats keep their container. Audio requests the best audio stream (`ba/b`) and extracts it with yt-dlp `--audio-format best`, preserving the original encoded audio stream without re-encoding. The two-choice popover is built once when the form is created so it opens instantly regardless of how many formats the probe returned, and the preview summarizes the selected best quality. yt-dlp reports the final path after post-processing.

FFmpeg handles local audio extraction in **Tools** and emits timestamps, which are normalized against the duration when available. Tools requires ffprobe for stream inspection, analyzes files automatically after picker selection or drag-and-drop, hides the track selector for single-track files, and shows the media file name with container, duration, codec and channels in the summary card. Both forms revalidate inputs at execution time and share identical metadata tokens and the single-space ` · ` separator. Private temporary directories hold in-progress files and copies of explicit cookie jars. An atomic no-replace rename (with a hard link fallback) publishes a nonempty regular file without replacing an existing path. Temporary files are removed when the job finishes or is cancelled.

### Platform Priorities: YouTube & Bilibili

YouTube and Bilibili are first-class target platforms and shape the engine design:

- **Separated DASH video/audio streams**: Both YouTube (high-resolution VP9/AV1/H.264) and Bilibili (`1080p+` / `4K` / `HDR`) serve video and audio as separate streams. The `yt-dlp` + `ffmpeg` pipeline passes `--ffmpeg-location` explicitly using Siphon's resolved `ffmpeg` binary and muxes streams cleanly into the target container (`mp4` / `mkv` / `webm`).
- **Cookies & Authentication**: High-bitrate Bilibili streams (`1080P高码率`, `4K`) and age-/login-restricted YouTube videos require session cookies. `AppConfig` and `DownloadRequest` support both `--cookies-from-browser <browser>` (Firefox, Chromium, Chrome, Brave, Edge) and explicit Netscape `cookies.txt` file paths (`--cookies <path>`).
- **Proxy Support**: Explicit `proxy_url` (`http://`, `https://`, `socks5://`) forwarded to `yt-dlp --proxy` so users behind corporate firewalls or regional routing setups do not need to modify global system proxy settings.
- **Audio**: Downloads preserve the best original source audio stream without re-encoding. Local conversion to `Mp3`, `Flac`, `M4a`, or `Opus` is handled by `MediaProcessor` in the Tools tab.

---

## 4. External Dependency Resolution Strategy

Siphon relies on `yt-dlp`, `ffmpeg`, and `ffprobe` at runtime. Because packaging conventions differ sharply between distro packages and AppImage, `siphon-core::deps` resolves each tool deterministically in strict priority order:

1. **`$APPDIR/usr/bin/<tool>`** (`ToolSource::AppImageBundle`)
   - Used automatically when running inside an `AppImage` that bundles tool binaries.
2. **`$XDG_DATA_HOME/siphon/bin/<tool>`** (`ToolSource::UserManaged`)
   - Falls back to `$HOME/.local/share/siphon/bin/<tool>` when `XDG_DATA_HOME` is unset or empty.
   - Enables future in-app auto-managed / self-updating `yt-dlp` binaries (important because video sites frequently break older distro-packaged `yt-dlp` releases) without requiring root privileges.
3. **`$PATH`** (`ToolSource::SystemPath`)
   - Standard system lookup used by native `.deb`, `.rpm`, and `.pkg.tar.zst` installations where the system package manager declares dependencies on `yt-dlp` and `ffmpeg`.

Every candidate is verified to be an existing regular file with Unix executable bits (`mode & 0o111 != 0`). Opening Preferences runs discovery again for the localized Runtime Tools report, including after AppImage setup.

---

## 5. Bilingual Internationalization (`en_US` & `zh_CN`)

Siphon ships with built-in English (`en_US`) and Simplified Chinese (`zh_CN`) translations in `siphon-core::i18n`:

- **System locale auto-detection**: Evaluates `LC_ALL`, then `LC_MESSAGES`, then `LANG` (standard POSIX precedence).
  - Tags starting with `zh` (e.g., `zh_CN.UTF-8`, `zh_SG`, `zh-Hans`) map to `Locale::ZhCn`.
  - `C`, `POSIX`, `en*`, or unrecognized/unset locales default to `Locale::En`.
  - `AppConfig::locale_override` records the saved language choice. Preferences previews the selection immediately via weak widget bindings. Queue and probe feedback retain their message data so switching languages preserves jobs, form values and format selection. Dismissing an unsaved preview restores the previous language.
- **AppImage-friendly static catalog**: Translations are compiled directly into the Rust binary via an exhaustive `TextKey` enum and `match` table. This avoids fragile runtime `.mo` locale directory resolution inside relocated AppImages and guarantees at compile time that every English string has a matching Simplified Chinese string.
- **Desktop integration**: `data/io.github.ethanffu.Siphon.desktop` and `data/io.github.ethanffu.Siphon.metainfo.xml` include `zh_CN` localized names, comments, and descriptions for native launcher/software-center display.

---

## 6. Packaging and release pipeline

The [CI workflow](.github/workflows/ci.yml) runs format, Clippy, tests and build checks alongside packaging. A single Ubuntu release binary and shared desktop assets feed dpkg-deb, rpmbuild, makepkg and a Type 2 AppImage. The AppImage uses host GTK and libadwaita and offers first-run downloads of missing tools into the user data directory after consent, verifying pinned SHA-256 hashes before installation.

Fresh containers exercise each artifact. Only matching version tags can publish the tested files after every check passes. See [build and release instructions](packaging/README.md).

## Local media extraction

**Tools** accepts a local media file from the file picker or drag-and-drop and analyzes it automatically with ffprobe. Files without audio are rejected with a localized error, and probe failures show an inline error with retry and choose-another-file actions. The track selector appears only when multiple audio tracks exist; the summary card labels the input as **Media file** and shows container, duration, codec and channels for the selected track using the same formatting helpers as the Download preview. Extracted audio is converted with FFmpeg to MP3, M4A, FLAC or Opus.

Run `cargo test -p siphon-core --test smoke -- --ignored` for generated fixtures. Process errors expose the tool, exit code and a localized category. Raw stderr can contain paths or credentials and stays private.
