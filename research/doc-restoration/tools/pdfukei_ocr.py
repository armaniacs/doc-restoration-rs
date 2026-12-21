#!/usr/bin/env python3
"""OCR adapter for `docres evaluate --ocr-command`.

Usage: pdfukei_ocr.py <image.png>
Wraps the image into a single-page PDF, runs an installed `pdfukei` binary through its
public CLI contract (`--ocr --dry-run --format json`) and prints {"lines":[{"text":...}]}.
The harness never imports product code; this adapter only calls the binary.

Environment:
  DOCRES_PDFUKEI      path to the pdfukei binary (default: `pdfukei` on PATH)
  DOCRES_OCR_ENGINE   value for --ocr-engine (default: the binary's default engine)
  DOCRES_OCR_MODEL_DIR  value for --ocr-model-dir (optional)
"""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image


def run_ocr(image: Path) -> list[dict]:
    binary = os.environ.get("DOCRES_PDFUKEI", "pdfukei")
    with tempfile.TemporaryDirectory() as tmp:
        pdf = Path(tmp) / "page.pdf"
        with Image.open(image) as im:
            im.convert("RGB").save(pdf, "PDF", resolution=150.0)
        cmd = [binary, str(pdf), "--ocr", "--dry-run", "--format", "json"]
        if os.environ.get("DOCRES_OCR_ENGINE"):
            cmd += ["--ocr-engine", os.environ["DOCRES_OCR_ENGINE"]]
        if os.environ.get("DOCRES_OCR_MODEL_DIR"):
            cmd += ["--ocr-model-dir", os.environ["DOCRES_OCR_MODEL_DIR"]]
        proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if proc.returncode != 0:
        raise RuntimeError(f"pdfukei exited with {proc.returncode}: {proc.stderr.strip()[:200]}")
    report = json.loads(proc.stdout)
    pages = report["ocr"]["pages"]
    if len(pages) != 1:
        raise RuntimeError(f"expected one OCR page, got {len(pages)}")
    return [{"text": line["text"]} for line in pages[0]["lines"]]


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: pdfukei_ocr.py <image>", file=sys.stderr)
        return 2
    try:
        print(json.dumps({"lines": run_ocr(Path(sys.argv[1]))}, ensure_ascii=False))
    except (OSError, RuntimeError, ValueError, KeyError) as exc:
        print(f"pdfukei_ocr: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
