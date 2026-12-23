"""Page restoration through the tract harness (NumPy + subprocess; no torch needed)."""

from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
from PIL import Image

from . import tiling
from .audit import audit_dataset


class InferenceError(RuntimeError):
    pass


def _parse_peak_rss_kb(stderr: str) -> int | None:
    # macOS `time -l`: "<bytes>  maximum resident set size"; GNU `time -v`: "Maximum resident set size (kbytes): N".
    m = re.search(r"^\s*(\d+)\s+maximum resident set size", stderr, re.M)
    if m:
        return int(m.group(1)) // 1024
    m = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)", stderr)
    return int(m.group(1)) if m else None


def run_tract(harness: Path, onnx: Path, tiles: np.ndarray, tile: int, repeat: int = 3,
              scale: int = 1) -> tuple[np.ndarray, dict]:
    """Run an Nx3xTxT float32 batch through the harness; return outputs and its timing report."""
    if not harness.is_file():
        raise InferenceError(f"tract harness binary not found: {harness} (build it with cargo --release)")
    time_flag = ["-l"] if sys.platform == "darwin" else ["-v"]
    out_shape = (tiles.shape[0], tiles.shape[1], tile * scale, tile * scale)
    with tempfile.TemporaryDirectory() as tmp:
        src, dst = Path(tmp) / "in.f32", Path(tmp) / "out.f32"
        src.write_bytes(np.ascontiguousarray(tiles, dtype="<f4").tobytes())
        cmd = ["/usr/bin/time", *time_flag, str(harness), str(onnx), "--input", str(src), "--output", str(dst),
               "--tile", str(tile), "--repeat", str(repeat)]
        proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
        if proc.returncode != 0:
            # `time` appends resource statistics to stderr; keep only the harness's own error lines.
            errors = [ln for ln in proc.stderr.splitlines() if ln.startswith("error:")]
            raise InferenceError("tract harness failed: " + (" ".join(errors) or proc.stderr.strip()[-300:]))
        report = json.loads(proc.stdout)
        report["peak_rss_kb"] = _parse_peak_rss_kb(proc.stderr)
        out = np.frombuffer(dst.read_bytes(), dtype="<f4").reshape(out_shape).copy()
    return out, report


def restore_image(image: np.ndarray, harness: Path, onnx: Path, tile: int, overlap: int,
                  scale: int = 1) -> tuple[np.ndarray, dict]:
    start = time.perf_counter()
    tiles, corners = tiling.split(image, tile, overlap)
    pre_ms = (time.perf_counter() - start) * 1000.0
    out_tiles, report = run_tract(harness, onnx, tiles, tile, scale=scale)
    start = time.perf_counter()
    merged = tiling.merge(out_tiles, corners, image.shape[0], image.shape[1], overlap, scale=scale)
    report.update({"pre_ms": pre_ms, "post_ms": (time.perf_counter() - start) * 1000.0,
                   "tiles": len(corners), "scale": scale})
    return np.clip(merged, 0.0, 1.0), report


def _downsample_2x(arr: np.ndarray) -> np.ndarray:
    h, w, _ = arr.shape
    return arr.reshape(h // 2, 2, w // 2, 2, 3).mean(axis=(1, 3)).astype(np.float32)


def restore_dataset(dataset: Path, split: str, onnx: Path, harness: Path, out_dir: Path, tile: int,
                    overlap: int, unseal_test: bool = False, scale: int = 1,
                    input_key: str | None = None) -> dict:
    """Write <page_id>.png restorations of the degraded pages, usable with `evaluate --method-dir`."""
    if split == "test" and not unseal_test:
        raise InferenceError("the test split is sealed; pass --unseal-test to restore it")
    problems = audit_dataset(dataset)
    if problems:
        raise InferenceError("dataset audit failed: " + "; ".join(problems[:3]))
    manifest = json.loads((dataset / "manifest.json").read_text(encoding="utf-8"))
    entries = sorted((e for e in manifest["pages"] if e["split"] == split), key=lambda e: e["page_id"])
    if not entries:
        raise InferenceError(f"split {split!r} has no pages")
    key = input_key or ("degraded_lr_png" if scale == 2 else "degraded_png")
    out_dir.mkdir(parents=True, exist_ok=True)
    pages = []
    for entry in entries:
        meta = json.loads((dataset / entry["meta_path"]).read_text(encoding="utf-8"))
        if key in meta["files"]:
            with Image.open(dataset / meta["files"][key]["path"]) as im:
                image = np.asarray(im.convert("RGB"), dtype=np.float32) / 255.0
        elif key == "degraded_lr_png":
            with Image.open(dataset / meta["files"]["degraded_png"]["path"]) as im:
                image = _downsample_2x(np.asarray(im.convert("RGB"), dtype=np.float32) / 255.0)
        else:
            raise InferenceError(f"{entry['page_id']}: input file key {key!r} not found")
        restored, report = restore_image(image, harness, onnx, tile, overlap, scale=scale)
        Image.fromarray(np.rint(restored * 255.0).astype(np.uint8)).save(out_dir / f"{entry['page_id']}.png")
        pages.append({"page_id": entry["page_id"], "size": [image.shape[1], image.shape[0]], **report})
    summary = {"tile": tile, "overlap": overlap, "scale": scale, "input_key": key, "pages": pages}
    (out_dir / "timing.json").write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return summary
