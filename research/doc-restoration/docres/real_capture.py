"""PBI-32: Rights-clean small real-capture evaluation ledger, audit, alignment, and scoring.

Uses only Python stdlib, numpy, and Pillow (zero warnings under `-W error`).
Actual capture images must live outside Git or under `.gitignore`d `<repo>/eval-local/`.
"""

from __future__ import annotations

import json
import math
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image

from . import external_bench, metrics
from .fonts import sha256_file

LEDGER_SCHEMA = "docres.real_capture_ledger.v1"
REQUIRED_ENTRY_KEYS = (
    "capture_id",
    "source_page_id",
    "device_type",
    "dpi",
    "lighting",
    "skew_deg",
    "compression",
    "captured_date",
    "rights_attestation",
    "clean_gt_relpath",
    "clean_gt_sha256",
    "capture_relpath",
    "capture_sha256",
)


class RealCaptureError(ValueError):
    """Raised when a real-capture ledger, location, hash, or input is invalid."""


def _detect_repo_root() -> Path | None:
    here = Path(__file__).resolve()
    for parent in here.parents:
        if (parent / ".git").exists():
            return parent
    return None


def ensure_real_capture_dir(path: Path, repo_root: Path | None = None) -> Path:
    """Allow directories outside the Git repo or under `.gitignore`d `<repo>/eval-local/`."""
    resolved = path.expanduser().resolve()
    root = repo_root.resolve() if repo_root is not None else _detect_repo_root()
    if root is None:
        return resolved
    eval_local = (root / "eval-local").resolve()
    if resolved == eval_local or eval_local in resolved.parents:
        return resolved
    if resolved == root or root in resolved.parents:
        raise RealCaptureError(
            f"real-capture images must live outside Git or under eval-local/: {resolved}"
        )
    return resolved


def audit_real_capture_ledger(root: Path, repo_root: Path | None = None) -> dict:
    """Validate `ledger.json` schema, rights attestation, and SHA-256 of every file."""
    checked_root = ensure_real_capture_dir(root, repo_root)
    ledger_path = checked_root / "ledger.json"
    if not ledger_path.is_file():
        raise RealCaptureError(f"missing ledger.json under {checked_root}")
    data = json.loads(ledger_path.read_text(encoding="utf-8"))
    if data.get("schema") != LEDGER_SCHEMA:
        raise RealCaptureError(f"unexpected ledger schema: {data.get('schema')!r} (expected {LEDGER_SCHEMA!r})")
    entries = data.get("entries")
    if not isinstance(entries, list) or not entries:
        raise RealCaptureError("ledger entries must be a non-empty list")

    seen_ids: set[str] = set()
    verified: list[dict] = []
    for i, entry in enumerate(entries):
        if not isinstance(entry, dict):
            raise RealCaptureError(f"entry[{i}] must be a dict")
        missing = [k for k in REQUIRED_ENTRY_KEYS if k not in entry]
        if missing:
            raise RealCaptureError(f"entry[{i}] missing keys: {missing}")
        cid = str(entry["capture_id"]).strip()
        if not cid or cid in seen_ids:
            raise RealCaptureError(f"invalid or duplicate capture_id: {cid!r}")
        seen_ids.add(cid)
        if not str(entry["rights_attestation"]).strip():
            raise RealCaptureError(f"entry {cid}: rights_attestation must be non-empty")

        for rel_key, sha_key in (("clean_gt_relpath", "clean_gt_sha256"), ("capture_relpath", "capture_sha256")):
            rel = str(entry[rel_key])
            fpath = (checked_root / rel).resolve()
            if checked_root not in fpath.parents:
                raise RealCaptureError(f"entry {cid}: path escapes ledger root: {rel}")
            if not fpath.is_file():
                raise RealCaptureError(f"entry {cid}: missing file {rel}")
            actual = sha256_file(fpath)
            expected = str(entry[sha_key]).strip().lower()
            if actual != expected:
                raise RealCaptureError(
                    f"entry {cid}: SHA-256 mismatch for {rel} (expected {expected}, got {actual})"
                )
        verified.append(entry)

    return {
        "schema": LEDGER_SCHEMA,
        "count": len(verified),
        "conditions": sorted({str(e["device_type"]) for e in verified}),
        "entries": verified,
    }


def _crop_shift(arr: np.ndarray, dx: int, dy: int, h: int, w: int) -> np.ndarray:
    pad_y0, pad_y1 = max(0, dy), max(0, -dy)
    pad_x0, pad_x1 = max(0, dx), max(0, -dx)
    src_y0, src_y1 = max(0, -dy), h - max(0, dy)
    src_x0, src_x1 = max(0, -dx), w - max(0, dx)
    out = np.empty_like(arr)
    out[...] = 255
    out[pad_y0:h - pad_y1, pad_x0:w - pad_x1] = arr[src_y0:src_y1, src_x0:src_x1]
    return out


def align_capture_to_gt(
    capture_rgb: np.ndarray,
    gt_rgb: np.ndarray,
    *,
    max_shift: int = 8,
) -> tuple[np.ndarray, dict]:
    """Resize capture to GT dimensions and align integer `(dx, dy)` translation by inner gray MSE."""
    if max_shift < 0:
        raise RealCaptureError(f"max_shift must be >= 0, got {max_shift}")
    h, w, _ = gt_rgb.shape
    if capture_rgb.shape[:2] != (h, w):
        with Image.fromarray(capture_rgb) as im:
            resized = np.asarray(im.resize((w, h), Image.Resampling.BICUBIC), dtype=np.uint8)
    else:
        resized = capture_rgb.copy()

    gt_g = metrics.to_gray(gt_rgb)
    cap_g = metrics.to_gray(resized)
    m = min(max_shift, h // 4, w // 4)
    gt_inner = gt_g[m:h - m, m:w - m] if m > 0 else gt_g
    pre_mse = float(np.mean((gt_inner - (cap_g[m:h - m, m:w - m] if m > 0 else cap_g)) ** 2))

    best_dx, best_dy, best_mse = 0, 0, pre_mse
    for dy in range(-m, m + 1):
        for dx in range(-m, m + 1):
            shifted_g = cap_g[m - dy:h - m - dy, m - dx:w - m - dx] if m > 0 else cap_g
            mse = float(np.mean((gt_inner - shifted_g) ** 2))
            if mse < best_mse:
                best_mse = mse
                best_dx, best_dy = dx, dy

    aligned = _crop_shift(resized, best_dx, best_dy, h, w) if (best_dx or best_dy) else resized
    return aligned, {
        "dx": best_dx,
        "dy": best_dy,
        "pre_rmse": math.sqrt(pre_mse),
        "post_rmse": math.sqrt(best_mse),
    }


def _render_report_md(report: dict) -> str:
    lines = [
        "# PBI-32 実写評価セット 計測レポート（合成 test 分離）",
        "",
        f"- 対象サンプル数: {report['count']}",
        f"- 取り込み機器種別: {', '.join(report['conditions'])}",
        "- 位置合わせ: 整数並進探索（限界: 射影歪み・強回転は非対応）",
        "",
        "| 方式 | PSNR (dB) | SSIM | 人工彩色 MAE | 時間中央値 (ms) |",
        "|---|---:|---:|---:|---:|",
    ]
    for m in report["methods"]:
        s = report["summary"][m]
        inv = "-" if s["invented_chroma_mae"] is None else f"{s['invented_chroma_mae']:.2f}"
        lines.append(
            f"| `{m}` | {s['psnr_db']:.2f} | {s['ssim']:.4f} | {inv} | {s['elapsed_ms_median']:.1f} |"
        )
    lines.append("")
    return "\n".join(lines)


def evaluate_real_capture_set(
    root: Path,
    methods: list[str] | tuple[str, ...],
    restorer_fn,
    out_dir: Path,
    *,
    max_shift: int = 8,
    repo_root: Path | None = None,
) -> dict:
    """Audit ledger, align captures to clean GT, and evaluate methods outside synthetic test."""
    audited = audit_real_capture_ledger(root, repo_root=repo_root)
    checked_root = ensure_real_capture_dir(root, repo_root)
    checked_out = ensure_real_capture_dir(out_dir, repo_root)
    checked_out.mkdir(parents=True, exist_ok=True)

    per_method: dict[str, list[dict]] = {m: [] for m in methods}
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        for entry in audited["entries"]:
            cid = entry["capture_id"]
            with Image.open(checked_root / entry["clean_gt_relpath"]) as gim:
                gt_rgb = np.asarray(gim.convert("RGB"), dtype=np.uint8)
            with Image.open(checked_root / entry["capture_relpath"]) as cim:
                cap_rgb = np.asarray(cim.convert("RGB"), dtype=np.uint8)

            aligned_rgb, align_info = align_capture_to_gt(cap_rgb, gt_rgb, max_shift=max_shift)
            h, w, _ = aligned_rgb.shape
            ew, eh = w - (w % 2), h - (h % 2)
            gt_even = gt_rgb[:eh, :ew]
            cap_even = aligned_rgb[:eh, :ew]

            deg_png = tmp / f"{cid}-cap.png"
            lr_png = tmp / f"{cid}-lr.png"
            Image.fromarray(cap_even).save(deg_png, format="PNG")
            Image.fromarray(cap_even).resize((ew // 2, eh // 2), Image.BOX).save(lr_png, format="PNG")

            for m in methods:
                out_png = tmp / f"{cid}-{m}.png"
                elapsed_ms = float(restorer_fn(m, deg_png, lr_png, out_png))
                with Image.open(out_png) as rim:
                    out_arr = np.asarray(rim.convert("RGB"), dtype=np.uint8)
                score = external_bench.score_page(gt_even, out_arr, [], [])
                score["capture_id"] = cid
                score["elapsed_ms"] = elapsed_ms
                score["alignment"] = align_info
                per_method[m].append(score)

    summary = {}
    for m in methods:
        rows = per_method[m]
        inv_vals = [r["invented_chroma_mae"] for r in rows if r["invented_chroma_mae"] is not None]
        summary[m] = {
            "psnr_db": float(np.mean([r["psnr_db"] for r in rows])),
            "ssim": float(np.mean([r["ssim"] for r in rows])),
            "invented_chroma_mae": float(np.mean(inv_vals)) if inv_vals else None,
            "elapsed_ms_median": float(np.median([r["elapsed_ms"] for r in rows])),
        }

    report = {
        "schemaVersion": 1,
        "count": audited["count"],
        "conditions": audited["conditions"],
        "methods": list(methods),
        "summary": summary,
        "per_capture": per_method,
    }
    (checked_out / "report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    (checked_out / "report.md").write_text(_render_report_md(report), encoding="utf-8")
    return report
