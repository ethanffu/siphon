<img src="data/io.github.ethanffu.Siphon.svg" alt="" width="96" align="right">

# Siphon

A Linux-native video downloader and audio extractor built with Rust, GTK4 and libadwaita, powered by yt-dlp and ffmpeg.

**English** · [简体中文](README.zh-CN.md)

| Download | Tools |
| --- | --- |
| <img src="docs/screenshots/En-download-analyzed.png" alt="Download tab after analyzing a media URL" width="420"> | <img src="docs/screenshots/En-tools-mp3.png" alt="Tools tab converting a media file to MP3" width="420"> |

## Features

- **Video**: downloads the best available video and audio and merges separate streams into MKV.
- **Audio**: keeps the best original audio stream without re-encoding.
- **Tools**: converts local files to MP3, M4A, FLAC or Opus with drag-and-drop, automatic analysis and multi-track selection.
- **Queue**: shows progress, cancel, retry and open saved files.
- **Settings**: output folder in Download, Tools and Preferences; browser cookies in Download; concurrency, cookies file and proxy in Preferences.
- **Bilingual UI**: English and Simplified Chinese, following the system locale.
- **Packages**: `.deb`, `.rpm`, Arch `.pkg.tar.zst` and AppImage for x86-64 Linux.

## Install

Download from [GitHub Releases](https://github.com/ethanffu/siphon/releases) and verify `SHA256SUMS`.

| Package | Distro |
| --- | --- |
| `.deb` | Debian / Ubuntu |
| `.rpm` | Fedora |
| `.pkg.tar.zst` | Arch Linux |
| `AppImage` | Any modern x86-64 Linux distro with GNOME (glibc 2.39+) |

Siphon uses `yt-dlp` and `ffmpeg`/`ffprobe`; native packages pull them in, while AppImage users can install them from their distro or let Siphon offer to download and install missing tools for their account on launch. See [packaging/README.md](packaging/README.md) for details.

## Use

- **Download**: paste a **Media URL**, choose **Analyze**, pick an **Output format** (**Video** or **Audio**), choose an **Output folder** and click **Add to queue**. Both formats always use the best available quality.
- **Tools**: drop a **Media file** or click **Choose file**; Siphon analyzes it automatically. Pick an **Output format** (MP3, M4A, FLAC or Opus), edit the **Output name**, choose an **Output folder**, select an **Audio track** if the file has several, and click **Add to queue**.
- **Queue**: jobs run in submission order. Cancel, retry, open saved files, reveal them with **Open Folder**, or clear finished jobs. Closing with unfinished jobs asks first; nothing resumes after exit.
- **Preferences** (Ctrl+,): defaults for **Output folder**, **Download format**, Tools **Audio format**, concurrent jobs (1–8, default 3) and language. Browser cookies, cookies file and proxy apply only to the current session.
- Use individual media links only (no playlists), and only with permission and in line with each site's terms.

## Build from source

Requires Rust 1.92+ and GTK4 + libadwaita development headers:

```bash
# Debian / Ubuntu
sudo apt-get update && sudo apt-get install -y build-essential pkg-config libgtk-4-dev libadwaita-1-dev
# Fedora
sudo dnf install -y gcc pkgconf-pkg-config gtk4-devel libadwaita-devel
# Arch Linux
sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita
```

Runtime: `yt-dlp` and `ffmpeg`/`ffprobe`.

```bash
cargo build --workspace
cargo run -p siphon-app
```

Verify with `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`.

## License

Licensed under the [MIT License](LICENSE). More: [ARCHITECTURE.md](ARCHITECTURE.md) · [packaging/README.md](packaging/README.md) · [screenshots](docs/screenshots).
