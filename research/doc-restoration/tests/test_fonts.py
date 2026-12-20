import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from docres import fonts


class LoadFontTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.font_id = "biz-udpgothic-regular"
        self.spec = fonts.FONT_MANIFEST[self.font_id]

    def test_missing_font_fails_without_network(self):
        with mock.patch("urllib.request.urlopen", side_effect=AssertionError("network used")):
            with self.assertRaises(fonts.FontError) as ctx:
                fonts.load_font(self.dir, self.font_id)
        self.assertIn("fetch-fonts", str(ctx.exception))

    def test_unknown_font_rejected(self):
        with self.assertRaises(fonts.FontError):
            fonts.load_font(self.dir, "no-such-font")

    def test_hash_mismatch_rejected(self):
        font_path, license_path = fonts.font_paths(self.dir, self.spec)
        font_path.parent.mkdir(parents=True)
        font_path.write_bytes(b"not the font")
        license_path.write_bytes(b"not the license")
        with self.assertRaises(fonts.FontError) as ctx:
            fonts.load_font(self.dir, self.font_id)
        self.assertIn("mismatch", str(ctx.exception))

    def test_matching_files_accepted(self):
        payload_font, payload_license = b"font-bytes", b"license-bytes"
        spec = fonts.FontSpec(
            id="fake-font", font_url="https://example.invalid/f.ttf",
            font_sha256=hashlib.sha256(payload_font).hexdigest(), license_name="OFL-1.1",
            license_url="https://example.invalid/OFL.txt",
            license_sha256=hashlib.sha256(payload_license).hexdigest())
        font_path, license_path = fonts.font_paths(self.dir, spec)
        font_path.parent.mkdir(parents=True)
        font_path.write_bytes(payload_font)
        license_path.write_bytes(payload_license)
        with mock.patch.dict(fonts.FONT_MANIFEST, {"fake-font": spec}):
            path, loaded = fonts.load_font(self.dir, "fake-font")
        self.assertEqual(path, font_path)
        self.assertEqual(loaded, spec)


class FetchFontsTest(unittest.TestCase):
    class _Resp:
        def __init__(self, data):
            self._data = data

        def __enter__(self):
            return self

        def __exit__(self, *exc):
            return False

        def read(self, n=-1):
            data, self._data = self._data, b""
            return data

    def test_hash_mismatch_leaves_no_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "x" / "font.ttf"
            with mock.patch("urllib.request.urlopen", return_value=self._Resp(b"tampered")):
                with self.assertRaises(fonts.FontError):
                    fonts._download("https://example.invalid/f", "0" * 64, dest)
            self.assertFalse(dest.exists())
            self.assertEqual(list(dest.parent.iterdir()), [])

    def test_non_https_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(fonts.FontError):
                fonts._download("http://example.invalid/f", "0" * 64, Path(tmp) / "f")

    def test_download_success_writes_verified_file(self):
        data = b"payload"
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "x" / "f.bin"
            with mock.patch("urllib.request.urlopen", return_value=self._Resp(data)):
                fonts._download("https://example.invalid/f", hashlib.sha256(data).hexdigest(), dest)
            self.assertEqual(dest.read_bytes(), data)

    def test_manifest_urls_are_https_and_pinned(self):
        for spec in fonts.FONT_MANIFEST.values():
            self.assertTrue(spec.font_url.startswith("https://"))
            self.assertRegex(spec.font_url, r"/[0-9a-f]{40}/")
            self.assertEqual(len(spec.font_sha256), 64)


if __name__ == "__main__":
    unittest.main()
