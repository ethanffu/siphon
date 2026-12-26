"""Offline regression checks for the AppImage helper."""
import hashlib
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
import setup


class SetupTest(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)

    @patch("urllib.request.urlopen", return_value=BytesIO(b"corrupt"))
    def test_mismatched_hash_leaves_no_tool(self, _):
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            setup.install(self.folder, {"yt-dlp"})
        self.assertFalse(list(self.folder.iterdir()))

    @patch("urllib.request.urlopen", side_effect=TimeoutError)
    def test_offline_cleanup(self, _):
        with self.assertRaises(TimeoutError):
            setup.install(self.folder, {"ffprobe"})
        self.assertFalse(list(self.folder.iterdir()))

    @patch.object(setup, "YT_SHA256", hashlib.sha256(b"new").hexdigest())
    @patch("urllib.request.urlopen", return_value=BytesIO(b"new"))
    def test_existing_destination_wins(self, request):
        dest = self.folder / "yt-dlp"
        dest.write_bytes(b"old")
        with self.assertRaises(FileExistsError):
            setup.install(self.folder, {"yt-dlp"})
        self.assertEqual(dest.read_bytes(), b"old")
        request.assert_called_once_with(setup.YT, timeout=45)


if __name__ == "__main__":
    unittest.main()
