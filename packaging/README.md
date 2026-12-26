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
./Siphon-*.AppImage --install-tools
./Siphon-*.AppImage
```

Skip setup if yt-dlp, ffmpeg and ffprobe are already installed. The explicit
setup command invokes sudo for the system package manager only. It needs a
network connection and current signed repository indexes. It uses apt-get on
Ubuntu/Debian, dnf on Fedora and pacman on Arch. Review the proposed packages
before accepting. Normal launch never requests privileges. If FUSE is
unavailable, insert `--appimage-extract-and-run` before any other arguments.
Delete the AppImage to uninstall it. System tools and user preferences remain.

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
Weston. The AppImage test provisions the tools and exercises the runtime's
FUSE-free path.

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

GTK, libadwaita, yt-dlp and FFmpeg come from the user's distribution and
are not included in any payload. Their licenses remain with those packages.
yt-dlp source is largely Unlicense, while packaged components may carry other
terms. FFmpeg licensing depends on configuration (LGPL or GPL). Do not add
third-party executables without reviewing their exact builds and source obligations.
