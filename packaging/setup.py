"""AppImage-only, user-approved setup. Run with python3 -I."""
import hashlib
import os
from pathlib import Path
import shutil
import signal
import sys
import tarfile
import tempfile
import urllib.request

YT = "https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.12/yt-dlp_linux"
YT_SHA256 = "57fb976d662123be366065e364f0f4a8924007c2988c7b1ca3b309201333cc7a"
BUILD = "ffmpeg-n9.1-7-gb19b76de55-linux64-gpl-9.1"
FF = ("https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/"
      f"autobuild-2026-11-30-12-45/{BUILD}.tar.xz")
FF_SHA256 = "1baa4ab43583a6c9882e7c7e61ed3bf16f8f09254c9a4265d616c30fe1fdf173"


def fetch(url, expected, dest):
    digest = hashlib.sha256()
    with urllib.request.urlopen(url, timeout=45) as response, dest.open("xb") as out:
        while chunk := response.read(256 * 1024):
            if out.tell() + len(chunk) > 100 * 1024 * 1024:
                raise ValueError("Unexpected download size")
            digest.update(chunk)
            out.write(chunk)
    if digest.hexdigest() != expected:
        raise ValueError("SHA-256 mismatch")


def install(folder, missing):
    if not missing <= {"yt-dlp", "ffmpeg", "ffprobe"} or not folder.is_absolute():
        raise ValueError("Invalid installation request")
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=folder) as staging:
        tmp = Path(staging)
        if "yt-dlp" in missing:
            fetch(YT, YT_SHA256, tmp / "yt-dlp")
        media = missing & {"ffmpeg", "ffprobe"}
        if media:
            fetch(FF, FF_SHA256, tmp / "ff.tar.xz")
            with tarfile.open(tmp / "ff.tar.xz", "r:xz") as archive:
                for tool in media:
                    member = archive.getmember(f"{BUILD}/bin/{tool}")
                    if not member.isfile():
                        raise ValueError("Expected a regular file")
                    with archive.extractfile(member) as src, (tmp / tool).open("xb") as out:
                        shutil.copyfileobj(src, out)
        # Publish only verified, complete files. Never replace an existing destination.
        for tool in missing:
            (tmp / tool).chmod(0o755)
            os.link(tmp / tool, folder / tool)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    install(Path(sys.argv[1]), set(sys.argv[2:]))
