"""External zero-shot benchmark harness for PubLayNet and Manga109-s.

Uses only Python stdlib, numpy, and Pillow so it runs inside `make ci`
with zero extra dependencies and zero warnings under `-W error`.
All external dataset images and report artifacts must live outside the Git repo.
"""

from __future__ import annotations

import io
import json
import math
import shutil
import subprocess
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

from . import metrics

PUBLAYNET_ROWS_URL = "https://datasets-server.huggingface.co/rows"
PUBLAYNET_DATASET = "jordanparker6/publaynet"
PUBLAYNET_TEXT_CATEGORIES = {1, 2, 3}  # text, title, list
PUBLAYNET_PROTECTED_CATEGORIES = {4, 5}  # table, figure

OFFICIAL_MODELS = {
    "1x": (
        "doc-restoration-1x-auxmask-v0.1.0.onnx",
        "dad50eb51f14df1abb795850140b6a7fddeffc5e716d44366444c398fc56995e",
        256,
    ),
    "2x": (
        "doc-restoration-2x-textfirst-t128-v0.1.0.onnx",
        "65cd0e2a8b2a9dcf2b853e21c089ce4304ea7fd6e5568fe0fd7cbb9a043401f3",
        128,
    ),
}

ALL_METHODS: tuple[str, ...] = (
    "identity",
    "classical-1x",
    "classical-2x",
    "onnx-1x-aux-fp",
    "onnx-1x-aux-tf",
    "onnx-2x-fp",
    "onnx-2x-tf",
)

Box = tuple[int, int, int, int]
RestorerFn = Callable[[str, Path, Path, Path], float]


class ExternalBenchError(ValueError):
    """Raised when external benchmark paths, licenses, or inputs are invalid."""


@dataclass(frozen=True)
class ExternalSample:
    sample_id: str
    dataset: str
    image_path: Path
    text_boxes: list[Box]
    protected_boxes: list[Box]
    meta: dict


def _detect_repo_root() -> Path | None:
    here = Path(__file__).resolve()
    for parent in here.parents:
        if (parent / ".git").exists():
            return parent
    return None


def ensure_external_dir(path: Path, repo_root: Path | None = None) -> Path:
    """Resolve `path` and reject directories inside the Git repository."""
    resolved = path.expanduser().resolve()
    root = repo_root.resolve() if repo_root is not None else _detect_repo_root()
    if root is not None and (resolved == root or root in resolved.parents):
        raise ExternalBenchError(
            f"external benchmark directory must live outside the Git repo ({root}): {resolved}"
        )
    return resolved


def _clamp_box(x0: float, y0: float, x1: float, y1: float, width: int, height: int) -> Box | None:
    ix0 = max(0, min(width, int(math.floor(x0))))
    iy0 = max(0, min(height, int(math.floor(y0))))
    ix1 = max(0, min(width, int(math.ceil(x1))))
    iy1 = max(0, min(height, int(math.ceil(y1))))
    if ix1 <= ix0 or iy1 <= iy0:
        return None
    return (ix0, iy0, ix1, iy1)


def _iter_coco_annotations(raw_annotations) -> list[tuple[int, list[float]]]:
    if isinstance(raw_annotations, list):
        out = []
        for ann in raw_annotations:
            if not isinstance(ann, dict):
                continue
            cat = ann.get("category_id")
            bbox = ann.get("bbox")
            if cat is not None and isinstance(bbox, (list, tuple)) and len(bbox) == 4:
                out.append((int(cat), [float(v) for v in bbox]))
        return out
    if isinstance(raw_annotations, dict):
        cats = raw_annotations.get("category_id") or []
        bboxes = raw_annotations.get("bbox") or []
        return [
            (int(cat), [float(v) for v in bbox])
            for cat, bbox in zip(cats, bboxes)
            if isinstance(bbox, (list, tuple)) and len(bbox) == 4
        ]
    return []


def _extract_publaynet_boxes(raw_annotations, width: int, height: int) -> tuple[list[Box], list[Box]]:
    text_boxes: list[Box] = []
    protected_boxes: list[Box] = []
    for cat, (x, y, bw, bh) in _iter_coco_annotations(raw_annotations):
        box = _clamp_box(x, y, x + bw, y + bh, width, height)
        if box is None:
            continue
        if cat in PUBLAYNET_TEXT_CATEGORIES:
            text_boxes.append(box)
        elif cat in PUBLAYNET_PROTECTED_CATEGORIES:
            protected_boxes.append(box)
    return text_boxes, protected_boxes


def _http_get_bytes(url: str, *, timeout: float, retries: int = 3) -> bytes:
    last_exc: Exception | None = None
    for attempt in range(retries):
        req = urllib.request.Request(url, headers={"User-Agent": "doc-restoration-rs-bench/0.1"})
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                return resp.read()
        except urllib.error.HTTPError as exc:
            last_exc = exc
            if exc.code not in (429, 500, 502, 503, 504) or attempt == retries - 1:
                raise
            time.sleep(float(attempt + 1))
        except urllib.error.URLError as exc:
            last_exc = exc
            if attempt == retries - 1:
                raise
            time.sleep(float(attempt + 1))
    raise ExternalBenchError(f"failed to fetch {url}: {last_exc}")


def fetch_publaynet_validation(
    out_dir: Path,
    count: int = 20,
    offset: int = 0,
    stride: int = 5,
    *,
    timeout: float = 30.0,
    repo_root: Path | None = None,
) -> Path:
    """Fetch a strided subset of PubLayNet validation pages outside the Git repo."""
    if count <= 0:
        raise ExternalBenchError(f"count must be positive, got {count}")
    if offset < 0:
        raise ExternalBenchError(f"offset must be non-negative, got {offset}")
    if stride <= 0:
        raise ExternalBenchError(f"stride must be positive, got {stride}")

    root_out = ensure_external_dir(out_dir, repo_root)
    images_dir = root_out / "images"
    images_dir.mkdir(parents=True, exist_ok=True)

    target_indices = [offset + i * stride for i in range(count)]
    max_needed = target_indices[-1] + 1
    row_by_index: dict[int, dict] = {}
    cursor = offset
    while cursor < max_needed:
        batch_len = min(100, max_needed - cursor)
        query = urllib.parse.urlencode(
            {
                "dataset": PUBLAYNET_DATASET,
                "config": "default",
                "split": "validation",
                "offset": cursor,
                "length": batch_len,
            }
        )
        payload = json.loads(_http_get_bytes(f"{PUBLAYNET_ROWS_URL}?{query}", timeout=timeout).decode("utf-8"))
        rows = payload.get("rows") or []
        if not rows:
            raise ExternalBenchError(f"PubLayNet returned no rows at offset {cursor}")
        for entry in rows:
            row_idx = int(entry["row_idx"])
            row_by_index[row_idx] = entry["row"]
        # Download any target rows from this batch immediately before signed URLs expire.
        cursor += len(rows)
        if len(rows) < batch_len:
            break

    items: list[dict] = []
    for idx in target_indices:
        if idx not in row_by_index:
            raise ExternalBenchError(f"PubLayNet row index {idx} missing from response")
        row = row_by_index[idx]
        image_info = row.get("image") or {}
        src_url = image_info.get("src")
        if not src_url:
            raise ExternalBenchError(f"PubLayNet row {idx} missing image src URL")
        raw_img = _http_get_bytes(src_url, timeout=timeout)
        sample_id = f"publaynet-val-{idx:05d}"
        rel_path = f"images/{sample_id}.png"
        dst_path = root_out / rel_path
        with Image.open(io.BytesIO(raw_img)) as im:
            rgb = im.convert("RGB")
            w, h = rgb.size
            rgb.save(dst_path, format="PNG")
        text_boxes, protected_boxes = _extract_publaynet_boxes(row.get("annotations"), w, h)
        items.append(
            {
                "sample_id": sample_id,
                "row_idx": idx,
                "dataset_id": str(row.get("id", idx)),
                "image": rel_path,
                "width": w,
                "height": h,
                "text_boxes": [list(b) for b in text_boxes],
                "protected_boxes": [list(b) for b in protected_boxes],
            }
        )

    manifest = {
        "schemaVersion": 1,
        "dataset": "PubLayNet",
        "source": f"{PUBLAYNET_ROWS_URL}?dataset={PUBLAYNET_DATASET}&split=validation",
        "license": "CDLA-Permissive-1.0 (annotations) + PubMed Central OA (images)",
        "split": "validation",
        "offset": offset,
        "stride": stride,
        "count": len(items),
        "items": items,
    }
    manifest_path = root_out / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return manifest_path


def load_publaynet_samples(data_dir: Path, limit: int | None = None) -> list[ExternalSample]:
    manifest_path = data_dir / "manifest.json"
    if not manifest_path.is_file():
        raise ExternalBenchError(f"missing PubLayNet manifest: {manifest_path}")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    items = manifest.get("items") or []
    if limit is not None:
        if limit <= 0:
            raise ExternalBenchError(f"limit must be positive, got {limit}")
        items = items[:limit]
    samples: list[ExternalSample] = []
    for item in items:
        img_path = data_dir / item["image"]
        if not img_path.is_file():
            raise ExternalBenchError(f"missing PubLayNet image: {img_path}")
        samples.append(
            ExternalSample(
                sample_id=str(item["sample_id"]),
                dataset="PubLayNet",
                image_path=img_path,
                text_boxes=[tuple(int(v) for v in b) for b in item.get("text_boxes", [])],
                protected_boxes=[tuple(int(v) for v in b) for b in item.get("protected_boxes", [])],
                meta={"row_idx": item.get("row_idx"), "dataset_id": item.get("dataset_id")},
            )
        )
    if not samples:
        raise ExternalBenchError(f"PubLayNet manifest contains no samples: {manifest_path}")
    return samples


def _resolve_manga_page_image(images_book_dir: Path, page_index: int) -> Path | None:
    for ext in (".jpg", ".jpeg", ".png"):
        candidate = images_book_dir / f"{page_index:03d}{ext}"
        if candidate.is_file():
            return candidate
    return None


def _parse_xml_box(elem: ET.Element, width: int, height: int) -> Box | None:
    try:
        x0 = float(elem.attrib["xmin"])
        y0 = float(elem.attrib["ymin"])
        x1 = float(elem.attrib["xmax"])
        y1 = float(elem.attrib["ymax"])
    except (KeyError, ValueError):
        return None
    return _clamp_box(x0, y0, x1, y1, width, height)


def load_manga109s_samples(
    manga109s_root: Path,
    *,
    ack_license: bool,
    max_pages_per_volume: int = 2,
    limit: int = 20,
) -> list[ExternalSample]:
    """Load Manga109-s samples with explicit license acknowledgement and <20%/volume cap."""
    if not ack_license:
        raise ExternalBenchError(
            "Manga109-s requires --ack-manga109s-license. Use only approved hal-utokyo/Manga109-s "
            "(commercial R&D allowed, no raw image redistribution, <20% whole-page demo per volume, "
            "attribution required). Never use academic-only Manga109."
        )
    if max_pages_per_volume <= 0:
        raise ExternalBenchError(f"max_pages_per_volume must be positive, got {max_pages_per_volume}")
    if limit <= 0:
        raise ExternalBenchError(f"limit must be positive, got {limit}")

    ann_dir = manga109s_root / "annotations"
    images_dir = manga109s_root / "images"
    if not ann_dir.is_dir() or not images_dir.is_dir():
        raise ExternalBenchError(
            f"expected annotations/ and images/ under Manga109-s root: {manga109s_root}"
        )

    samples: list[ExternalSample] = []
    for xml_path in sorted(ann_dir.glob("*.xml")):
        book = xml_path.stem
        book_images = images_dir / book
        if not book_images.is_dir():
            continue
        tree = ET.parse(xml_path)
        pages = tree.getroot().findall(".//page")
        if not pages:
            continue
        # Enforce strictly <20% of pages per volume when volume has >= 6 pages.
        per_vol_cap = max_pages_per_volume
        if len(pages) >= 6:
            strict_twenty_pct = max(1, math.ceil(len(pages) * 0.2) - 1)
            per_vol_cap = min(per_vol_cap, strict_twenty_pct)

        picked = 0
        for page_el in pages:
            if picked >= per_vol_cap or len(samples) >= limit:
                break
            try:
                page_idx = int(page_el.attrib["index"])
                pw = int(page_el.attrib["width"])
                ph = int(page_el.attrib["height"])
            except (KeyError, ValueError):
                continue
            img_path = _resolve_manga_page_image(book_images, page_idx)
            if img_path is None:
                continue
            text_boxes = [
                box for t in page_el.findall("text") if (box := _parse_xml_box(t, pw, ph)) is not None
            ]
            if not text_boxes:
                continue
            frame_boxes = [
                box for f in page_el.findall("frame") if (box := _parse_xml_box(f, pw, ph)) is not None
            ]
            samples.append(
                ExternalSample(
                    sample_id=f"manga109s-{book}-{page_idx:03d}",
                    dataset="Manga109-s",
                    image_path=img_path,
                    text_boxes=text_boxes,
                    protected_boxes=frame_boxes,
                    meta={"book": book, "page_index": page_idx},
                )
            )
            picked += 1
        if len(samples) >= limit:
            break

    if not samples:
        raise ExternalBenchError(f"no valid Manga109-s samples found in {manga109s_root}")
    return samples


def degrade_for_zero_shot(
    clean_rgb: Image.Image,
    seed: int,
) -> tuple[Image.Image, Image.Image, Image.Image]:
    """Deterministically degrade a clean page and produce an exact 2x2 area-averaged LR."""
    rgb = clean_rgb.convert("RGB")
    w, h = rgb.size
    ew, eh = w - (w % 2), h - (h % 2)
    if ew < 2 or eh < 2:
        raise ExternalBenchError(f"image too small after even crop: {w}x{h}")
    clean_even = rgb.crop((0, 0, ew, eh)) if (ew != w or eh != h) else rgb.copy()

    rng = np.random.default_rng(seed)
    blurred = clean_even.filter(ImageFilter.GaussianBlur(0.65))
    arr = np.asarray(blurred, dtype=np.float32)
    arr = arr * 0.78 + 212.0 * 0.22
    ramp = np.linspace(0.94, 1.0, ew, dtype=np.float32)[None, :, None]
    arr *= ramp
    noise = rng.normal(0.0, 4.0, (eh, ew, 1)).astype(np.float32)
    arr = np.clip(np.rint(arr + noise), 0, 255).astype(np.uint8)
    degraded_pre = Image.fromarray(arr)

    buf = io.BytesIO()
    degraded_pre.save(buf, format="JPEG", quality=78)
    buf.seek(0)
    with Image.open(buf) as jimg:
        degraded = jimg.convert("RGB")

    degraded_lr = degraded.resize((ew // 2, eh // 2), Image.BOX)
    return clean_even, degraded, degraded_lr


def _rasterize_boxes(shape: tuple[int, int], boxes: list[Box]) -> np.ndarray:
    mask = np.zeros(shape, dtype=bool)
    h, w = shape
    for x0, y0, x1, y1 in boxes:
        cx0 = max(0, min(w, int(x0)))
        cy0 = max(0, min(h, int(y0)))
        cx1 = max(0, min(w, int(x1)))
        cy1 = max(0, min(h, int(y1)))
        if cx1 > cx0 and cy1 > cy0:
            mask[cy0:cy1, cx0:cx1] = True
    return mask


def _masked_psnr(clean_f: np.ndarray, out_f: np.ndarray, mask: np.ndarray) -> float | None:
    if not mask.any():
        return None
    diff = clean_f[mask] - out_f[mask]
    mse = float(np.mean(diff * diff))
    if mse == 0.0:
        return metrics.PSNR_IDENTICAL_DB
    return 10.0 * math.log10((255.0 ** 2) / mse)


def score_page(
    clean_rgb: np.ndarray,
    restored_rgb: np.ndarray,
    text_boxes: list[Box],
    protected_boxes: list[Box],
) -> dict:
    """Compute region-separated restoration and protection metrics for one page."""
    if clean_rgb.shape != restored_rgb.shape:
        raise ExternalBenchError(f"shape mismatch: {clean_rgb.shape} vs {restored_rgb.shape}")
    if clean_rgb.ndim != 3 or clean_rgb.shape[2] != 3:
        raise ExternalBenchError(f"expected HxWx3 RGB array, got {clean_rgb.shape}")

    h, w, _ = clean_rgb.shape
    clean_f = clean_rgb.astype(np.float64)
    out_f = restored_rgb.astype(np.float64)
    clean_gray = metrics.to_gray(clean_rgb)
    out_gray = metrics.to_gray(restored_rgb)

    clean_chroma = clean_f.max(axis=-1) - clean_f.min(axis=-1)
    out_chroma = out_f.max(axis=-1) - out_f.min(axis=-1)
    achromatic = clean_chroma <= 8.0
    invented_chroma_mae = float(out_chroma[achromatic].mean()) if achromatic.any() else None

    text_mask = _rasterize_boxes((h, w), text_boxes)
    prot_mask = _rasterize_boxes((h, w), protected_boxes) & ~text_mask

    text_ink = text_mask & (clean_gray < 180.0)
    text_bg = text_mask & (clean_gray >= 210.0)
    abs_gray_err = np.abs(clean_gray - out_gray)

    text_ink_mae = float(abs_gray_err[text_ink].mean()) if text_ink.any() else None
    text_bg_mae = float(abs_gray_err[text_bg].mean()) if text_bg.any() else None
    text_psnr_db = _masked_psnr(clean_f, out_f, text_mask)

    prot_psnr_db = _masked_psnr(clean_f, out_f, prot_mask)
    if prot_mask.any():
        prot_luma_delta = abs(float(clean_gray[prot_mask].mean() - out_gray[prot_mask].mean())) / 255.0
        prot_chroma_mae = float(np.abs(out_chroma[prot_mask] - clean_chroma[prot_mask]).mean())
    else:
        prot_luma_delta = None
        prot_chroma_mae = None

    return {
        "psnr_db": metrics.psnr(clean_rgb, restored_rgb),
        "ssim": metrics.ssim(clean_rgb, restored_rgb),
        "invented_chroma_mae": invented_chroma_mae,
        "text_psnr_db": text_psnr_db,
        "text_ink_mae": text_ink_mae,
        "text_bg_mae": text_bg_mae,
        "text_pixels": int(text_mask.sum()),
        "protected_psnr_db": prot_psnr_db,
        "protected_luma_delta": prot_luma_delta,
        "protected_chroma_mae": prot_chroma_mae,
        "protected_pixels": int(prot_mask.sum()),
    }


def _cli_args_for_method(method_id: str, models_dir: Path) -> tuple[bool, list[str]]:
    if method_id == "classical-1x":
        return False, ["--method", "classical", "--scale", "1x", "--region", "text-first"]
    if method_id == "classical-2x":
        return True, ["--method", "classical", "--scale", "2x", "--region", "text-first"]

    m1_name, m1_sha, m1_tile = OFFICIAL_MODELS["1x"]
    m2_name, m2_sha, m2_tile = OFFICIAL_MODELS["2x"]
    if method_id == "onnx-1x-aux-fp":
        return False, [
            "--method", "onnx", "--scale", "1x", "--region", "full-page",
            "--tile-size", str(m1_tile), "--model", str(models_dir / m1_name), "--model-sha256", m1_sha,
        ]
    if method_id == "onnx-1x-aux-tf":
        return False, [
            "--method", "onnx", "--scale", "1x", "--region", "text-first",
            "--tile-size", str(m1_tile), "--model", str(models_dir / m1_name), "--model-sha256", m1_sha,
        ]
    if method_id == "onnx-2x-fp":
        return True, [
            "--method", "onnx", "--scale", "2x", "--region", "full-page",
            "--tile-size", str(m2_tile), "--model", str(models_dir / m2_name), "--model-sha256", m2_sha,
        ]
    if method_id == "onnx-2x-tf":
        return True, [
            "--method", "onnx", "--scale", "2x", "--region", "text-first",
            "--tile-size", str(m2_tile), "--model", str(models_dir / m2_name), "--model-sha256", m2_sha,
        ]
    raise ExternalBenchError(f"unknown method: {method_id}")


def cli_restorer(cli_path: Path, models_dir: Path) -> RestorerFn:
    """Create a restorer callback invoking the release `doc-restoration` CLI."""
    if not cli_path.is_file():
        raise ExternalBenchError(f"doc-restoration CLI not found: {cli_path}")
    for name, _sha, _tile in OFFICIAL_MODELS.values():
        model_path = models_dir / name
        if not model_path.is_file():
            raise ExternalBenchError(f"official ONNX model not found: {model_path}")

    def _run(method_id: str, degraded_png: Path, degraded_lr_png: Path, out_png: Path) -> float:
        if method_id == "identity":
            shutil.copyfile(degraded_png, out_png)
            return 0.0
        use_lr, extra = _cli_args_for_method(method_id, models_dir)
        src = degraded_lr_png if use_lr else degraded_png
        cmd = [str(cli_path), "restore", str(src), "-o", str(out_png), *extra]
        t0 = time.perf_counter()
        res = subprocess.run(cmd, check=False, capture_output=True, text=True)
        elapsed_ms = (time.perf_counter() - t0) * 1000.0
        if res.returncode != 0:
            raise ExternalBenchError(
                f"CLI failed ({res.returncode}) for {method_id}: {res.stderr.strip()}"
            )
        return elapsed_ms

    return _run


def _mean_defined(values: list[float | None]) -> float | None:
    defined = [float(v) for v in values if v is not None]
    if not defined:
        return None
    val = float(np.mean(defined))
    if not math.isfinite(val):
        raise ExternalBenchError(f"non-finite aggregate value: {val}")
    return val


def _fmt_opt(val: float | None, digits: int = 2) -> str:
    if val is None:
        return "-"
    return f"{val:.{digits}f}"


def _render_report_md(report: dict) -> str:
    lines = [
        f"# 外部ゼロショットベンチマーク結果: {report['dataset']}",
        "",
        f"- 対象頁数: {report['pages']}",
        f"- 劣化 seed: {report['seed']}",
        "- モデル: 凍結 v0.1.0（外部データセットでのチューニングなし）",
        "",
        "| 方式 | PSNR (dB) | SSIM | 文字 PSNR (dB) | 文字インク MAE | 文字背景 MAE | 保護 PSNR (dB) | 保護輝度差 | 保護彩度 MAE | 人工彩色 MAE | 時間中央値 (ms) |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for method_id in report["methods"]:
        agg = report["summary"][method_id]
        lines.append(
            f"| `{method_id}` | {_fmt_opt(agg['psnr_db'], 2)} | {_fmt_opt(agg['ssim'], 4)} "
            f"| {_fmt_opt(agg['text_psnr_db'], 2)} | {_fmt_opt(agg['text_ink_mae'], 2)} "
            f"| {_fmt_opt(agg['text_bg_mae'], 2)} | {_fmt_opt(agg['protected_psnr_db'], 2)} "
            f"| {_fmt_opt(agg['protected_luma_delta'], 4)} | {_fmt_opt(agg['protected_chroma_mae'], 2)} "
            f"| {_fmt_opt(agg['invented_chroma_mae'], 2)} | {_fmt_opt(agg['elapsed_ms_median'], 1)} |"
        )
    lines.append("")
    return "\n".join(lines)


def evaluate_external_benchmark(
    samples: list[ExternalSample],
    methods: tuple[str, ...] | list[str],
    restorer_fn: RestorerFn,
    out_dir: Path,
    *,
    dataset_name: str,
    seed: int = 20261224,
    repo_root: Path | None = None,
) -> dict:
    """Run zero-shot evaluation across `samples` and `methods` and save reports outside Git."""
    if not samples:
        raise ExternalBenchError("cannot evaluate zero samples")
    if not methods:
        raise ExternalBenchError("cannot evaluate zero methods")

    root_out = ensure_external_dir(out_dir, repo_root)
    root_out.mkdir(parents=True, exist_ok=True)

    per_method_pages: dict[str, list[dict]] = {m: [] for m in methods}
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        for idx, sample in enumerate(samples):
            with Image.open(sample.image_path) as im:
                clean_even, degraded, degraded_lr = degrade_for_zero_shot(im, seed + idx)
            ew, eh = clean_even.size
            # Clamp boxes to even-cropped bounds.
            t_boxes = [
                b for (x0, y0, x1, y1) in sample.text_boxes
                if (b := _clamp_box(x0, y0, x1, y1, ew, eh)) is not None
            ]
            p_boxes = [
                b for (x0, y0, x1, y1) in sample.protected_boxes
                if (b := _clamp_box(x0, y0, x1, y1, ew, eh)) is not None
            ]
            deg_png = tmp / f"{sample.sample_id}-deg.png"
            lr_png = tmp / f"{sample.sample_id}-lr.png"
            degraded.save(deg_png, format="PNG")
            degraded_lr.save(lr_png, format="PNG")
            clean_arr = np.asarray(clean_even, dtype=np.uint8)

            for method_id in methods:
                out_png = tmp / f"{sample.sample_id}-{method_id}.png"
                elapsed_ms = float(restorer_fn(method_id, deg_png, lr_png, out_png))
                with Image.open(out_png) as rim:
                    restored_arr = np.asarray(rim.convert("RGB"), dtype=np.uint8)
                page_scores = score_page(clean_arr, restored_arr, t_boxes, p_boxes)
                page_scores["sample_id"] = sample.sample_id
                page_scores["width"] = ew
                page_scores["height"] = eh
                page_scores["elapsed_ms"] = elapsed_ms
                per_method_pages[method_id].append(page_scores)

    summary: dict[str, dict] = {}
    metric_keys = (
        "psnr_db",
        "ssim",
        "invented_chroma_mae",
        "text_psnr_db",
        "text_ink_mae",
        "text_bg_mae",
        "protected_psnr_db",
        "protected_luma_delta",
        "protected_chroma_mae",
    )
    for method_id in methods:
        entries = per_method_pages[method_id]
        agg = {key: _mean_defined([e[key] for e in entries]) for key in metric_keys}
        agg["elapsed_ms_median"] = float(np.median([e["elapsed_ms"] for e in entries]))
        agg["pages"] = len(entries)
        agg["text_pixels_total"] = sum(e["text_pixels"] for e in entries)
        agg["protected_pixels_total"] = sum(e["protected_pixels"] for e in entries)
        summary[method_id] = agg

    report = {
        "schemaVersion": 1,
        "dataset": dataset_name,
        "pages": len(samples),
        "seed": seed,
        "methods": list(methods),
        "summary": summary,
        "per_page": per_method_pages,
    }
    (root_out / "report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    (root_out / "report.md").write_text(_render_report_md(report), encoding="utf-8")
    return report
