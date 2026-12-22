#!/usr/bin/env python3
"""Produce <page_id>.png outputs of a classical pdfukei cleanup for `docres evaluate --method-dir`.

Usage: pdfukei_enhance.py <dataset> <out_dir> --split val [--strength 0.5] [--extra ...]
Each degraded PNG is wrapped into a single-page PDF, processed by the pdfukei binary through
its public CLI, and rasterised back with pdftoppm at the dataset DPI. The adapter never
imports product code and fails if an output page changes size.

Environment:
  DOCRES_PDFUKEI   binary to run (default: `pdfukei` on PATH); must support --enhance-text
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image


def process(png: Path, out_png: Path, strength: float, extra: list[str], dpi: int) -> None:
    binary = os.environ.get("DOCRES_PDFUKEI", "pdfukei")
    with tempfile.TemporaryDirectory() as tmp:
        src, dst = Path(tmp) / "in.pdf", Path(tmp) / "out.pdf"
        with Image.open(png) as im:
            size = im.size
            im.convert("RGB").save(src, "PDF", resolution=float(dpi))
        cmd = [binary, str(src), "--no-split", "--enhance-text", "--enhance-strength", str(strength),
               "--clean-dpi", str(dpi), *extra, "-o", str(dst)]
        proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
        if proc.returncode != 0 or not dst.is_file():
            raise RuntimeError(f"pdfukei failed ({proc.returncode}): {proc.stderr.strip()[-200:]}")
        stem = Path(tmp) / "page"
        raster = subprocess.run(["pdftoppm", "-r", str(dpi), "-png", "-singlefile", str(dst), str(stem)],
                                capture_output=True, text=True, check=False)
        if raster.returncode != 0:
            raise RuntimeError(f"pdftoppm failed: {raster.stderr.strip()[-200:]}")
        with Image.open(Path(tmp) / "page.png") as out:
            if out.size != size:
                raise RuntimeError(f"output size {out.size} differs from input {size}")
            out_png.parent.mkdir(parents=True, exist_ok=True)
            out.convert("RGB").save(out_png)


def main() -> int:
    p = argparse.ArgumentParser()
    p.add_argument("dataset", type=Path)
    p.add_argument("out_dir", type=Path)
    p.add_argument("--split", default="val", choices=("train", "val", "test"))
    p.add_argument("--unseal-test", action="store_true",
                   help="required to process the sealed test split")
    p.add_argument("--strength", type=float, default=0.5)
    p.add_argument("--extra", nargs="*", default=[], help="extra pdfukei flags, e.g. --whiten --darken-ink")
    args = p.parse_args()
    if args.split == "test" and not args.unseal_test:
        print("pdfukei_enhance: the test split is sealed; pass --unseal-test to process it", file=sys.stderr)
        return 2
    manifest = json.loads((args.dataset / "manifest.json").read_text(encoding="utf-8"))
    entries = sorted((e for e in manifest["pages"] if e["split"] == args.split), key=lambda e: e["page_id"])
    if not entries:
        print(f"split {args.split!r} has no pages", file=sys.stderr)
        return 2
    try:
        for entry in entries:
            meta = json.loads((args.dataset / entry["meta_path"]).read_text(encoding="utf-8"))
            process(args.dataset / meta["files"]["degraded_png"]["path"], args.out_dir / f"{entry['page_id']}.png",
                    args.strength, args.extra, meta["dpi"])
    except (OSError, RuntimeError, ValueError) as exc:
        print(f"pdfukei_enhance: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
