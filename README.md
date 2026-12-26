# Siphon

A fast, Linux-native video downloader and video/audio extractor written in Rust with **GTK4** and **libadwaita**.

Siphon wraps [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and [`ffmpeg`](https://ffmpeg.org/) behind a clean, modern GNOME/Adwaita desktop interface with first-class support for YouTube, Bilibili, and hundreds of other sites, automatic stream muxing, lossless/compressed audio extraction, and built-in English & Simplified Chinese (`zh_CN`) localization.

> [!NOTE]
> **Milestone 3** adds a session queue and persistent preferences.

---

## Features & Goals

- **Native Linux Desktop UX**: Built directly with Rust, GTK4, and libadwaita (no Electron, no WebView/Tauri) — low memory footprint, HiDPI/Wayland ready, and automatic dark/light theme following.
- **Video & Audio Extraction**:
  - Download videos with selectable resolution/codec and automatic video+audio muxing (`ffmpeg`).
  - Extract audio tracks directly to **MP3**, **FLAC**, **M4A**, or **Opus**.
  - First-class support for **YouTube** and **Bilibili** (separated DASH streams, browser cookies/authentication, and HTTP/SOCKS proxy support).
- **Bilingual UI (`en_US` / `zh_CN`)**: Automatically follows the system locale (`LC_ALL`, `LC_MESSAGES`, `LANG`) without external `.mo` search path issues in portable AppImages.
- **Multi-Distro Packaging**: Planned native packages for `.deb` (Debian/Ubuntu), `.rpm` (Fedora/openSUSE), `.pacman` (Arch Linux), and portable `AppImage`.

## Using Siphon

1. In **Download**, paste one HTTP(S) media URL and choose **Analyze**. Pick a video quality or leave the default for the best available video with audio. Separate streams merge into MKV. A combined stream keeps its original container.
2. To save only the audio, choose MP3, FLAC, M4A or Opus under **Save as**. Siphon prefers an audio stream and falls back to extracting from a combined stream.
3. Choose the output folder and click **Add to queue**. Progress follows the current stream, so it can restart when the audio begins. **Cancel** stops the operation. Existing files are preserved. Pick another folder to save a second copy.
4. In **Local Media**, select a file and an audio format, or choose **Combine tracks (MKV)** and provide a separate audio file. Click **Add to queue**. Output names use the input stem and either the audio extension or `-mux.mkv`.

5. Repeat for more jobs. **Queue** shows each submission with its own settings, status and progress. **Retry** puts a failed or cancelled job at the back with the same settings. **Show in folder** reveals a saved file. **Clear finished** removes completed, failed and cancelled entries and leaves files intact. Closing with unfinished work asks before cancelling it. Nothing resumes after exit.

Open **Preferences** with Ctrl+, to change concurrency (1–8, default 3). Lowering the limit lets running jobs finish. Analysis has its own slot. Output folder, remote download mode, audio format and language (system, English or Simplified Chinese) take effect at the next launch. These five defaults are saved atomically in `$XDG_CONFIG_HOME/siphon/preferences.json` (normally `~/.config/siphon/preferences.json`). Invalid settings fall back to defaults. Choose an existing writable directory if no suitable Downloads or home directory is available.

For restricted media, optionally choose a supported browser **or** a Netscape cookies file before analyzing. Use only accounts and media you have permission to access. The proxy field accepts HTTP, HTTPS and SOCKS5 URLs. These options last for the current window. Siphon passes URLs and explicit proxies as subprocess arguments, which can be visible in local process listings. Avoid embedding credentials. Siphon ignores yt-dlp configuration files and leaves normal environment proxy settings intact.

Use individual media links. Playlist queues are unsupported. Output folders must support hard links. Some sites require additional yt-dlp components, a supported JavaScript runtime or login. Install an up-to-date yt-dlp with its default dependencies and FFmpeg with the required encoders.

## Tech Stack

| Layer | Technology |
| --- | --- |
| Language | Rust (Edition 2024) |
| UI Toolkit | GTK4 (`gtk4`) + libadwaita (`libadwaita`) |
| Media Download Engine | `yt-dlp` (via pluggable `DownloadEngine` trait) |
| Media Processing Engine | `ffmpeg` / `ffprobe` (via pluggable `MediaProcessor` trait) |
| Async Runtime | `tokio` |
| License | MIT |

## Project Structure

```text
siphon/
├── Cargo.toml                 # Cargo workspace manifest
├── ARCHITECTURE.md            # Detailed architecture & packaging design
├── crates/
│   ├── siphon-core/           # Domain models, engine traits, dependency locator, i18n
│   └── siphon-app/            # GTK4 + libadwaita desktop application binary (`siphon`)
├── data/
│   ├── io.github.ethanffu.Siphon.desktop
│   └── io.github.ethanffu.Siphon.metainfo.xml
└── .github/workflows/ci.yml   # Continuous integration (fmt, clippy, test, build)
```

See [ARCHITECTURE.md](ARCHITECTURE.md) for the complete architecture, external dependency resolution strategy, i18n design, and release pipeline plan.

## Building from Source

### 1. System Dependencies

Install a recent Rust toolchain (`rustc` >= 1.92) and GTK4 + libadwaita development headers:

**Debian / Ubuntu (24.04+)**

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libgtk-4-dev libadwaita-1-dev
```

**Fedora**

```bash
sudo dnf install -y gcc pkgconf-pkg-config gtk4-devel libadwaita-devel
```

**Arch Linux**

```bash
sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita
```

**Runtime media tools** (for full download and extraction functionality):

- `yt-dlp`
- `ffmpeg` (includes `ffprobe`)

### 2. Build, Test, and Run

```bash
# Run formatting, lints, and unit tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Optional localhost smoke test with Python 3 and all three media tools
cargo test -p siphon-core --test smoke -- --ignored

# Optional bilingual narrow-window queue test with Xvfb and FFmpeg
GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run -a cargo test -p siphon-app -- --ignored

# Build the workspace
cargo build --workspace

# Launch the desktop app
cargo run -p siphon-app
```

## Planned Distribution Formats

- **Debian / Ubuntu**: `.deb` (system-managed `yt-dlp` and `ffmpeg` dependencies)
- **Fedora / RHEL / openSUSE**: `.rpm` (system-managed `yt-dlp` and `ffmpeg` dependencies)
- **Arch Linux**: `.pacman` / `PKGBUILD` (system-managed `yt-dlp` and `ffmpeg` dependencies)
- **Universal Linux**: `AppImage` (bundled or user-managed tool binaries in `$XDG_DATA_HOME/siphon/bin`)

## License

Licensed under the [MIT License](LICENSE).
