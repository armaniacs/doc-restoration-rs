import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from PIL import Image

ADAPTER = Path(__file__).resolve().parent.parent / "tools" / "pdfukei_ocr.py"


def make_fake_binary(directory: Path, body: str) -> Path:
    path = directory / "fake-pdfukei"
    path.write_text(f"#!{sys.executable}\nimport json, sys\n{body}\n", encoding="utf-8")
    path.chmod(0o755)
    return path


class AdapterTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.image = self.dir / "page.png"
        Image.new("RGB", (40, 40), "white").save(self.image)

    def run_adapter(self, binary: Path, **env):
        full_env = dict(os.environ, DOCRES_PDFUKEI=str(binary), **env)
        return subprocess.run([sys.executable, "-I", str(ADAPTER), str(self.image)],
                              capture_output=True, text=True, env=full_env)

    def test_lines_are_extracted_in_report_order(self):
        binary = make_fake_binary(self.dir, (
            "report = {'ocr': {'pages': [{'lines': [{'text': '一行目', 'vertical': False}, {'text': '二行目'}]}]}}\n"
            "print(json.dumps(report, ensure_ascii=False))"))
        proc = self.run_adapter(binary)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertEqual(json.loads(proc.stdout), {"lines": [{"text": "一行目"}, {"text": "二行目"}]})

    def test_contract_flags_and_engine_are_passed(self):
        binary = make_fake_binary(self.dir, (
            "args = sys.argv[1:]\n"
            "assert args[0].endswith('.pdf') and open(args[0], 'rb').read(5) == b'%PDF-', args\n"
            "for flag in ('--ocr', '--dry-run'): assert flag in args, args\n"
            "assert args[args.index('--format') + 1] == 'json'\n"
            "assert args[args.index('--ocr-engine') + 1] == 'pp-ocrv6'\n"
            "print(json.dumps({'ocr': {'pages': [{'lines': []}]}}))"))
        proc = self.run_adapter(binary, DOCRES_OCR_ENGINE="pp-ocrv6")
        self.assertEqual(proc.returncode, 0, proc.stderr)

    def test_nonzero_exit_and_bad_output_fail(self):
        for body in ("sys.exit(5)", "print('not json')", "print(json.dumps({'ocr': {'pages': []}}))"):
            binary = make_fake_binary(self.dir, body)
            proc = self.run_adapter(binary)
            self.assertEqual(proc.returncode, 1, body)
            self.assertEqual(proc.stdout, "")

    def test_missing_binary_fails(self):
        proc = self.run_adapter(self.dir / "does-not-exist")
        self.assertEqual(proc.returncode, 1)

    def test_usage_error(self):
        proc = subprocess.run([sys.executable, "-I", str(ADAPTER)], capture_output=True, text=True)
        self.assertEqual(proc.returncode, 2)


if __name__ == "__main__":
    unittest.main()
