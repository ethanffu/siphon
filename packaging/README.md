# Linux packages

Siphon targets x86-64 Linux desktops. Get all five files from the same
[GitHub Release](https://github.com/ethanffu/siphon/releases), open a terminal in
the download directory and run `sha256sum -c SHA256SUMS` before installing.
For a single package, use `sha256sum -c --ignore-missing SHA256SUMS` and check
that the desired file reports OK. Checksums detect corruption. These packages
have no separate distribution signature.

| Tested target | Install from the download directory |
| --- | --- |
| Ubuntu 24.04 with Universe enabled | `sudo apt update && sudo apt install ./siphon_*.deb` |
| Fedora 44 | `sudo dnf install ./siphon-*.rpm` |
| Up-to-date Arch Linux | `sudo pacman -U ./siphon-*.pkg.tar.zst` |

Start **Siphon** from the application menu or run `siphon`. The packages pull
in GTK 4.14+, libadwaita 1.5+, yt-dlp and FFmpeg (including ffprobe).
Fedora uses ffmpeg-free, whose codec selection is limited. Site support varies
with the installed yt-dlp version. Keep tools current via your package manager.
See the [tool search order](../ARCHITECTURE.md#4-external-dependency-resolution-strategy)
if a user-managed binary takes precedence. Remove with `sudo apt remove siphon`,
`sudo dnf remove siphon` or `sudo pacman -R siphon`.

## AppImage

The AppImage contains Siphon and desktop assets. It targets modern GNOME
desktops with glibc 2.39+, GTK 4.14+, libadwaita 1.5+, Adwaita icons and
a session bus. CI exercises Ubuntu 24.04. On Ubuntu install missing desktop
components with `sudo apt install libadwaita-1-0 adwaita-icon-theme`.

```sh
chmod +x Siphon-*.AppImage
./Siphon-*.AppImage
```

If FUSE is unavailable, add `--appimage-extract-and-run`. Siphon uses existing
tools first. When a tool is missing, choose **Download and install** in the
English or Simplified Chinese prompt. This requires /usr/bin/python3 (3.9+
with LZMA support), CA certificates, internet access and about 500 MB free.
No sudo or system package changes are involved. Setup downloads up to 106 MB,
checks pinned SHA-256 values before extraction and installs only missing tools in
`$XDG_DATA_HOME/siphon/bin` (default `~/.local/share/siphon/bin`). The dependency
list updates immediately. Setup never overwrites an existing file.

Choose **Cancel** to work offline with available tools. If setup fails, check
connectivity, free space and directory permissions, then choose **Retry** or
reopen Siphon. If a pinned release disappears, update Siphon or install current
tools yourself. No background updates run. To return to system versions, remove
only the binaries installed by setup. Native Siphon also searches this directory
before PATH. Deleting the AppImage leaves these files and preferences intact.

## Build and verify

Use Ubuntu 24.04 x86-64, stable Rust (at least 1.92), Docker with access to
the daemon, Python 3, curl and the packages installed in the **packages** job
of [CI](../.github/workflows/ci.yml). From a clean checkout run
`packaging/build` with an empty or absent dist directory. Cargo uses the lockfile.
The script stages a stripped release build, validates desktop and AppStream
metadata, builds with dpkg-deb, rpmbuild and makepkg, and checks a versioned
Type 2 runtime against a pinned SHA-256 before attaching the SquashFS payload.
The PKGBUILD packages the staged usr tree. Its dependency check is deferred
to a real pacman install in the clean Arch container.

Run `(cd dist && sha256sum -c SHA256SUMS)` and repeat this test with the four
image and format pairs from the smoke matrix in CI.

```sh
docker run --rm -v "$PWD/dist:/test/dist:ro" -v "$PWD/packaging:/test/packaging:ro" \
  -w /test ubuntu:24.04 bash packaging/smoke deb
```

Tests install into fresh containers, check files and all three tool versions,
then query the running GTK window on a private D-Bus session under headless
Weston for native packages. The AppImage test runs as a fresh unprivileged
user under Xvfb with no media tools on PATH, accepts the actual first-run
prompt in the FUSE-free runtime, checks all three resolved paths, creates a
synthetic FLAC and probes its codec. Run `python3 -B packaging/test_setup.py`
for offline, hash mismatch and file collision tests.

## Release process

1. Update the workspace version, Cargo.lock and AppStream release version,
   date and notes together. Use a numeric X.Y.Z version. Review the runtime
   checksum and licenses if updating the pinned runtime.
2. Merge a reviewed PR after all checks pass. PR and main builds provide a
   downloadable `siphon-x86_64` Actions artifact for testing.
3. For an authorized release, create an annotated tag `vX.Y.Z` on the
   reviewed commit and push just that tag to origin. A mismatched version
   fails packaging. Only tag pushes can reach the write-enabled publish job.
4. Check the Release for the four binaries and SHA256SUMS. The publish job
   consumes the same artifacts tested on the tag and checks their hashes again.

## Redistribution

Siphon's code and artwork are MIT licensed. AppStream metadata is CC0-1.0.
Each package includes LICENSE and THIRD-PARTY under usr/share/licenses/siphon,
with notices from the locked Rust crates. The AppImage also includes the
[Type 2 runtime license](runtime.LICENSE), covering its MIT code and identifying
linked musl, libfuse, squashfuse, zstd and zlib terms. See the
[matching runtime source and build scripts](https://github.com/AppImage/type2-runtime/tree/20251108).
Retain notices and review source and relinking obligations for linked libraries
including LGPL libfuse before redistributing a runtime build.

GTK and libadwaita are host libraries. Native packages depend on distro media
tools. AppImage setup fetches upstream binaries directly to the user's computer.
The following files are **not redistributed in Siphon**.

- [yt-dlp 2026.12.12](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12)
  supplies yt-dlp_linux. The project uses the Unlicense, and bundled dependencies
  make the standalone executable GPL-3.0+ as described in its
  [licensing notes](https://github.com/yt-dlp/yt-dlp/blob/2026.12.12/README.md#license).
- [FFmpeg-Builds 2026-11-30](https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/tag/autobuild-2026-11-30-12-45)
  supplies FFmpeg and ffprobe from the static 9.1 Linux x86-64 GPL build
  (GPLv3, see LICENSE.txt in the archive).

When updating [setup.py](setup.py), check the release version, filename, upstream
SHA-256 and license together. Never bypass verification to accept a changed asset.
