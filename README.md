# Siphon

A fast, Linux-native video downloader and video/audio extractor written in Rust with **GTK4** and **libadwaita**.

Siphon wraps [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and [`ffmpeg`](https://ffmpeg.org/) behind a clean, modern GNOME/Adwaita desktop interface with first-class support for YouTube, Bilibili, and hundreds of other sites, automatic stream muxing, lossless/compressed audio extraction, and built-in English & Simplified Chinese (`zh_CN`) localization.

> [!NOTE]
> Siphon is currently in early development (**Milestone 1: Architecture & Application Scaffold**). Core download execution and interactive queue controls are planned for upcoming milestones.

---

## Features & Goals

- **Native Linux Desktop UX**: Built directly with Rust, GTK4, and libadwaita (no Electron, no WebView/Tauri) — low memory footprint, HiDPI/Wayland ready, and automatic dark/light theme following.
- **Video & Audio Extraction**:
  - Download videos with selectable resolution/codec and automatic video+audio muxing (`ffmpeg`).
  - Extract audio tracks directly to **MP3**, **FLAC**, **M4A**, or **Opus**.
  - First-class support for **YouTube** and **Bilibili** (separated DASH streams, browser cookies/authentication, and HTTP/SOCKS proxy support).
- **Bilingual UI (`en_US` / `zh_CN`)**: Automatically follows the system locale (`LC_ALL`, `LC_MESSAGES`, `LANG`) without external `.mo` search path issues in portable AppImages.
- **Multi-Distro Packaging**: Planned native packages for `.deb` (Debian/Ubuntu), `.rpm` (Fedora/openSUSE), `.pacman` (Arch Linux), and portable `AppImage`.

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
