"""Training-data access with a hard split guard (NumPy only)."""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

from .audit import audit_dataset

# Only these splits may be read for model fitting and selection. The test split stays
# sealed until the full evaluation, so no loader in this module will return it.
TRAINABLE_SPLITS = ("train", "val")


class DataError(RuntimeError):
    pass


@dataclass(frozen=True)
class Pair:
    page_id: str
    family: str
    degraded: np.ndarray  # HxWx3 float32 in [0, 1] (LR when scale == 2)
    clean: np.ndarray     # (H*scale)x(W*scale)x3 float32 in [0, 1]
    ink: np.ndarray       # (H*scale)x(W*scale) bool, True where the clean page has dark ink
    protection: np.ndarray | None = None  # optional (H*scale)x(W*scale) bool
    holes: np.ndarray | None = None       # optional (H*scale)x(W*scale) bool, enclosed white holes


def compute_enclosed_holes(ink: np.ndarray) -> np.ndarray:
    """Return bool mask of 4-connected white regions strictly enclosed by `ink`."""
    h, w = ink.shape
    if h == 0 or w == 0:
        return np.zeros((h, w), dtype=bool)
    padded = Image.new("L", (w + 2, h + 2), 0)
    padded.paste(Image.fromarray(ink.astype(np.uint8) * 255), (1, 1))
    ImageDraw.floodfill(padded, (0, 0), 128)
    interior = np.asarray(padded)[1:-1, 1:-1] == 0
    return interior & (~ink)


def _read(path: Path) -> np.ndarray:
    with Image.open(path) as im:
        return np.asarray(im.convert("RGB"), dtype=np.float32) / 255.0


def _read_mask(path: Path) -> np.ndarray:
    with Image.open(path) as im:
        return np.asarray(im.convert("L")) > 0


def _downsample_2x(arr: np.ndarray) -> np.ndarray:
    h, w, _ = arr.shape
    return arr.reshape(h // 2, 2, w // 2, 2, 3).mean(axis=(1, 3)).astype(np.float32)


def load_pairs(dataset: Path, split: str, limit: int | None = None, scale: int = 1) -> list[Pair]:
    if scale not in (1, 2):
        raise DataError(f"unsupported scale {scale!r}; expected 1 or 2")
    if split not in TRAINABLE_SPLITS:
        raise DataError(f"split {split!r} is not readable for training; allowed: {list(TRAINABLE_SPLITS)}")
    problems = audit_dataset(dataset)
    if problems:
        raise DataError("dataset audit failed: " + "; ".join(problems[:3]))
    manifest = json.loads((dataset / "manifest.json").read_text(encoding="utf-8"))
    pairs = []
    for entry in sorted((e for e in manifest["pages"] if e["split"] == split), key=lambda e: e["page_id"]):
        if limit is not None and len(pairs) >= limit:
            break
        meta = json.loads((dataset / entry["meta_path"]).read_text(encoding="utf-8"))
        if meta["split"] != split:
            raise DataError(f"{entry['page_id']}: metadata split {meta['split']!r} differs from manifest")
        if meta["degradation"]["params"]["rotation_deg"]:
            # Rotated pages are not pixel-aligned with the clean page; they are evaluation-only.
            raise DataError(f"{entry['page_id']}: rotated degradation cannot be used as a training pair")
        clean = _read(dataset / meta["files"]["clean_png"]["path"])
        if scale == 1:
            degraded = _read(dataset / meta["files"]["degraded_png"]["path"])
            if clean.shape != degraded.shape:
                raise DataError(f"{entry['page_id']}: clean and degraded sizes differ")
        else:
            h, w, _ = clean.shape
            if h % 2 or w % 2:
                raise DataError(f"{entry['page_id']}: clean dimensions {clean.shape[:2]} must be even for scale=2")
            if "degraded_lr_png" in meta["files"]:
                degraded = _read(dataset / meta["files"]["degraded_lr_png"]["path"])
                if degraded.shape != (h // 2, w // 2, 3):
                    raise DataError(f"{entry['page_id']}: degraded_lr size {degraded.shape} does not match half of {clean.shape}")
            else:
                hr_deg = _read(dataset / meta["files"]["degraded_png"]["path"])
                if hr_deg.shape != clean.shape:
                    raise DataError(f"{entry['page_id']}: clean and degraded sizes differ")
                degraded = _downsample_2x(hr_deg)
        protection = _read_mask(dataset / meta["files"]["protection_mask_png"]["path"])
        if protection.shape != clean.shape[:2]:
            raise DataError(f"{entry['page_id']}: protection mask shape differs from clean image")
        luminance = clean @ np.array([0.299, 0.587, 0.114], dtype=np.float32)
        ink = (luminance < 0.5) & (~protection)
        holes = compute_enclosed_holes(ink) & (~protection)
        pairs.append(Pair(entry["page_id"], meta["degradation"]["family"], degraded, clean,
                          ink, protection, holes))
    if not pairs:
        raise DataError(f"split {split!r} has no pages")
    return pairs


def crop_aligned_patch(pair: Pair, y: int, x: int, size: int, scale: int = 1
                       ) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Crop an aligned input patch (size x size) and target/masks (size*scale x size*scale)."""
    hr_size = size * scale
    lr_sl = (slice(y, y + size), slice(x, x + size))
    hr_sl = (slice(y * scale, y * scale + hr_size), slice(x * scale, x * scale + hr_size))
    prot = (pair.protection[hr_sl].copy() if pair.protection is not None
            else np.zeros((hr_size, hr_size), dtype=bool))
    return (pair.degraded[lr_sl].transpose(2, 0, 1).copy(),
            pair.clean[hr_sl].transpose(2, 0, 1).copy(),
            pair.ink[hr_sl].copy(),
            prot)


def sample_patch_with_protection(pair: Pair, size: int, rng: np.random.Generator, scale: int = 1
                                 ) -> tuple[np.ndarray, np.ndarray, np.ndarray, np.ndarray]:
    """Random aligned crop returning (degraded_chw, clean_chw, ink_hw, protection_hw)."""
    h_lr, w_lr, _ = pair.degraded.shape
    if h_lr < size or w_lr < size:
        raise DataError(f"{pair.page_id}: input page smaller than the {size}px patch")
    y, x = int(rng.integers(0, h_lr - size + 1)), int(rng.integers(0, w_lr - size + 1))
    return crop_aligned_patch(pair, y, x, size, scale)


def sample_patch(pair: Pair, size: int, rng: np.random.Generator, scale: int = 1
                 ) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Random aligned crop as CxSxS (degraded), Cx(S*scale)x(S*scale) (clean) and ink mask."""
    deg, clean, ink, _prot = sample_patch_with_protection(pair, size, rng, scale)
    return deg, clean, ink
