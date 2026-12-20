"""Training-data access with a hard split guard (NumPy only)."""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path

import numpy as np
from PIL import Image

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
    degraded: np.ndarray  # HxWx3 float32 in [0, 1]
    clean: np.ndarray
    ink: np.ndarray  # HxW bool, True where the clean page has dark ink


def _read(path: Path) -> np.ndarray:
    with Image.open(path) as im:
        return np.asarray(im.convert("RGB"), dtype=np.float32) / 255.0


def load_pairs(dataset: Path, split: str, limit: int | None = None) -> list[Pair]:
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
        degraded = _read(dataset / meta["files"]["degraded_png"]["path"])
        if clean.shape != degraded.shape:
            raise DataError(f"{entry['page_id']}: clean and degraded sizes differ")
        luminance = clean @ np.array([0.299, 0.587, 0.114], dtype=np.float32)
        pairs.append(Pair(entry["page_id"], meta["degradation"]["family"], degraded, clean, luminance < 0.5))
    if not pairs:
        raise DataError(f"split {split!r} has no pages")
    return pairs


def sample_patch(pair: Pair, size: int, rng: np.random.Generator) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    """Random aligned crop as CxSxS arrays (degraded, clean) and an SxS ink mask."""
    h, w, _ = pair.clean.shape
    if h < size or w < size:
        raise DataError(f"{pair.page_id}: page smaller than the {size}px patch")
    y, x = int(rng.integers(0, h - size + 1)), int(rng.integers(0, w - size + 1))
    sl = (slice(y, y + size), slice(x, x + size))
    return (pair.degraded[sl].transpose(2, 0, 1).copy(), pair.clean[sl].transpose(2, 0, 1).copy(),
            pair.ink[sl].copy())
