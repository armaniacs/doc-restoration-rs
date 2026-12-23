"""Single-stage degradation families and their deterministic parameter samplers."""

from __future__ import annotations

import io

import numpy as np
from PIL import Image, ImageFilter

from .schema import DEGRADATION_RANGES, SchemaError, validate_degradation_params

# Rotation exposes the page corners; the evaluation reference is rotated with the same fill.
PAPER_FILL = (252, 250, 246)

NEUTRAL = {
    "blur_sigma": 0.0, "motion_length_px": 0.0, "downscale": 1.0, "fade": 0.0,
    "illumination": 0.0, "noise_sigma": 0.0, "jpeg_quality": 95.0, "rotation_deg": 0.0,
}

# Each family activates a subset of operations; ranges stay inside DEGRADATION_RANGES.
FAMILIES: dict[str, dict[str, tuple[float, float]]] = {
    "blur-lowres": {"blur_sigma": (0.6, 2.0), "downscale": (1.5, 3.0)},
    "motion-fade": {"motion_length_px": (2.0, 6.0), "fade": (0.1, 0.4)},
    "faded-scan": {
        "blur_sigma": (0.4, 1.4),
        "downscale": (1.1, 2.0),
        "fade": (0.18, 0.45),
        "noise_sigma": (2.0, 10.0),
        "jpeg_quality": (55.0, 88.0),
    },
    "illum-noise": {"illumination": (0.1, 0.35), "noise_sigma": (4.0, 20.0)},
    "jpeg-rotate": {"jpeg_quality": (35.0, 75.0), "rotation_deg": (-2.0, 2.0)},
}


def sample_params(family: str, rng: np.random.Generator) -> dict[str, float]:
    if family not in FAMILIES:
        raise SchemaError(f"unknown degradation family {family!r}; known: {sorted(FAMILIES)}")
    params = dict(NEUTRAL)
    for key in sorted(FAMILIES[family]):
        lo, hi = FAMILIES[family][key]
        params[key] = round(float(rng.uniform(lo, hi)), 4)
    validate_degradation_params(params)
    return params


def _motion_blur(arr: np.ndarray, length: float) -> np.ndarray:
    n = max(int(round(length)), 1)
    if n == 1:
        return arr
    kernel = np.ones(n, dtype=np.float64) / n
    pad = n // 2
    padded = np.pad(arr.astype(np.float64), ((0, 0), (pad, n - 1 - pad), (0, 0)), mode="edge")
    out = np.zeros(arr.shape, dtype=np.float64)
    for k in range(n):
        out += kernel[k] * padded[:, k:k + arr.shape[1], :]
    return out


def apply_degradation(image: Image.Image, params: dict[str, float], seed: int) -> Image.Image:
    validate_degradation_params(params)
    rng = np.random.default_rng(seed)
    w, h = image.size
    img = image.convert("RGB")

    if params["rotation_deg"]:
        img = img.rotate(params["rotation_deg"], resample=Image.BICUBIC, fillcolor=PAPER_FILL)
    if params["downscale"] > 1.0:
        small = (max(int(w / params["downscale"]), 1), max(int(h / params["downscale"]), 1))
        img = img.resize(small, Image.BOX).resize((w, h), Image.BICUBIC)
    if params["blur_sigma"] > 0:
        img = img.filter(ImageFilter.GaussianBlur(params["blur_sigma"]))

    arr = np.asarray(img, dtype=np.float64)
    if params["motion_length_px"] > 0:
        arr = _motion_blur(arr, params["motion_length_px"])
    if params["fade"] > 0:
        arr = arr * (1.0 - params["fade"]) + 200.0 * params["fade"]
    if params["illumination"] > 0:
        ramp = np.linspace(1.0 - params["illumination"], 1.0, w)[None, :, None]
        arr = arr * ramp
    if params["noise_sigma"] > 0:
        arr = arr + rng.normal(0.0, params["noise_sigma"], arr.shape)
    img = Image.fromarray(np.clip(np.rint(arr), 0, 255).astype(np.uint8))

    if params["jpeg_quality"] < DEGRADATION_RANGES["jpeg_quality"][1]:
        buf = io.BytesIO()
        img.save(buf, format="JPEG", quality=int(params["jpeg_quality"]))
        buf.seek(0)
        img = Image.open(buf).convert("RGB")
    return img
