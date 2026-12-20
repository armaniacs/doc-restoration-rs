"""Real-ESRGAN style second-order degradation as an explicit, recorded stage list.

Settings follow the published Real-ESRGAN values (survey report section C.1). Every random
draw is made whether or not sinc is enabled, so a sinc / no-sinc pair built from one seed
differs only by the sinc stages and the kernels they replace.
"""

from __future__ import annotations

import io
import math

import numpy as np
from PIL import Image

from .schema import INTERPOLATIONS, KERNEL_SIZES, STAGE_SPECS, SchemaError, _validate_stage

# strength scales every sampled range toward its lower (milder) end so that the
# profile stays legible at document glyph sizes; 1.0 is the published range.
PROFILES: dict[str, float] = {
    "second-order-mild": 0.35,
    "second-order-mid": 0.6,
    "second-order-full": 1.0,
}

_BLUR_WEIGHTS = [0.45, 0.25, 0.12, 0.03, 0.12, 0.03]  # gauss iso/aniso, generalized iso/aniso, plateau iso/aniso
_BLUR_KINDS = ["blur-gaussian", "blur-gaussian", "blur-generalized", "blur-generalized",
               "blur-plateau", "blur-plateau"]
_BLUR_ISO = [True, False, True, False, True, False]
_RESIZE_PROBS = {1: [0.2, 0.7, 0.1], 2: [0.3, 0.4, 0.3]}  # up, down, keep
_RESIZE_RANGE = {1: (0.15, 1.5), 2: (0.3, 1.2)}
_SIGMA_HI = {1: 3.0, 2: 1.5}
_GAUSS_NOISE_HI = {1: 30.0, 2: 25.0}
_POISSON_HI = {1: 3.0, 2: 2.5}


def _lerp(lo: float, hi: float, u: float, strength: float) -> float:
    return lo + (hi - lo) * strength * u


def bessel_j1(x: np.ndarray, samples: int = 256) -> np.ndarray:
    """J1 via the periodic-trapezoid form of Bessel's integral (exponentially accurate here)."""
    tau = np.linspace(0.0, 2.0 * math.pi, samples, endpoint=False)
    x = np.asarray(x, dtype=np.float64)
    return np.cos(tau[None, :] - x.reshape(-1, 1) * np.sin(tau)[None, :]).mean(axis=1).reshape(x.shape)


def _grid(size: int) -> tuple[np.ndarray, np.ndarray]:
    ax = np.arange(size, dtype=np.float64) - size // 2
    return np.meshgrid(ax, ax)


def blur_kernel(kind: str, p: dict) -> np.ndarray:
    size = p["kernel_size"]
    x, y = _grid(size)
    c, s = math.cos(p["rotation_rad"]), math.sin(p["rotation_rad"])
    u, v = c * x + s * y, -s * x + c * y
    q = (u / p["sigma_x"]) ** 2 + (v / p["sigma_y"]) ** 2
    if kind == "blur-gaussian":
        k = np.exp(-0.5 * q)
    elif kind == "blur-generalized":
        k = np.exp(-0.5 * np.power(q, p["beta"]))
    else:
        k = 1.0 / (np.power(q, p["beta"]) + 1.0)
    return k / k.sum()


def sinc_kernel(cutoff: float, size: int) -> np.ndarray:
    x, y = _grid(size)
    r = np.hypot(x, y)
    centre = size // 2
    safe = np.where(r == 0, 1.0, r)
    k = cutoff * bessel_j1(cutoff * safe) / (2.0 * math.pi * safe)
    k[centre, centre] = cutoff ** 2 / (4.0 * math.pi)
    return k / k.sum()


def convolve(arr: np.ndarray, kernel: np.ndarray) -> np.ndarray:
    """Per-channel convolution with reflect padding, via FFT."""
    kh, kw = kernel.shape
    ph, pw = kh // 2, kw // 2
    h, w, _ = arr.shape
    padded = np.pad(arr, ((ph, ph), (pw, pw), (0, 0)), mode="reflect")
    fh, fw = padded.shape[0] + kh - 1, padded.shape[1] + kw - 1
    spec_k = np.fft.rfft2(kernel, s=(fh, fw))
    out = np.empty_like(arr)
    for ch in range(arr.shape[2]):
        full = np.fft.irfft2(np.fft.rfft2(padded[..., ch], s=(fh, fw)) * spec_k, s=(fh, fw))
        # Full convolution output index i + k//2 lines up with padded[i]; skip the padding on both sides.
        out[..., ch] = full[2 * ph:2 * ph + h, 2 * pw:2 * pw + w]
    return out


# ------------------------------------------------------------------- sampling

def _kernel_size(rng: np.random.Generator) -> int:
    return int(KERNEL_SIZES[int(rng.integers(len(KERNEL_SIZES)))])


def _blur_stage(rng: np.random.Generator, stage_pass: int, strength: float, sinc_enabled: bool) -> dict:
    idx = int(rng.choice(len(_BLUR_WEIGHTS), p=_BLUR_WEIGHTS))
    kind, iso = _BLUR_KINDS[idx], _BLUR_ISO[idx]
    sigma_hi = _SIGMA_HI[stage_pass]
    sigma_x = _lerp(0.2, sigma_hi, float(rng.random()), strength)
    sigma_y_draw = _lerp(0.2, sigma_hi, float(rng.random()), strength)
    rotation = float(rng.uniform(-math.pi, math.pi))
    beta_draw = float(rng.random())
    size = _kernel_size(rng)
    sinc_draw, cutoff_draw = float(rng.random()), float(rng.random())

    params = {"sigma_x": sigma_x, "sigma_y": sigma_x if iso else sigma_y_draw,
              "rotation_rad": 0.0 if iso else rotation, "kernel_size": size}
    if kind == "blur-generalized":
        params["beta"] = _lerp(0.5, 4.0, beta_draw, 1.0)
    elif kind == "blur-plateau":
        params["beta"] = _lerp(1.0, 2.0, beta_draw, 1.0)
    # Sinc replaces the blur kernel with probability 0.1; the blur draws above stay consumed.
    if sinc_enabled and sinc_draw < 0.1:
        floor = math.pi / 3 if size < 13 else math.pi / 5
        return {"name": "sinc", "pass": stage_pass,
                "params": {"cutoff_rad": floor + (math.pi - floor) * cutoff_draw, "kernel_size": size, "final": 0}}
    return {"name": kind, "pass": stage_pass, "params": params}


def _resize_stage(rng: np.random.Generator, stage_pass: int, strength: float) -> dict:
    direction = int(rng.choice(3, p=_RESIZE_PROBS[stage_pass]))
    draw = float(rng.random())
    interp = INTERPOLATIONS[int(rng.integers(len(INTERPOLATIONS)))]
    lo, hi = _RESIZE_RANGE[stage_pass]
    if direction == 0:
        scale = 1.0 + (hi - 1.0) * strength * draw
    elif direction == 1:
        scale = 1.0 - (1.0 - lo) * strength * draw
    else:
        scale = 1.0
    return {"name": "resize", "pass": stage_pass, "params": {"scale": scale, "interpolation": interp}}


def _noise_stage(rng: np.random.Generator, stage_pass: int, strength: float) -> dict:
    gaussian = float(rng.random()) < 0.5
    draw = float(rng.random())
    gray = int(float(rng.random()) < 0.4)
    if gaussian:
        return {"name": "noise-gaussian", "pass": stage_pass,
                "params": {"sigma": _lerp(1.0, _GAUSS_NOISE_HI[stage_pass], draw, strength), "gray": gray}}
    return {"name": "noise-poisson", "pass": stage_pass,
            "params": {"scale": _lerp(0.05, _POISSON_HI[stage_pass], draw, strength), "gray": gray}}


def _jpeg_stage(rng: np.random.Generator, stage_pass: int, strength: float) -> dict:
    # Strength lowers the compression severity range instead of its quality floor.
    quality = 95.0 - (95.0 - 30.0) * strength * float(rng.random())
    return {"name": "jpeg", "pass": stage_pass, "params": {"quality": quality}}


def sample_stages(profile: str, rng: np.random.Generator, sinc_enabled: bool) -> list[dict]:
    if profile not in PROFILES:
        raise SchemaError(f"unknown second-order profile {profile!r}; known: {sorted(PROFILES)}")
    s = PROFILES[profile]
    stages: list[dict] = []
    for stage_pass in (1, 2):
        # Pass 2 skips its blur with probability 0.2 (draw is consumed either way).
        skip = stage_pass == 2 and float(rng.random()) < 0.2
        blur = _blur_stage(rng, stage_pass, s, sinc_enabled)
        if not skip:
            stages.append(blur)
        stages.append(_resize_stage(rng, stage_pass, s))
        stages.append(_noise_stage(rng, stage_pass, s))
        if stage_pass == 1:
            stages.append(_jpeg_stage(rng, 1, s))
    final_sinc_draw, cutoff_draw, size, swap = (float(rng.random()), float(rng.random()),
                                                _kernel_size(rng), float(rng.random()) < 0.5)
    jpeg = _jpeg_stage(rng, 2, s)
    final = [jpeg]
    if sinc_enabled and final_sinc_draw < 0.8:
        cutoff = math.pi / 3 + (math.pi - math.pi / 3) * cutoff_draw
        sinc = {"name": "sinc", "pass": 2, "params": {"cutoff_rad": cutoff, "kernel_size": size, "final": 1}}
        final = [jpeg, sinc] if swap else [sinc, jpeg]
    stages += final
    stages.append({"name": "restore-size", "params": {}})
    rounded = [_round_stage(st) for st in stages]
    for i, st in enumerate(rounded):
        _validate_stage(st, f"stages[{i}]")
    return rounded


def _round_stage(stage: dict) -> dict:
    spec = STAGE_SPECS[stage["name"]]
    params = {}
    for key, value in stage["params"].items():
        if isinstance(value, float):
            value = round(value, 4)
            rule = spec[key]
            if "range" in rule:
                # Rounding can step 1e-4 past a published bound; clamp back inside.
                lo, hi = rule["range"][stage.get("pass", 1)]
                value = min(max(value, lo), hi)
        params[key] = value
    if stage["name"] == "sinc":
        floor = math.pi / 3 if params["final"] or params["kernel_size"] < 13 else math.pi / 5
        params["cutoff_rad"] = max(params["cutoff_rad"], floor)
    out = {"name": stage["name"], "params": params}
    if "pass" in stage:
        out["pass"] = stage["pass"]
    return out


# ---------------------------------------------------------------- application

_PIL_INTERP = {"area": Image.BOX, "bilinear": Image.BILINEAR, "bicubic": Image.BICUBIC}


def _noise(arr: np.ndarray, stage: dict, rng: np.random.Generator) -> np.ndarray:
    p = stage["params"]
    gray = bool(p["gray"])
    if stage["name"] == "noise-gaussian":
        shape = arr.shape[:2] + (1,) if gray else arr.shape
        return arr + np.broadcast_to(rng.normal(0.0, p["sigma"], shape), arr.shape)
    unit = np.clip(arr, 0.0, 255.0) / 255.0
    levels = max(len(np.unique(np.rint(unit * 255.0))), 2)
    vals = 2.0 ** math.ceil(math.log2(levels))
    noisy = rng.poisson(unit * vals) / vals
    delta = (noisy - unit) * 255.0
    if gray:
        delta = np.broadcast_to(delta.mean(axis=2, keepdims=True), arr.shape)
    return arr + p["scale"] * delta


def apply_stages(image: Image.Image, stages: list[dict], seed: int) -> Image.Image:
    for i, stage in enumerate(stages):
        _validate_stage(stage, f"stages[{i}]")
    rng = np.random.default_rng(seed)
    size = image.size
    img = image.convert("RGB")
    for stage in stages:
        name, p = stage["name"], stage["params"]
        if name.startswith("blur-"):
            arr = convolve(np.asarray(img, dtype=np.float64), blur_kernel(name, p))
            img = Image.fromarray(np.clip(np.rint(arr), 0, 255).astype(np.uint8))
        elif name == "sinc":
            arr = convolve(np.asarray(img, dtype=np.float64), sinc_kernel(p["cutoff_rad"], p["kernel_size"]))
            img = Image.fromarray(np.clip(np.rint(arr), 0, 255).astype(np.uint8))
        elif name == "resize":
            w, h = img.size
            new = (max(int(round(w * p["scale"])), 8), max(int(round(h * p["scale"])), 8))
            img = img.resize(new, _PIL_INTERP[p["interpolation"]])
        elif name in ("noise-gaussian", "noise-poisson"):
            arr = _noise(np.asarray(img, dtype=np.float64), stage, rng)
            img = Image.fromarray(np.clip(np.rint(arr), 0, 255).astype(np.uint8))
        elif name == "jpeg":
            buf = io.BytesIO()
            img.save(buf, format="JPEG", quality=int(round(p["quality"])))
            buf.seek(0)
            img = Image.open(buf).convert("RGB")
        elif name == "restore-size":
            img = img.resize(size, Image.BICUBIC) if img.size != size else img
        else:
            raise SchemaError(f"cannot apply unknown stage {name!r}")
    return img
