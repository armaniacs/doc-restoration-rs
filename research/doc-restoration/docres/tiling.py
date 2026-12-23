"""Fixed-size overlapping tiles for static-shape inference, in plain NumPy.

Pages smaller than a tile are reflect-padded. Tiles are placed on a regular grid and the
last row and column are shifted back so every tile lies fully inside the (padded) page.
Overlaps are blended with separable linear ramps so the merged page has no visible seams.
"""

from __future__ import annotations

import numpy as np


class TilingError(ValueError):
    pass


def _starts(length: int, tile: int, stride: int) -> list[int]:
    if length <= tile:
        return [0]
    starts = list(range(0, length - tile + 1, stride))
    if starts[-1] != length - tile:
        starts.append(length - tile)
    return starts


def validate(tile: int, overlap: int) -> None:
    if tile < 8:
        raise TilingError("tile must be at least 8 pixels")
    if not 0 <= overlap < tile // 2:
        raise TilingError("overlap must satisfy 0 <= overlap < tile / 2")


def plan(height: int, width: int, tile: int, overlap: int) -> list[tuple[int, int]]:
    """Top-left corners (y, x) of the tiles covering a page of the padded size."""
    validate(tile, overlap)
    if height < 1 or width < 1:
        raise TilingError("empty image")
    ph, pw = max(height, tile), max(width, tile)
    stride = tile - overlap
    return [(y, x) for y in _starts(ph, tile, stride) for x in _starts(pw, tile, stride)]


def split(image: np.ndarray, tile: int, overlap: int) -> tuple[np.ndarray, list[tuple[int, int]]]:
    """Cut an HxWx3 float array into an Nx3xTxT batch."""
    if image.ndim != 3 or image.shape[2] != 3:
        raise TilingError("expected an HxWx3 array")
    if not np.isfinite(image).all():
        raise TilingError("image contains non-finite values")
    h, w, _ = image.shape
    corners = plan(h, w, tile, overlap)
    pad_h, pad_w = max(tile - h, 0), max(tile - w, 0)
    if pad_h or pad_w:
        image = np.pad(image, ((0, pad_h), (0, pad_w), (0, 0)), mode="reflect")
    tiles = np.stack([image[y:y + tile, x:x + tile].transpose(2, 0, 1) for y, x in corners])
    return np.ascontiguousarray(tiles, dtype=np.float32), corners


def _ramp(length: int, overlap: int, first: bool, last: bool) -> np.ndarray:
    """1-D weights: linear rise over the leading overlap and fall over the trailing one."""
    w = np.ones(length, dtype=np.float64)
    if overlap:
        up = (np.arange(overlap) + 1.0) / (overlap + 1.0)
        if not first:
            w[:overlap] = up
        if not last:
            w[-overlap:] = up[::-1]
    return w


def merge(tiles: np.ndarray, corners: list[tuple[int, int]], height: int, width: int,
          overlap: int, scale: int = 1) -> np.ndarray:
    """Blend an Nx3x(T*scale)x(T*scale) batch back into an (H*scale)x(W*scale)x3 float32 page."""
    if scale not in (1, 2):
        raise TilingError(f"unsupported scale {scale!r}; expected 1 or 2")
    if tiles.ndim != 4 or tiles.shape[0] != len(corners):
        raise TilingError("tile batch does not match the tile plan")
    if not np.isfinite(tiles).all():
        raise TilingError("model output contains non-finite values")
    out_tile = tiles.shape[2]
    if out_tile % scale:
        raise TilingError("output tile dimension is not divisible by scale")
    in_tile = out_tile // scale
    scaled_overlap = overlap * scale
    ph, pw = max(height, in_tile) * scale, max(width, in_tile) * scale
    acc = np.zeros((ph, pw, 3), dtype=np.float64)
    weight = np.zeros((ph, pw, 1), dtype=np.float64)
    ys = sorted({y for y, _ in corners})
    xs = sorted({x for _, x in corners})
    for t, (y, x) in zip(tiles, corners):
        wy = _ramp(out_tile, scaled_overlap, y == ys[0], y == ys[-1])
        wx = _ramp(out_tile, scaled_overlap, x == xs[0], x == xs[-1])
        w2 = (wy[:, None] * wx[None, :])[..., None]
        oy, ox = y * scale, x * scale
        acc[oy:oy + out_tile, ox:ox + out_tile] += t.transpose(1, 2, 0) * w2
        weight[oy:oy + out_tile, ox:ox + out_tile] += w2
    return (acc / weight)[:height * scale, :width * scale].astype(np.float32)
