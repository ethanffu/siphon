<img src="data/io.github.ethanffu.Siphon.svg" alt="" width="96" align="right">

# Siphon

A fast, Linux-native video downloader and video/audio extractor written in Rust with **GTK4** and **libadwaita**.

Siphon wraps [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and [`ffmpeg`](https://ffmpeg.org/) behind a clean, modern GNOME/Adwaita desktop interface with first-class support for YouTube, Bilibili, and hundreds of other sites, automatic stream muxing, lossless/compressed audio extraction, and built-in English & Simplified Chinese (`zh_CN`) localization.

> [!NOTE]
> **Milestone 4** adds [Linux packages and installation instructions](packaging/README.md).

---

## Features & Goals

- **Native Linux Desktop UX**: Built directly with Rust, GTK4, and libadwaita (no Electron, no WebView/Tauri) — low memory footprint, HiDPI/Wayland ready, and automatic dark/light theme following.
- **Video & Audio Extraction**:
  - Download videos with selectable resolution/codec and automatic video+audio muxing (`ffmpeg`).
  - Extract audio tracks directly to **MP3**, **FLAC**, **M4A**, or **Opus**.
  - First-class support for **YouTube** and **Bilibili** (separated DASH streams, browser cookies/authentication, and HTTP/SOCKS proxy support).
- **Bilingual UI (`en_US` / `zh_CN`)**: Automatically follows the system locale (`LC_ALL`, `LC_MESSAGES`, `LANG`) without external `.mo` search path issues in portable AppImages.
- **Multi-Distro Packaging**: Ubuntu .deb, Fedora .rpm, Arch .pkg.tar.zst and AppImage for x86-64 Linux.

## Using Siphon

[View screenshots of the format picker and local tools](docs/screenshots)

1. Paste one media URL into **Download**. Choose **Analyze** to preview it. Under **Save as**, open **Video** for **Best quality** or a specific stream. Separate streams merge into MKV. Combined streams keep their container. **Audio** offers MP3, FLAC, M4A and Opus.
2. Select an output folder and click **Add to queue**. Hover over sizes to identify estimates. A dash indicates an unknown value. Download sizes may differ from final sizes after merging or conversion.
3. In **Tools**, use **Extract Audio** to analyze a local file and select an audio track and format. To combine separate files, use **Merge Video and Audio** and analyze both files. Siphon copies the first video and separate audio tracks without re-encoding. Choose MKV or MP4. For MP4 use H.264, HEVC, MPEG-4 or AV1 video with AAC, MP3 or ALAC audio. Check duration warnings before queueing. Edit the output name without the extension. Siphon adds it automatically. Output folders under your home directory use `~` in all three forms and Preferences.
4. **Queue** shows newest jobs first and starts waiting jobs in submission order. **Cancel** stops a job. Expand **Details** for failure information. **Retry** resubmits the same settings. Choose a new output name or folder for collisions. **Open** plays a saved file and **Open Folder** reveals it. **Clear finished** preserves files. Closing with unfinished work asks before cancelling it. Nothing resumes after exit.

Open **Preferences** with Ctrl+, to change concurrency (1–8, default 3). Lowering the limit lets running jobs finish. Analysis has its own slot. Select System, English or Simplified Chinese to preview the language immediately throughout the window. Choose **Save preferences** to keep it, or dismiss the dialog to restore the previous language. The output folder, remote download mode and audio format are defaults for the next launch. These five defaults are saved atomically in `$XDG_CONFIG_HOME/siphon/preferences.json` (normally `~/.config/siphon/preferences.json`). Invalid settings fall back to defaults. Choose an existing writable directory if no suitable Downloads or home directory is available.

For restricted media, choose a browser on **Download** or set a Netscape cookies file in **Preferences** before analyzing. Saving a cookie file turns off browser cookies until you clear the file and save again. Use only accounts and media you have permission to access. The masked proxy field in **Preferences** accepts HTTP, HTTPS and SOCKS5 URLs. These options last for the current window and apply to subsequent analyses and downloads. Open **Preferences** to check **Runtime Tools**, including tools installed during AppImage setup. Siphon passes URLs and explicit proxies as subprocess arguments, which can be visible in local process listings. Avoid embedding credentials. Siphon ignores yt-dlp configuration files and leaves normal environment proxy settings intact.

Use individual media links. Playlist queues are unsupported. Output folders need atomic no-replace rename or hard link support. Some sites require additional yt-dlp components, a supported JavaScript runtime or login. Install an up-to-date yt-dlp with its default dependencies and FFmpeg with the required encoders.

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

See [ARCHITECTURE.md](ARCHITECTURE.md) for the complete architecture, external dependency resolution strategy, i18n design, and release pipeline.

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

# Optional live preferences and bilingual narrow-window queue tests with Xvfb and FFmpeg
GDK_BACKEND=x11 GSK_RENDERER=cairo xvfb-run -a cargo test -p siphon-app -- --ignored

# Build the workspace
cargo build --workspace

# Launch the desktop app
cargo run -p siphon-app
```

## Distribution

See [Linux packages](packaging/README.md) for installation, checksums, supported systems, redistribution and release steps.

## License

Licensed under the [MIT License](LICENSE).
