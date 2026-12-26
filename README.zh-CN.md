<img src="data/io.github.ethanffu.Siphon.svg" alt="" width="96" align="right">

# Siphon

Siphon 是一款 Linux 原生的视频下载与音频提取工具，使用 Rust、GTK4 和 libadwaita 构建，由 yt-dlp 和 ffmpeg 驱动。

[English](README.md) · **简体中文**

| 视频下载 | 工具 |
| --- | --- |
| <img src="docs/screenshots/ZhCn-download-analyzed.png" alt="解析媒体链接后的视频下载页面" width="420"> | <img src="docs/screenshots/ZhCn-tools.png" alt="将媒体文件转换为 MP3 的工具页面" width="420"> |

## 功能

- **视频**：下载最佳可用画质的视频和音频，并将分离的音视频流合并为 MKV。
- **音频**：保留最佳原始音频流，无需重新编码。
- **工具**：通过拖放、自动解析和多音轨选择，将本地文件转换为 MP3、M4A、FLAC 或 Opus。
- **任务队列**：显示进度，支持取消、重试以及打开已保存的文件。
- **设置**：输出文件夹可在视频下载、工具和偏好设置中设置；浏览器 Cookies 在视频下载中选择；并行任务数、Cookies 文件和代理在偏好设置中配置。
- **双语界面**：提供英文和简体中文界面，自动跟随系统语言。
- **安装包**：为 x86-64 Linux 提供 `.deb`、`.rpm`、Arch `.pkg.tar.zst` 和 AppImage。

## 安装

从 [GitHub Releases](https://github.com/ethanffu/siphon/releases) 下载并校验 `SHA256SUMS`。

| 安装包 | 发行版 |
| --- | --- |
| `.deb` | Debian / Ubuntu |
| `.rpm` | Fedora |
| `.pkg.tar.zst` | Arch Linux |
| `AppImage` | 任何现代 x86-64 Linux 发行版（GNOME，glibc 2.39+） |

Siphon 依赖 `yt-dlp` 和 `ffmpeg`/`ffprobe`；原生安装包会自动安装这些依赖，AppImage 用户可以从发行版安装，也可以让 Siphon 在启动时提示下载缺少的工具并安装到当前账户。详情见 [packaging/README.md](packaging/README.md)。

## 使用

- **视频下载**：粘贴**媒体链接**，点击**解析**，选择**输出格式**（**视频**或**音频**）、**输出文件夹**，然后点击**加入队列**。两种格式始终使用最佳可用画质。
- **工具**：拖入**媒体文件**或点击**选择文件**，Siphon 会自动解析。选择**输出格式**（MP3、M4A、FLAC 或 Opus），编辑**输出名称**，选择**输出文件夹**；文件包含多条音轨时选择**音轨**，然后点击**加入队列**。
- **任务队列**：任务按提交顺序执行。可以取消、重试、打开已保存的文件、通过**打开文件夹**定位文件，或清除已结束的任务。有未完成任务时关闭会先询问；退出后不会继续或恢复任务。
- **偏好设置**（Ctrl+,）：可设置**输出文件夹**、**下载格式**、工具的**音频格式**、并行任务数（1–8，默认 3）和语言等默认项。浏览器 Cookies、Cookies 文件和代理仅在本次会话中有效。
- 仅支持单个媒体链接（不支持播放列表），请确保已获授权并遵守各网站条款。

## 从源码构建

需要 Rust 1.92+、GTK4 和 libadwaita 开发头文件，以及运行时工具 `yt-dlp` 和 `ffmpeg`/`ffprobe`：

```bash
# Debian / Ubuntu
sudo apt-get update && sudo apt-get install -y build-essential pkg-config libgtk-4-dev libadwaita-1-dev
# Fedora
sudo dnf install -y gcc pkgconf-pkg-config gtk4-devel libadwaita-devel
# Arch Linux
sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita
```

```bash
cargo build --workspace
cargo run -p siphon-app
```

可使用以下命令验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 和 `cargo test --workspace`。

## 许可证

基于 [MIT 许可证](LICENSE) 授权。更多：[ARCHITECTURE.md](ARCHITECTURE.md) · [packaging/README.md](packaging/README.md) · [截图](docs/screenshots)。
