import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from PIL import Image

TOOLS = Path(__file__).resolve().parent.parent / "tools"
sys.path.insert(0, str(TOOLS))

import regression_lines  # noqa: E402

ENHANCE = TOOLS / "pdfukei_enhance.py"


def write_dataset(root: Path, size=(60, 40)) -> None:
    (root / "degraded").mkdir(parents=True)
    (root / "meta").mkdir()
    entries = []
    for split in ("val", "test"):
        page_id = f"{split}-0000"
        Image.new("RGB", size, "white").save(root / "degraded" / f"{page_id}.png")
        meta = {"page_id": page_id, "dpi": 150, "files": {"degraded_png": {"path": f"degraded/{page_id}.png"}}}
        rel = f"meta/{page_id}.json"
        (root / rel).write_text(json.dumps(meta), encoding="utf-8")
        entries.append({"page_id": page_id, "split": split, "meta_path": rel})
    manifest = {"pages": entries}
    (root / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")


@unittest.skipUnless(shutil.which("pdftoppm"), "pdftoppm (poppler) not installed")
class EnhanceAdapterTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        write_dataset(self.dir / "ds")

    def fake(self, body: str) -> Path:
        path = self.dir / "fake-pdfukei"
        path.write_text(f"#!{sys.executable}\nimport shutil, sys\n{body}\n", encoding="utf-8")
        path.chmod(0o755)
        return path

    def run_adapter(self, binary: Path, *extra: str):
        env = dict(os.environ, DOCRES_PDFUKEI=str(binary))
        return subprocess.run([sys.executable, "-I", str(ENHANCE), str(self.dir / "ds"), str(self.dir / "out"),
                               "--strength", "0.7", *extra], capture_output=True, text=True, env=env)

    def test_passthrough_binary_yields_same_size_png_and_expected_flags(self):
        binary = self.fake(
            "a = sys.argv[1:]\n"
            "assert '--enhance-text' in a and a[a.index('--enhance-strength') + 1] == '0.7', a\n"
            "shutil.copy(a[0], a[a.index('-o') + 1])")
        proc = self.run_adapter(binary)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        with Image.open(self.dir / "out" / "val-0000.png") as im:
            self.assertEqual(im.size, (60, 40))

    def test_failing_binary_is_reported(self):
        proc = self.run_adapter(self.fake("sys.exit(3)"))
        self.assertEqual(proc.returncode, 1)
        self.assertFalse((self.dir / "out" / "val-0000.png").exists())

    def test_test_split_is_sealed_until_unsealed(self):
        binary = self.fake(
            "a = sys.argv[1:]\n"
            "shutil.copy(a[0], a[a.index('-o') + 1])")
        proc = self.run_adapter(binary, "--split", "test")
        self.assertEqual(proc.returncode, 2)
        self.assertFalse((self.dir / "out" / "test-0000.png").exists())
        proc = self.run_adapter(binary, "--split", "test", "--unseal-test")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertTrue((self.dir / "out" / "test-0000.png").exists())


class RegressionLinesTest(unittest.TestCase):
    def test_lines_are_classified_by_baseline_and_candidate(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "ds" / "meta").mkdir(parents=True)
            meta = {"degradation": {"family": "f"}, "ground_truth": "あ\nい\nう\nえ"}
            (root / "ds" / "meta" / "val-0000.json").write_text(json.dumps(meta), encoding="utf-8")
            for method, text in (("identity", "あ\nい\nx\nx"), ("cand", "あ\nx\nう\nx")):
                d = root / "dump" / method
                d.mkdir(parents=True)
                (d / "val-0000.txt").write_text(text, encoding="utf-8")
            stats, samples = regression_lines.compare(root / "ds", root / "dump", "identity", "cand")
        self.assertEqual(stats["f"], {"lines": 4, "fixed": 1, "regressed": 1, "both_wrong": 1, "both_right": 1})
        self.assertEqual(samples["f"][0][:2], ("val-0000", "い"))


if __name__ == "__main__":
    unittest.main()
