"""Evaluation harness: scores restoration methods on a generated dataset.

The report is written only after every page of every method was scored; any failure
aborts without leaving a report (no partial results).
"""

from __future__ import annotations

import json
import math
import os
import platform
import resource
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

import numpy as np
import PIL
from PIL import Image, ImageFilter

from . import metrics, schema
from .audit import audit_dataset
from .degrade import PAPER_FILL
from .fonts import sha256_file

DEFAULT_CER_DEFINITION = {
    "unicode_normalization": "NFKC",
    "strip_whitespace": True,
    "denominator": "reference_length",
    "aggregation": "micro",
}
MASK_LABELS = {"photo": 1, "light_gray": 2, "bright_yellow": 3, "red_text": 4, "bleed_through": 5}
ROUND_DIGITS = 6


class EvaluationError(RuntimeError):
    pass


@dataclass
class OcrConfig:
    engine: str
    model: str
    version: str
    params: dict = field(default_factory=dict)
    # Maps (image_path, page_meta) to recognised text; lines joined by newline.
    run: Callable[[Path, dict], str] = None


def command_ocr(command: list[str], engine: str, model: str, version: str, params: dict) -> OcrConfig:
    """OCR through an external command: `command <image>` must print {"lines":[{"text":...}]} as JSON."""
    def run(image: Path, _meta: dict) -> str:
        proc = subprocess.run([*command, str(image)], capture_output=True, text=True, check=False)
        if proc.returncode != 0:
            raise EvaluationError(f"OCR command failed ({proc.returncode}): {proc.stderr.strip()[:200]}")
        try:
            lines = json.loads(proc.stdout)["lines"]
            return "\n".join(str(line["text"]) for line in lines)
        except (ValueError, KeyError, TypeError) as exc:
            raise EvaluationError(f"OCR command produced invalid JSON: {exc}") from exc
    return OcrConfig(engine, model, version, params, run)


def stub_reference_ocr() -> OcrConfig:
    """Returns the ground truth. For harness tests only; never use for reported numbers."""
    return OcrConfig("stub-reference", "none", "0", {}, lambda _image, meta: meta["ground_truth"])


# ------------------------------------------------------------------- geometry

def rotate_point(x: float, y: float, size: tuple[int, int], angle_deg: float) -> tuple[float, float]:
    """Position of (x, y) after PIL's Image.rotate(angle_deg) (counter-clockwise, about the centre)."""
    cx, cy = size[0] / 2.0, size[1] / 2.0
    t = math.radians(angle_deg)
    dx, dy = x - cx, y - cy
    return cx + dx * math.cos(t) + dy * math.sin(t), cy - dx * math.sin(t) + dy * math.cos(t)


def rotate_bbox(bbox: list[int], size: tuple[int, int], angle_deg: float) -> list[int]:
    if not angle_deg:
        return list(bbox)
    x0, y0, x1, y1 = bbox
    pts = [rotate_point(x, y, size, angle_deg) for x, y in ((x0, y0), (x1, y0), (x0, y1), (x1, y1))]
    w, h = size
    nx0 = max(int(math.floor(min(p[0] for p in pts))), 0)
    ny0 = max(int(math.floor(min(p[1] for p in pts))), 0)
    nx1 = min(int(math.ceil(max(p[0] for p in pts))), w)
    ny1 = min(int(math.ceil(max(p[1] for p in pts))), h)
    return [nx0, ny0, max(nx1, nx0 + 1), max(ny1, ny0 + 1)]


# -------------------------------------------------------------------- methods

def _unsharp(img: Image.Image) -> Image.Image:
    return img.filter(ImageFilter.UnsharpMask(radius=1.5, percent=120, threshold=2))


BUILTIN_METHODS: dict[str, Callable[[Image.Image], Image.Image]] = {
    "identity": lambda img: img,
    "unsharp": _unsharp,
}


def peak_rss_kb() -> int:
    """Peak resident set size of this process; ru_maxrss is bytes on macOS and KiB on Linux."""
    value = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    return int(value // 1024) if sys.platform == "darwin" else int(value)


def _load_rgb(path: Path) -> Image.Image:
    with Image.open(path) as im:
        return im.convert("RGB")


def _round(obj):
    if isinstance(obj, float):
        return round(obj, ROUND_DIGITS)
    if isinstance(obj, dict):
        return {k: _round(v) for k, v in obj.items()}
    if isinstance(obj, list):
        return [_round(v) for v in obj]
    return obj


# ----------------------------------------------------------------- evaluation

def _score_page(meta: dict, root: Path, method_image: Image.Image, method_path: Path | None,
                ocr: OcrConfig, cer_def: dict, cpu_ms: float | None, workdir: Path,
                dump_path: Path | None = None) -> dict:
    clean = _load_rgb(root / meta["files"]["clean_png"]["path"])
    mask_img = Image.open(root / meta["files"]["protection_mask_png"]["path"]).convert("L")
    angle = float(meta["degradation"]["params"]["rotation_deg"])
    if angle:
        clean = clean.rotate(angle, resample=Image.BICUBIC, fillcolor=PAPER_FILL)
        mask_img = mask_img.rotate(angle, resample=Image.NEAREST, fillcolor=0)
    if method_image.size != clean.size:
        raise EvaluationError(f"{meta['page_id']}: output size {method_image.size} differs from {clean.size}")

    size = tuple(meta["size_px"])
    ref_rgb, out_rgb = np.asarray(clean), np.asarray(method_image)
    topology_regions = [dict(r, bbox=rotate_bbox(r["bbox"], size, angle)) for r in meta["topology_regions"]]
    protection_regions = [dict(r, bbox=rotate_bbox(r["bbox"], size, angle)) for r in meta["protection_regions"]]

    if method_path is None:
        method_path = workdir / f"{meta['page_id']}.png"
        method_image.save(method_path)
    text = ocr.run(method_path, meta)
    if dump_path is not None:
        dump_path.parent.mkdir(parents=True, exist_ok=True)
        dump_path.write_text(text, encoding="utf-8")
    entry = {"page_id": meta["page_id"], "family": meta["degradation"]["family"]}
    entry.update(metrics.text_metrics(meta["ground_truth"], text, cer_def))
    entry["topology"] = metrics.topology_counts(metrics.to_gray(ref_rgb), metrics.to_gray(out_rgb), topology_regions)
    entry["protection"] = metrics.protection_deltas(ref_rgb, out_rgb, np.asarray(mask_img), protection_regions,
                                                    MASK_LABELS)
    entry["psnr_db"] = metrics.psnr(ref_rgb, out_rgb)
    entry["ssim"] = metrics.ssim(ref_rgb, out_rgb)
    if cpu_ms is not None:
        entry["cpu_ms"] = cpu_ms
    entry["peak_rss_kb"] = peak_rss_kb()
    return entry


def _group(pages: list[dict], cer_def: dict) -> tuple[dict, dict]:
    by_family: dict[str, list[dict]] = {}
    for p in pages:
        by_family.setdefault(p["family"], []).append(p)
    families = {name: {"pages": len(group), "metrics": metrics.aggregate(group, cer_def)}
                for name, group in sorted(by_family.items())}
    macro = {"pages": len(pages), "metrics": metrics.macro_average(families)}
    return families, macro


def evaluate(dataset: Path, split: str, ocr: OcrConfig, builtin: list[str],
             external: dict[str, Path], cer_def: dict | None = None, ocr_dump: Path | None = None) -> dict:
    cer_def = cer_def or DEFAULT_CER_DEFINITION
    problems = audit_dataset(dataset)
    if problems:
        raise EvaluationError("dataset audit failed: " + "; ".join(problems[:3]))
    manifest = json.loads((dataset / "manifest.json").read_text(encoding="utf-8"))
    entries = sorted((e for e in manifest["pages"] if e["split"] == split), key=lambda e: e["page_id"])
    if not entries:
        raise EvaluationError(f"split {split!r} has no pages")
    unknown = [m for m in builtin if m not in BUILTIN_METHODS]
    if unknown:
        raise EvaluationError(f"unknown built-in methods: {unknown}; known: {sorted(BUILTIN_METHODS)}")
    clash = set(builtin) & set(external)
    if clash or len(set(builtin)) != len(builtin):
        raise EvaluationError("method names must be unique")
    if not builtin and not external:
        raise EvaluationError("no methods given")
    metas = [json.loads((dataset / e["meta_path"]).read_text(encoding="utf-8")) for e in entries]

    methods = []
    with tempfile.TemporaryDirectory() as tmp:
        workdir = Path(tmp)
        names = [(n, None) for n in builtin] + [(n, d) for n, d in sorted(external.items())]
        for name, directory in names:
            pages = []
            for meta in metas:
                degraded_path = dataset / meta["files"]["degraded_png"]["path"]
                if directory is None:
                    start = time.process_time()
                    out_img = BUILTIN_METHODS[name](_load_rgb(degraded_path))
                    cpu_ms, path = (time.process_time() - start) * 1000.0, None
                else:
                    path = directory / f"{meta['page_id']}.png"
                    if not path.is_file():
                        raise EvaluationError(f"{name}: output missing for {meta['page_id']}: {path}")
                    out_img, cpu_ms = _load_rgb(path), None
                try:
                    dump = None if ocr_dump is None else ocr_dump / name / f"{meta['page_id']}.txt"
                    pages.append(_score_page(meta, dataset, out_img, path, ocr, cer_def, cpu_ms, workdir, dump))
                except (metrics.MetricError, EvaluationError) as exc:
                    raise EvaluationError(f"{name}/{meta['page_id']}: {exc}") from exc
            by_family, macro = _group(pages, cer_def)
            methods.append({"name": name, "pages": pages, "by_family": by_family, "macro": macro})

    ocr_info = {"engine": ocr.engine, "model": ocr.model, "version": ocr.version, "params": ocr.params}
    report = _round({
        "schema": schema.EVAL_REPORT_SCHEMA,
        "dataset_manifest_sha256": sha256_file(dataset / "manifest.json"),
        "ocr": ocr_info,
        "cer_definition": cer_def,
        "methods": methods,
        "failures": [],
        "environment": {"python": platform.python_version(), "pillow": PIL.__version__,
                        "numpy": np.__version__, "platform": platform.platform(), "split": split},
    })
    schema.validate_eval_report(report)
    return report


# --------------------------------------------------------------------- output

def _fmt(value) -> str:
    return "n/a" if value is None else f"{value:.4g}"


def render_markdown(report: dict) -> str:
    cols = [("cer", "CER"), ("wer", "WER"), ("insertion_per_1000", "ins/1000"),
            ("substitution_per_1000", "sub/1000"), ("counter_preserved_rate", "counter"),
            ("diacritic_preserved_rate", "diacritic"), ("luminance_delta", "lum d"),
            ("psnr_db", "PSNR"), ("ssim", "SSIM")]
    lines = [f"# Evaluation report", "",
             f"- OCR: {report['ocr']['engine']} / {report['ocr']['model']} / {report['ocr']['version']}",
             f"- Dataset manifest SHA-256: {report['dataset_manifest_sha256']}",
             f"- CER definition: {json.dumps(report['cer_definition'], sort_keys=True)}", "",
             "Values are macro averages over degradation families. PSNR and SSIM are auxiliary and "
             "must not be used alone to rank methods.", "",
             "| method | " + " | ".join(c[1] for c in cols) + " |",
             "| --- | " + " | ".join("---" for _ in cols) + " |"]
    for m in report["methods"]:
        lines.append(f"| {m['name']} | " + " | ".join(_fmt(m["macro"]["metrics"].get(c[0])) for c in cols) + " |")
    lines += ["", "## By degradation family", ""]
    for m in report["methods"]:
        for family, agg in m["by_family"].items():
            lines.append(f"- {m['name']} / {family} ({agg['pages']} pages): CER {_fmt(agg['metrics']['cer'])}")
    return "\n".join(lines) + "\n"


def write_report(report: dict, out_dir: Path) -> tuple[Path, Path]:
    """Write JSON and Markdown together; nothing is left behind when either write fails."""
    out_dir.mkdir(parents=True, exist_ok=True)
    targets = {out_dir / "report.json": json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
               out_dir / "report.md": render_markdown(report)}
    staged = []
    try:
        for path, content in targets.items():
            tmp = path.with_name(f".{path.name}.part-{os.getpid()}")
            tmp.write_text(content, encoding="utf-8")
            staged.append((tmp, path))
        for tmp, path in staged:
            tmp.replace(path)
    except BaseException:
        for tmp, _ in staged:
            tmp.unlink(missing_ok=True)
        raise
    return tuple(targets)  # type: ignore[return-value]
