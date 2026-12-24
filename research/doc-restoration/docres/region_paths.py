"""PBI-31: Region-limited restoration and vertical 90-degree rotation path evaluation.

Uses only Python stdlib, numpy, and Pillow (zero warnings under `-W error`).
Reuses `external_bench` for repo-path safety, CLI invocation, and region-separated scoring.
"""

from __future__ import annotations

import json
import math
import tempfile
import time
from collections.abc import Callable
from pathlib import Path

import numpy as np
from PIL import Image

from . import external_bench, metrics

Box = tuple[int, int, int, int]
VALID_PATHS: tuple[str, ...] = ("full_page", "region_limited", "vertical_rotated")


class RegionPathError(ValueError):
    """Raised when region/vertical restoration inputs or paths are invalid."""


def _clamp_box(box: Box, shape: tuple[int, int]) -> Box | None:
    h, w = shape
    x0 = max(0, min(w, int(box[0])))
    y0 = max(0, min(h, int(box[1])))
    x1 = max(0, min(w, int(box[2])))
    y1 = max(0, min(h, int(box[3])))
    if x1 <= x0 or y1 <= y0:
        return None
    return (x0, y0, x1, y1)


def dynamic_pad_box(box: Box, shape: tuple[int, int], pad: int = 12, multiple: int = 16) -> Box:
    """Expand `box` by `pad` px and round dimensions up to a multiple of `multiple` within image bounds."""
    if pad < 0 or multiple < 1:
        raise RegionPathError(f"invalid pad={pad} or multiple={multiple}")
    h, w = shape
    clamped = _clamp_box(box, shape)
    if clamped is None:
        raise RegionPathError(f"empty box {box} for shape {shape}")
    x0 = max(0, clamped[0] - pad)
    y0 = max(0, clamped[1] - pad)
    x1 = min(w, clamped[2] + pad)
    y1 = min(h, clamped[3] + pad)

    bw = x1 - x0
    bh = y1 - y0
    tw = min(w, int(math.ceil(bw / multiple) * multiple))
    th = min(h, int(math.ceil(bh / multiple) * multiple))
    extra_w = tw - bw
    extra_h = th - bh
    x0 = max(0, x0 - extra_w // 2)
    x1 = min(w, x0 + tw)
    x0 = max(0, x1 - tw)
    y0 = max(0, y0 - extra_h // 2)
    y1 = min(h, y0 + th)
    y0 = max(0, y1 - th)
    return (x0, y0, x1, y1)


def group_boxes_by_aspect(boxes: list[Box], ratio_tol: float = 1.5) -> list[list[Box]]:
    """Cluster boxes whose aspect ratios (`w / h`) stay within `ratio_tol`."""
    if ratio_tol < 1.0:
        raise RegionPathError(f"ratio_tol must be >= 1.0, got {ratio_tol}")
    groups: list[tuple[float, list[Box]]] = []
    for box in boxes:
        w = max(1, box[2] - box[0])
        h = max(1, box[3] - box[1])
        ratio = w / h
        placed = False
        for rep_ratio, items in groups:
            hi = max(ratio, rep_ratio)
            lo = min(ratio, rep_ratio)
            if hi / lo <= ratio_tol:
                items.append(box)
                placed = True
                break
        if not placed:
            groups.append((ratio, [box]))
    return [items for _rep, items in groups]


def feather_mask(box: Box, shape: tuple[int, int], feather_px: int = 6) -> np.ndarray:
    """Create a `[0, 1]` float32 feather mask inside `box` with smooth linear ramps at edges."""
    if feather_px < 0:
        raise RegionPathError(f"feather_px must be >= 0, got {feather_px}")
    mask = np.zeros(shape, dtype=np.float32)
    clamped = _clamp_box(box, shape)
    if clamped is None:
        return mask
    x0, y0, x1, y1 = clamped
    bh, bw = y1 - y0, x1 - x0
    if feather_px == 0:
        mask[y0:y1, x0:x1] = 1.0
        return mask

    yy = np.arange(bh, dtype=np.float32)
    xx = np.arange(bw, dtype=np.float32)
    dist_y = np.minimum(yy + 1.0, bh - yy)
    dist_x = np.minimum(xx + 1.0, bw - xx)
    ramp_y = np.clip(dist_y / float(feather_px), 0.0, 1.0)
    ramp_x = np.clip(dist_x / float(feather_px), 0.0, 1.0)
    mask[y0:y1, x0:x1] = np.outer(ramp_y, ramp_x)
    return mask


def feather_composite(base_rgb: np.ndarray, restored_rgb: np.ndarray, mask: np.ndarray) -> np.ndarray:
    """Blend `base_rgb` and `restored_rgb` using `mask` in `[0, 1]` (weights sum strictly to 1.0)."""
    if base_rgb.shape != restored_rgb.shape:
        raise RegionPathError(f"shape mismatch: {base_rgb.shape} vs {restored_rgb.shape}")
    if mask.shape != base_rgb.shape[:2]:
        raise RegionPathError(f"mask shape {mask.shape} does not match image {base_rgb.shape[:2]}")
    alpha = np.clip(mask.astype(np.float32), 0.0, 1.0)[..., None]
    base_w = 1.0 - alpha
    blended = base_rgb.astype(np.float32) * base_w + restored_rgb.astype(np.float32) * alpha
    return np.clip(np.rint(blended), 0, 255).astype(np.uint8)


def detect_fallback_boxes(rgb: np.ndarray, min_ink_ratio: float = 0.005, max_ink_ratio: float = 0.45) -> list[Box]:
    """Simple pure-numpy ink-projection detector for fallback when metadata boxes are absent.

    Returns `[]` on blank, uniform, or dense full-photo pages so callers safely fall back.
    """
    gray = metrics.to_gray(rgb)
    # Use a conservative adaptive threshold relative to page paper brightness.
    paper = float(np.percentile(gray, 90))
    if paper < 120.0:
        return []
    ink = gray < (paper - 45.0)
    overall = float(ink.mean())
    if overall < min_ink_ratio or overall > max_ink_ratio:
        return []

    row_counts = ink.sum(axis=1)
    active_rows = row_counts >= max(2, int(rgb.shape[1] * 0.01))
    boxes: list[Box] = []
    h, w = gray.shape
    y = 0
    while y < h:
        if not active_rows[y]:
            y += 1
            continue
        y0 = y
        while y < h and active_rows[y]:
            y += 1
        y1 = y
        if y1 - y0 < 6:
            continue
        col_counts = ink[y0:y1, :].sum(axis=0)
        xs = np.where(col_counts > 0)[0]
        if xs.size == 0:
            continue
        boxes.append((int(xs[0]), y0, int(xs[-1]) + 1, y1))
    return boxes


def _is_vertical_box(box: Box, explicit_flag: bool | None) -> bool:
    if explicit_flag is not None:
        return bool(explicit_flag)
    bw = box[2] - box[0]
    bh = box[3] - box[1]
    return bh > bw * 1.2


def restore_with_path(
    path_name: str,
    degraded_rgb: np.ndarray,
    boxes: list[Box],
    is_vertical_flags: list[bool | None] | None,
    restore_crop_fn: Callable[[np.ndarray], np.ndarray],
    *,
    min_confidence: float = 0.2,
    confidence: float = 1.0,
    feather_px: int = 6,
    pad: int = 12,
    multiple: int = 16,
) -> tuple[np.ndarray, dict]:
    """Restore one page using `full_page`, `region_limited`, or `vertical_rotated`."""
    if path_name not in VALID_PATHS:
        raise RegionPathError(f"unknown path_name {path_name!r} (expected one of {VALID_PATHS})")
    h, w, _ = degraded_rgb.shape

    if path_name == "full_page":
        out = restore_crop_fn(degraded_rgb)
        if out.shape != degraded_rgb.shape:
            raise RegionPathError(f"full_page output shape mismatch: {out.shape} vs {degraded_rgb.shape}")
        return out, {
            "path": path_name,
            "fallback_triggered": False,
            "fallback_reason": None,
            "regions_processed": 1,
            "vertical_rotated_count": 0,
        }

    if confidence < min_confidence:
        return degraded_rgb.copy(), {
            "path": path_name,
            "fallback_triggered": True,
            "fallback_reason": f"confidence {confidence:.3f} < {min_confidence:.3f}",
            "regions_processed": 0,
            "vertical_rotated_count": 0,
        }

    valid_boxes: list[tuple[Box, bool | None]] = []
    flags = is_vertical_flags if is_vertical_flags is not None else [None] * len(boxes)
    if len(flags) != len(boxes):
        raise RegionPathError("is_vertical_flags length must match boxes length")
    for b, f in zip(boxes, flags):
        clamped = _clamp_box(b, (h, w))
        if clamped is not None:
            valid_boxes.append((clamped, f))

    if not valid_boxes:
        return degraded_rgb.copy(), {
            "path": path_name,
            "fallback_triggered": True,
            "fallback_reason": "no_text_boxes",
            "regions_processed": 0,
            "vertical_rotated_count": 0,
        }

    canvas = degraded_rgb.copy()
    mask_acc = np.zeros((h, w), dtype=np.float32)
    restored_acc = degraded_rgb.astype(np.float32).copy()
    rotated_count = 0

    for box, flag in valid_boxes:
        padded = dynamic_pad_box(box, (h, w), pad=pad, multiple=multiple)
        px0, py0, px1, py1 = padded
        crop = degraded_rgb[py0:py1, px0:px1]
        use_rot = path_name == "vertical_rotated" and _is_vertical_box(box, flag)
        if use_rot:
            rot_in = np.asarray(Image.fromarray(crop).transpose(Image.Transpose.ROTATE_90))
            rot_out = restore_crop_fn(rot_in)
            if rot_out.shape != rot_in.shape:
                raise RegionPathError(f"rotated crop shape mismatch: {rot_out.shape} vs {rot_in.shape}")
            crop_out = np.asarray(Image.fromarray(rot_out).transpose(Image.Transpose.ROTATE_270))
            rotated_count += 1
        else:
            crop_out = restore_crop_fn(crop)
        if crop_out.shape != crop.shape:
            raise RegionPathError(f"crop output shape mismatch: {crop_out.shape} vs {crop.shape}")

        local_mask = feather_mask(
            (box[0] - px0, box[1] - py0, box[2] - px0, box[3] - py0),
            (py1 - py0, px1 - px0),
            feather_px=feather_px,
        )
        sub_acc = mask_acc[py0:py1, px0:px1]
        take = local_mask > sub_acc
        sub_res = restored_acc[py0:py1, px0:px1]
        sub_res[take] = crop_out[take].astype(np.float32)
        np.maximum(sub_acc, local_mask, out=sub_acc)

    out = feather_composite(canvas, np.clip(np.rint(restored_acc), 0, 255).astype(np.uint8), mask_acc)
    return out, {
        "path": path_name,
        "fallback_triggered": False,
        "fallback_reason": None,
        "regions_processed": len(valid_boxes),
        "vertical_rotated_count": rotated_count,
    }


def _mean_opt(vals: list[float | None]) -> float | None:
    xs = [float(v) for v in vals if v is not None]
    return float(np.mean(xs)) if xs else None


def _fmt_opt(val: float | None, digits: int = 2) -> str:
    return "-" if val is None else f"{val:.{digits}f}"


def _render_region_report_md(report: dict) -> str:
    lines = [
        f"# PBI-31 領域限定・縦書き回転経路 比較レポート ({report['split']})",
        "",
        f"- 対象頁数: {report['pages']}（うち縦書き行あり: {report['vertical_pages']} 頁）",
        f"- 推論方式: `{report['method_id']}`",
        "",
        "## 全体集計",
        "",
        "| 経路 | PSNR (dB) | SSIM | 文字 PSNR | インク MAE | 背景 MAE | 保護 PSNR | 保護輝度差 | 人工彩色 | フォールバック | 時間中央値 (ms) |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for path_name in VALID_PATHS:
        s = report["summary"][path_name]
        lines.append(
            f"| `{path_name}` | {_fmt_opt(s['psnr_db'], 2)} | {_fmt_opt(s['ssim'], 4)} "
            f"| {_fmt_opt(s['text_psnr_db'], 2)} | {_fmt_opt(s['text_ink_mae'], 2)} "
            f"| {_fmt_opt(s['text_bg_mae'], 2)} | {_fmt_opt(s['protected_psnr_db'], 2)} "
            f"| {_fmt_opt(s['protected_luma_delta'], 4)} | {_fmt_opt(s['invented_chroma_mae'], 2)} "
            f"| {s['fallback_count']} | {_fmt_opt(s['elapsed_ms_median'], 1)} |"
        )
    if report["vertical_pages"] > 0:
        lines.extend(
            [
                "",
                "## 縦書き頁サブセット集計",
                "",
                "| 経路 | PSNR (dB) | SSIM | 文字 PSNR | インク MAE | 回転適用数 | 時間中央値 (ms) |",
                "|---|---:|---:|---:|---:|---:|---:|",
            ]
        )
        for path_name in VALID_PATHS:
            s = report["vertical_summary"][path_name]
            lines.append(
                f"| `{path_name}` | {_fmt_opt(s['psnr_db'], 2)} | {_fmt_opt(s['ssim'], 4)} "
                f"| {_fmt_opt(s['text_psnr_db'], 2)} | {_fmt_opt(s['text_ink_mae'], 2)} "
                f"| {s['vertical_rotated_total']} | {_fmt_opt(s['elapsed_ms_median'], 1)} |"
            )
    lines.append("")
    return "\n".join(lines)


def evaluate_three_paths(
    dataset_dir: Path,
    split: str,
    cli_path: Path,
    models_dir: Path,
    out_dir: Path,
    *,
    method_id: str = "onnx-1x-aux-fp",
    limit: int = 20,
    repo_root: Path | None = None,
) -> dict:
    """Compare `full_page`, `region_limited`, and `vertical_rotated` on a synthetic split."""
    if split == "test":
        raise RegionPathError("refusing sealed test split for PBI-31 research comparison")
    if method_id not in ("classical-1x", "onnx-1x-aux-fp", "onnx-1x-aux-tf"):
        raise RegionPathError(f"region benchmark supports 1x methods only, got {method_id!r}")

    root_out = external_bench.ensure_external_dir(out_dir, repo_root)
    root_out.mkdir(parents=True, exist_ok=True)
    meta_files = sorted((dataset_dir / "meta").glob(f"{split}-*.json"))[:limit]
    if not meta_files:
        raise RegionPathError(f"no meta JSON files found for split={split!r} in {dataset_dir}")

    restorer = external_bench.cli_restorer(cli_path, models_dir)
    per_path: dict[str, list[dict]] = {p: [] for p in VALID_PATHS}
    vertical_page_ids: set[str] = set()

    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        counter = [0]

        def _restore_crop(crop_rgb: np.ndarray) -> np.ndarray:
            counter[0] += 1
            in_png = tmp / f"crop-in-{counter[0]}.png"
            out_png = tmp / f"crop-out-{counter[0]}.png"
            Image.fromarray(crop_rgb).save(in_png, format="PNG")
            restorer(method_id, in_png, in_png, out_png)
            with Image.open(out_png) as out_im:
                return np.asarray(out_im.convert("RGB"), dtype=np.uint8)

        for meta_path in meta_files:
            meta = json.loads(meta_path.read_text(encoding="utf-8"))
            page_id = meta["page_id"]
            with Image.open(dataset_dir / "clean" / f"{page_id}.png") as cim:
                clean_rgb = np.asarray(cim.convert("RGB"), dtype=np.uint8)
            with Image.open(dataset_dir / "degraded" / f"{page_id}.png") as dim:
                deg_rgb = np.asarray(dim.convert("RGB"), dtype=np.uint8)

            lines_meta = meta.get("lines") or []
            t_boxes = [tuple(int(v) for v in ln["bbox"]) for ln in lines_meta if "bbox" in ln]
            v_flags = [bool(ln.get("vertical", False)) for ln in lines_meta if "bbox" in ln]
            p_boxes = [
                tuple(int(v) for v in r["bbox"])
                for r in (meta.get("protected_regions") or [])
                if "bbox" in r
            ]
            if any(v_flags):
                vertical_page_ids.add(page_id)

            for path_name in VALID_PATHS:
                t0 = time.perf_counter()
                out_rgb, info = restore_with_path(
                    path_name, deg_rgb, t_boxes, v_flags, _restore_crop
                )
                elapsed_ms = (time.perf_counter() - t0) * 1000.0
                score = external_bench.score_page(clean_rgb, out_rgb, t_boxes, p_boxes)
                score["page_id"] = page_id
                score["is_vertical_page"] = page_id in vertical_page_ids
                score["elapsed_ms"] = elapsed_ms
                score.update(info)
                per_path[path_name].append(score)

    keys = (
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

    def _agg(entries: list[dict]) -> dict:
        if not entries:
            return {}
        d = {k: _mean_opt([e[k] for e in entries]) for k in keys}
        d["elapsed_ms_median"] = float(np.median([e["elapsed_ms"] for e in entries]))
        d["fallback_count"] = sum(1 for e in entries if e["fallback_triggered"])
        d["vertical_rotated_total"] = sum(int(e["vertical_rotated_count"]) for e in entries)
        return d

    summary = {p: _agg(per_path[p]) for p in VALID_PATHS}
    vertical_summary = {
        p: _agg([e for e in per_path[p] if e["is_vertical_page"]]) for p in VALID_PATHS
    }
    report = {
        "schemaVersion": 1,
        "split": split,
        "method_id": method_id,
        "pages": len(meta_files),
        "vertical_pages": len(vertical_page_ids),
        "summary": summary,
        "vertical_summary": vertical_summary,
        "per_page": per_path,
    }
    (root_out / "report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    (root_out / "report.md").write_text(_render_region_report_md(report), encoding="utf-8")
    return report
