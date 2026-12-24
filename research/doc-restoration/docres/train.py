"""Train the 1x/2x restoration network from scratch on the synthetic train split.

Only train (fitting) and val (model selection) are read; the data loader refuses test.
Requires the training extras (torch). Run: python -m docres.train --config C --dataset D --out O
"""

from __future__ import annotations

import argparse
import io
import json
import math
import subprocess
import time
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont
import torch
import torch.nn.functional as F

from . import GENERATOR_VERSION
from .data import Pair, compute_enclosed_holes, crop_aligned_patch, load_pairs, sample_patch_with_protection
from .fonts import sha256_file
from .model import ModelConfig, RestorationNet, count_parameters

REQUIRED_KEYS = ("seed", "model", "patch", "batch", "steps", "lr", "ink_weight", "ssim_weight",
                 "ink_patch_prob", "val_every", "val_patches", "device")


class TrainConfigError(ValueError):
    pass


def load_config(path: Path) -> dict:
    try:
        cfg = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise TrainConfigError(f"cannot read config {path}: {exc}") from exc
    missing = [k for k in REQUIRED_KEYS if k not in cfg]
    if missing:
        raise TrainConfigError(f"config is missing keys: {missing}")
    if cfg["patch"] % 4 or cfg["patch"] < 32:
        raise TrainConfigError("patch must be a multiple of 4 and at least 32")
    if cfg["steps"] < 1 or cfg["batch"] < 1:
        raise TrainConfigError("steps and batch must be positive")
    if cfg["device"] not in ("auto", "cpu", "mps"):
        raise TrainConfigError("device must be auto, cpu or mps")
    if cfg["model"].get("scale", 1) not in (1, 2):
        raise TrainConfigError("model.scale must be 1 or 2")
    return cfg


def pick_device(name: str) -> torch.device:
    if name == "auto":
        name = "mps" if torch.backends.mps.is_available() else "cpu"
    if name == "mps" and not torch.backends.mps.is_available():
        raise TrainConfigError("device mps requested but unavailable")
    return torch.device(name)


def ssim_loss_map(a: torch.Tensor, b: torch.Tensor, window: int = 7) -> torch.Tensor:
    """Mean SSIM over a batch with a uniform window (differentiable)."""
    c1, c2 = 0.01 ** 2, 0.03 ** 2
    pool = lambda t: F.avg_pool2d(t, window, stride=1)
    mu_a, mu_b = pool(a), pool(b)
    var_a, var_b = pool(a * a) - mu_a ** 2, pool(b * b) - mu_b ** 2
    cov = pool(a * b) - mu_a * mu_b
    s = ((2 * mu_a * mu_b + c1) * (2 * cov + c2)) / ((mu_a ** 2 + mu_b ** 2 + c1) * (var_a + var_b + c2))
    return s.mean()


def _darkness(rgb: torch.Tensor) -> torch.Tensor:
    return 1.0 - (0.299 * rgb[:, 0:1] + 0.587 * rgb[:, 1:2] + 0.114 * rgb[:, 2:3])


def gradient_loss(pred: torch.Tensor, target: torch.Tensor, weight: torch.Tensor) -> torch.Tensor:
    """Ink-weighted L1 between Sobel gradient maps; penalises blurred or reshaped stroke edges."""
    k = torch.tensor([[-1.0, 0.0, 1.0], [-2.0, 0.0, 2.0], [-1.0, 0.0, 1.0]], device=pred.device, dtype=pred.dtype)
    kernels = torch.stack([k, k.t()]).unsqueeze(1)

    def grads(t):
        return F.conv2d(_darkness(t), kernels, padding=1)

    return (weight * (grads(pred) - grads(target)).abs()).mean()


def _soft_erode(x: torch.Tensor) -> torch.Tensor:
    return torch.minimum(-F.max_pool2d(-x, (3, 1), 1, (1, 0)), -F.max_pool2d(-x, (1, 3), 1, (0, 1)))


def _soft_dilate(x: torch.Tensor) -> torch.Tensor:
    return F.max_pool2d(x, 3, 1, 1)


def soft_skeleton(x: torch.Tensor, iterations: int = 6) -> torch.Tensor:
    """Differentiable morphological skeleton of a [0, 1] stroke map (iterated erosion residue)."""
    skel = F.relu(x - _soft_dilate(_soft_erode(x)))
    for _ in range(iterations):
        x = _soft_erode(x)
        delta = F.relu(x - _soft_dilate(_soft_erode(x)))
        skel = skel + F.relu(delta - skel * delta)
    return skel


def stroke_loss(pred: torch.Tensor, target: torch.Tensor, iterations: int = 6, eps: float = 1e-6) -> torch.Tensor:
    """1 - clDice between predicted and target stroke maps: rewards keeping stroke topology and thin strokes."""
    p, t = _darkness(pred).clamp(0, 1), _darkness(target).clamp(0, 1)
    sp, st = soft_skeleton(p, iterations), soft_skeleton(t, iterations)
    t_prec = ((sp * t).sum() + eps) / (sp.sum() + eps)
    t_sens = ((st * p).sum() + eps) / (st.sum() + eps)
    return 1.0 - 2.0 * t_prec * t_sens / (t_prec + t_sens)


def _dilate_mask(mask: torch.Tensor, radius: int) -> torch.Tensor:
    if radius <= 0:
        return mask
    return F.max_pool2d(mask, kernel_size=2 * radius + 1, stride=1, padding=radius)


def compute_counter_mask(ink_mask: torch.Tensor) -> torch.Tensor:
    """Strictly enclosed 4-connected white counter holes (e.g. hollow `。`, `口`, `田`).

    Unlike morphological closing, this leaves open gaps such as kana-to-dakuten whitespace at 0.
    """
    arr = (ink_mask.detach().cpu().numpy() > 0.5)
    out = np.zeros(arr.shape, dtype=np.float32)
    for b in range(arr.shape[0]):
        out[b, 0] = compute_enclosed_holes(arr[b, 0]).astype(np.float32)
    return torch.from_numpy(out).to(device=ink_mask.device, dtype=ink_mask.dtype)


def loss_fn(pred: torch.Tensor, target: torch.Tensor, ink: torch.Tensor, cfg: dict,
            protection: torch.Tensor | None = None,
            mask_logits: torch.Tensor | None = None,
            holes: torch.Tensor | None = None) -> tuple[torch.Tensor, dict]:
    # Ink pixels (excluding protected regions, optionally dilated to include stroke halos) are
    # upweighted so the model prioritizes crisp print-like characters without distorting photos.
    raw_ink = ink.unsqueeze(1)
    pm = protection.unsqueeze(1) if protection is not None else None
    clean_ink = raw_ink * (1.0 - pm) if pm is not None else raw_ink
    text_mask = _dilate_mask(clean_ink, int(cfg.get("ink_dilate", 0)))
    if pm is not None:
        text_mask = text_mask * (1.0 - pm)
    weight = 1.0 + cfg["ink_weight"] * text_mask
    counter_weight = float(cfg.get("counter_weight", 0.0))
    hm = None
    if counter_weight > 0:
        hm = holes.unsqueeze(1) if holes is not None else compute_counter_mask(clean_ink)
        if pm is not None:
            hm = hm * (1.0 - pm)
        # Scale with `.mean()` (same denominator N as L1) so enclosed holes stay clean
        # without overwhelming stroke darkness or bleaching thin Mincho strokes.
        weight = weight + counter_weight * hm
    l1 = (weight * (pred - target).abs()).mean()
    ssim = ssim_loss_map(pred, target)
    total = l1 + cfg["ssim_weight"] * (1.0 - ssim)
    parts = {"l1": float(l1.detach()), "ssim": float(ssim.detach())}
    if cfg.get("grad_weight", 0.0) > 0:
        grad = gradient_loss(pred, target, weight)
        total = total + cfg["grad_weight"] * grad
        parts["grad"] = float(grad.detach())
    if cfg.get("stroke_weight", 0.0) > 0:
        stroke = stroke_loss(pred, target)
        total = total + cfg["stroke_weight"] * stroke
        parts["stroke"] = float(stroke.detach())
    if hm is not None and counter_weight > 0:
        overdark = F.relu(_darkness(pred) - _darkness(target))
        counter_dark = (hm * overdark).mean()
        counter_scale = float(cfg.get("counter_overdark_scale", 1.0))
        total = total + counter_weight * counter_scale * counter_dark
        parts["counter"] = float(counter_dark.detach())
    protect_weight = float(cfg.get("protect_weight", 0.0))
    if pm is not None and protect_weight > 0:
        prot = (pm * (pred - target).abs()).sum() / (pm.sum() + 1e-6)
        total = total + protect_weight * prot
        parts["protect"] = float(prot.detach())
    protect_chroma_weight = float(cfg.get("protect_chroma_weight", 0.0))
    if pm is not None and protect_chroma_weight > 0:
        pred_ch = pred - pred.mean(dim=1, keepdim=True)
        targ_ch = target - target.mean(dim=1, keepdim=True)
        prot_chroma = (pm * (pred_ch - targ_ch).abs()).sum() / (pm.sum() + 1e-6)
        total = total + protect_chroma_weight * prot_chroma
        parts["protect_chroma"] = float(prot_chroma.detach())
    chroma_weight = float(cfg.get("chroma_weight", 0.0))
    if chroma_weight > 0:
        pred_ch = pred - pred.mean(dim=1, keepdim=True)
        targ_ch = target - target.mean(dim=1, keepdim=True)
        chroma_l = (weight * (pred_ch - targ_ch).abs()).mean()
        total = total + chroma_weight * chroma_l
        parts["chroma"] = float(chroma_l.detach())
    aux_mask_weight = float(cfg.get("aux_mask_weight", 0.0))
    if mask_logits is not None and aux_mask_weight > 0:
        bce_map = F.binary_cross_entropy_with_logits(mask_logits, text_mask.clamp(0.0, 1.0), reduction="none")
        if pm is not None:
            bce_w = 1.0 + 2.0 * pm
            aux_bce = (bce_w * bce_map).sum() / (bce_w.sum() + 1e-6)
        else:
            aux_bce = bce_map.mean()
        total = total + aux_mask_weight * aux_bce
        parts["aux_mask"] = float(aux_bce.detach())
    return total, parts


def _ink_centres(pair: Pair) -> np.ndarray:
    return np.argwhere(pair.ink)


_BAYER4 = np.array([
    [0, 8, 2, 10],
    [12, 4, 14, 6],
    [3, 11, 1, 9],
    [15, 7, 13, 5],
], dtype=np.float32) / 16.0


def synthesize_halftone_region(hr_h: int, hr_w: int, rng: np.random.Generator) -> np.ndarray:
    """Synthesize a clean monochrome (3, hr_h, hr_w) halftone/map patch in [0, 1]."""
    style = int(rng.integers(4))
    if style == 0:
        # Ordered 4x4 Bayer dot-screen halftone.
        density = float(rng.uniform(0.25, 0.82))
        tile = np.tile(_BAYER4, ((hr_h + 3) // 4, (hr_w + 3) // 4))[:hr_h, :hr_w]
        ink_val = float(rng.uniform(0.05, 0.22))
        paper_val = float(rng.uniform(0.88, 0.99))
        gray = np.where(tile < density, ink_val, paper_val).astype(np.float32)
    elif style == 1:
        # Fine monochrome stipple / dithered noise matching scanned exam maps.
        density = float(rng.uniform(0.30, 0.80))
        ink_val = float(rng.uniform(0.06, 0.25))
        paper_val = float(rng.uniform(0.84, 0.98))
        noise = rng.random((hr_h, hr_w), dtype=np.float32)
        gray = np.where(noise < density, ink_val, paper_val).astype(np.float32)
    elif style == 2:
        # Parallel or cross-hatch line shading.
        pitch = int(rng.integers(3, 6))
        yy, xx = np.mgrid[0:hr_h, 0:hr_w]
        mode = int(rng.integers(4))
        if mode == 0:
            lines = (yy % pitch) == 0
        elif mode == 1:
            lines = (xx % pitch) == 0
        elif mode == 2:
            lines = ((xx + yy) % pitch) == 0
        else:
            lines = ((xx % pitch) == 0) | ((yy % pitch) == 0)
        ink_val = float(rng.uniform(0.10, 0.30))
        paper_val = float(rng.uniform(0.88, 0.99))
        gray = np.where(lines, ink_val, paper_val).astype(np.float32)
    else:
        # Dark solid gray fill with gentle monochrome grain.
        base = float(rng.uniform(0.25, 0.75))
        grain = rng.normal(0.0, float(rng.uniform(0.01, 0.05)), (hr_h, hr_w)).astype(np.float32)
        gray = np.clip(base + grain, 0.0, 1.0)

    if rng.random() < 0.60 and min(hr_h, hr_w) >= 24:
        im = Image.fromarray(np.clip(np.rint(gray * 255.0), 0, 255).astype(np.uint8))
        draw = ImageDraw.Draw(im)
        for _ in range(int(rng.integers(1, 3))):
            p0 = (int(rng.integers(0, hr_w)), int(rng.integers(0, hr_h)))
            p1 = (int(rng.integers(0, hr_w)), int(rng.integers(0, hr_h)))
            draw.line([p0, p1], fill=int(rng.integers(10, 45)), width=int(rng.integers(1, 3)))
        for _ in range(int(rng.integers(1, 3))):
            rad = int(rng.integers(5, 10))
            if hr_w > 2 * rad + 2 and hr_h > 2 * rad + 2:
                cx = int(rng.integers(rad + 1, hr_w - rad - 1))
                cy = int(rng.integers(rad + 1, hr_h - rad - 1))
                bbox = [cx - rad, cy - rad, cx + rad, cy + rad]
                if rng.random() < 0.5:
                    draw.ellipse(bbox, fill=245, outline=20, width=1)
                else:
                    draw.ellipse(bbox, outline=245, width=2)
        gray = np.asarray(im, dtype=np.float32) / 255.0

    return np.stack([gray, gray, gray], axis=0).astype(np.float32)


def apply_halftone_augment(deg: np.ndarray, clean: np.ndarray, ink: np.ndarray,
                           prot: np.ndarray, holes: np.ndarray, cfg: dict,
                           rng: np.random.Generator, scale: int):
    """Optionally paste a matched clean/degraded monochrome halftone patch as protected region."""
    ha = cfg.get("halftone_augment")
    if not ha or rng.random() >= float(ha.get("prob", 0.0)):
        return deg, clean, ink, prot, holes
    h_lr, w_lr = deg.shape[-2], deg.shape[-1]
    rw = max(int(round(w_lr * float(rng.uniform(0.35, 1.0)))), 12)
    rh = max(int(round(h_lr * float(rng.uniform(0.35, 1.0)))), 12)
    rw, rh = min(rw, w_lr), min(rh, h_lr)
    lx0 = int(rng.integers(0, w_lr - rw + 1))
    ly0 = int(rng.integers(0, h_lr - rh + 1))
    lx1, ly1 = lx0 + rw, ly0 + rh
    hx0, hy0, hx1, hy1 = lx0 * scale, ly0 * scale, lx1 * scale, ly1 * scale

    clean_ht = synthesize_halftone_region(hy1 - hy0, hx1 - hx0, rng)
    deg_gray = clean_ht[0]
    sigma = float(rng.uniform(0.0, 1.0))
    if sigma > 0.05:
        im = Image.fromarray(np.clip(np.rint(deg_gray * 255.0), 0, 255).astype(np.uint8))
        im = im.filter(ImageFilter.GaussianBlur(sigma))
        deg_gray = np.asarray(im, dtype=np.float32) / 255.0
    fade = float(rng.uniform(0.0, 0.20))
    if fade > 0:
        deg_gray = deg_gray * (1.0 - fade) + (200.0 / 255.0) * fade
    if scale == 2:
        deg_gray = deg_gray.reshape(rh, 2, rw, 2).mean(axis=(1, 3)).astype(np.float32)
    deg_ht = np.stack([deg_gray, deg_gray, deg_gray], axis=0).astype(np.float32)

    deg = deg.copy()
    clean = clean.copy()
    ink = ink.copy()
    prot = prot.copy()
    holes = holes.copy()
    deg[:, ly0:ly1, lx0:lx1] = np.clip(deg_ht, 0.0, 1.0)
    clean[:, hy0:hy1, hx0:hx1] = clean_ht
    prot[hy0:hy1, hx0:hx1] = 1.0
    ink[hy0:hy1, hx0:hx1] = 0.0
    holes[hy0:hy1, hx0:hx1] = 0.0
    return deg, clean, ink, prot, holes


def photometric_augment(deg: np.ndarray, cfg: dict, rng: np.random.Generator) -> np.ndarray:
    """Input-only illumination ramp and Gaussian noise; the target patch is left untouched.

    When `subwindow_ramp` is true, samples arbitrary sub-window segments along a full-page
    illumination gradient (covering dark margin tiles) plus optional mild 2D corner shading
    and grayscale noise. Otherwise preserves the legacy PBI-23/37 behaviour.
    """
    aug = cfg.get("augment")
    if not aug or rng.random() >= aug["prob"]:
        return deg
    if not aug.get("subwindow_ramp", False):
        size = deg.shape[-1]
        depth = rng.uniform(0.0, aug["illumination_max"])
        ramp = np.linspace(1.0 - depth, 1.0, size, dtype=np.float32)
        if rng.random() < 0.5:
            ramp = ramp[::-1]
        deg = deg * (ramp[None, None, :] if rng.random() < 0.5 else ramp[None, :, None])
        sigma = rng.uniform(0.0, aug["noise_sigma_max"]) / 255.0
        deg = deg + rng.normal(0.0, sigma, deg.shape).astype(np.float32)
        return np.clip(deg, 0.0, 1.0).astype(np.float32)

    h, w = deg.shape[-2], deg.shape[-1]
    horiz = rng.random() < 0.5
    depth = rng.uniform(0.0, aug["illumination_max"])
    span = rng.uniform(0.15, 1.0)
    u0 = rng.uniform(0.0, 1.0 - span)
    u1 = u0 + span
    ramp_len = w if horiz else h
    ramp = np.linspace(1.0 - depth * (1.0 - u0), 1.0 - depth * (1.0 - u1), ramp_len, dtype=np.float32)
    if rng.random() < 0.5:
        ramp = ramp[::-1]
    deg = deg * (ramp[None, None, :] if horiz else ramp[None, :, None])
    if rng.random() < 0.25:
        depth2 = rng.uniform(0.0, depth * 0.5)
        span2 = rng.uniform(0.15, 1.0)
        v0 = rng.uniform(0.0, 1.0 - span2)
        v1 = v0 + span2
        orth_len = h if horiz else w
        ramp2 = np.linspace(1.0 - depth2 * (1.0 - v0), 1.0 - depth2 * (1.0 - v1), orth_len, dtype=np.float32)
        if rng.random() < 0.5:
            ramp2 = ramp2[::-1]
        deg = deg * (ramp2[None, :, None] if horiz else ramp2[None, None, :])
    sigma = rng.uniform(0.0, aug["noise_sigma_max"]) / 255.0
    if rng.random() < float(aug.get("gray_noise_prob", 0.0)):
        noise = rng.normal(0.0, sigma, (1, h, w)).astype(np.float32)
    else:
        noise = rng.normal(0.0, sigma, deg.shape).astype(np.float32)
    return np.clip(deg + noise, 0.0, 1.0).astype(np.float32)


_FONT_CACHE: dict[tuple[str, int], ImageFont.FreeTypeFont] = {}
_SMALL_TEXT_SNIPPETS = (
    "Table 1. Summary of experimental results (n=20).",
    "Figure 2: Distribution across domains (p < 0.05).",
    "x(t) = a0 + 0.78 * y(t), RMSE = 1.46, SSIM = 0.81.",
    "Methods: baseline, classical-2x, and neural SR.",
    "結果の比較: 2026 年 12 月、誤差 0.0152。",
    "問2 (1) 次の表と図Aを読み、値を求めよ。",
    "1.23  4.56  7.89  10.2%  (a)  (b)  (c)",
    "Abstract: We evaluate zero-shot restoration quality.",
)


def _resolve_font_paths(fonts_dir: Path | None) -> list[Path]:
    if fonts_dir is None or not fonts_dir.is_dir():
        return []
    candidates = [
        fonts_dir / "biz-udpgothic-regular" / "font.ttf",
        fonts_dir / "biz-udpmincho-regular" / "font.ttf",
    ]
    return [p for p in candidates if p.is_file()]


def _load_cached_font(path: Path, size: int) -> ImageFont.FreeTypeFont:
    key = (str(path), int(size))
    font = _FONT_CACHE.get(key)
    if font is None:
        font = ImageFont.truetype(str(path), int(size))
        _FONT_CACHE[key] = font
    return font


def synthesize_small_text_patch(
    hr_h: int,
    hr_w: int,
    scale: int,
    font_paths: list[Path],
    cfg_st: dict,
    rng: np.random.Generator,
):
    """Synthesize a clean/degraded small academic text & thin-rule patch using OFL-1.1 fonts."""
    if scale not in (1, 2) or hr_h % scale or hr_w % scale:
        raise TrainConfigError(f"invalid small_text_patch size {hr_h}x{hr_w} for scale={scale}")
    paper_val = int(rng.integers(248, 256))
    ink_val = int(rng.integers(14, 48))
    im = Image.new("RGB", (hr_w, hr_h), (paper_val, paper_val, paper_val))
    draw = ImageDraw.Draw(im)
    min_sz = int(cfg_st.get("min_font_px", 9))
    max_sz = int(cfg_st.get("max_font_px", 16))
    font_sz = int(rng.integers(min_sz, max(min_sz, max_sz) + 1))
    font_path = font_paths[int(rng.integers(len(font_paths)))]
    font = _load_cached_font(font_path, font_sz)

    # Optional thin table rules / separator lines to preserve academic rule crispness.
    if rng.random() < 0.45:
        ry = int(rng.integers(4, max(5, hr_h - 4)))
        draw.line((0, ry, hr_w, ry), fill=(ink_val + 10, ink_val + 10, ink_val + 10), width=1)
        if rng.random() < 0.5:
            rx = int(rng.integers(4, max(5, hr_w - 4)))
            draw.line((rx, 0, rx, hr_h), fill=(ink_val + 10, ink_val + 10, ink_val + 10), width=1)

    line_step = max(font_sz + 3, 12)
    y = int(rng.integers(-2, 4))
    while y < hr_h - 2:
        snippet = _SMALL_TEXT_SNIPPETS[int(rng.integers(len(_SMALL_TEXT_SNIPPETS)))]
        start_x = int(rng.integers(-min(24, len(snippet) * 2), 6))
        draw.text((start_x, y), snippet, fill=(ink_val, ink_val, ink_val), font=font)
        y += line_step

    clean_arr = np.asarray(im, dtype=np.float32) / 255.0
    clean_gray = 0.299 * clean_arr[..., 0] + 0.587 * clean_arr[..., 1] + 0.114 * clean_arr[..., 2]
    ink_bool = clean_gray < 0.85
    holes = compute_enclosed_holes(ink_bool).astype(np.float32)
    ink = ink_bool.astype(np.float32)
    prot = np.zeros((hr_h, hr_w), dtype=np.float32)

    sigma = float(rng.uniform(0.4, 0.8))
    deg_im = im.filter(ImageFilter.GaussianBlur(sigma))
    deg_arr = np.asarray(deg_im, dtype=np.float32) / 255.0
    fade = float(rng.uniform(0.15, 0.28))
    paper_floor = float(rng.uniform(205.0, 224.0)) / 255.0
    deg_arr = np.clip(deg_arr * (1.0 - fade) + paper_floor * fade, 0.0, 1.0)
    if rng.random() < 0.7:
        buf = io.BytesIO()
        q = int(rng.integers(72, 89))
        Image.fromarray(np.clip(np.rint(deg_arr * 255.0), 0, 255).astype(np.uint8)).save(
            buf, format="JPEG", quality=q
        )
        buf.seek(0)
        with Image.open(buf) as jim:
            deg_arr = np.asarray(jim.convert("RGB"), dtype=np.float32) / 255.0
    if scale == 2:
        deg_arr = deg_arr.reshape(hr_h // 2, 2, hr_w // 2, 2, 3).mean(axis=(1, 3)).astype(np.float32)

    return (
        deg_arr.transpose(2, 0, 1).astype(np.float32),
        clean_arr.transpose(2, 0, 1).astype(np.float32),
        ink,
        prot,
        holes,
    )


def apply_small_text_augment(
    deg: np.ndarray,
    clean: np.ndarray,
    ink: np.ndarray,
    prot: np.ndarray,
    holes: np.ndarray,
    cfg: dict,
    rng: np.random.Generator,
    scale: int,
    font_paths: list[Path] | None,
):
    st = cfg.get("small_text_augment")
    if not st or not font_paths or rng.random() >= float(st.get("prob", 0.0)):
        return deg, clean, ink, prot, holes
    hr_h, hr_w = clean.shape[-2], clean.shape[-1]
    return synthesize_small_text_patch(hr_h, hr_w, scale, font_paths, st, rng)


def make_batch(pairs: list[Pair], centres: dict[str, np.ndarray], cfg: dict, rng: np.random.Generator,
               device: torch.device, include_protection: bool = False,
               include_holes: bool = False, font_paths: list[Path] | None = None):
    size = cfg["patch"]
    scale = int(cfg["model"].get("scale", 1))
    hr_size = size * scale
    ink_prob = float(cfg["ink_patch_prob"])
    xs, ys, inks, prots, holes_list = [], [], [], [], []
    for _ in range(cfg["batch"]):
        pair = pairs[int(rng.integers(len(pairs)))]
        h_lr, w_lr, _ = pair.degraded.shape
        i_pts = centres[pair.page_id]
        if len(i_pts) and rng.random() < ink_prob:
            cy_hr, cx_hr = i_pts[int(rng.integers(len(i_pts)))]
            y = int(np.clip(cy_hr // scale - size // 2, 0, h_lr - size))
            x = int(np.clip(cx_hr // scale - size // 2, 0, w_lr - size))
        else:
            y = int(rng.integers(0, h_lr - size + 1))
            x = int(rng.integers(0, w_lr - size + 1))
        deg, clean, ink, prot = crop_aligned_patch(pair, y, x, size, scale)
        ink_f = ink.astype(np.float32)
        prot_f = prot.astype(np.float32)
        if include_holes and pair.holes is not None:
            h_crop = pair.holes[y * scale:y * scale + hr_size, x * scale:x * scale + hr_size].astype(np.float32)
        else:
            h_crop = np.zeros((hr_size, hr_size), dtype=np.float32)
        deg, clean, ink_f, prot_f, h_crop = apply_halftone_augment(
            deg, clean, ink_f, prot_f, h_crop, cfg, rng, scale)
        deg, clean, ink_f, prot_f, h_crop = apply_small_text_augment(
            deg, clean, ink_f, prot_f, h_crop, cfg, rng, scale, font_paths)
        xs.append(photometric_augment(deg, cfg, rng))
        ys.append(clean)
        inks.append(ink_f)
        prots.append(prot_f)
        if include_holes:
            holes_list.append(h_crop)
    to = lambda a: torch.from_numpy(np.stack(a)).to(device)
    if include_holes:
        return to(xs), to(ys), to(inks), to(prots), to(holes_list)
    if include_protection:
        return to(xs), to(ys), to(inks), to(prots)
    return to(xs), to(ys), to(inks)


def fixed_val_patches(pairs: list[Pair], cfg: dict, include_protection: bool = False,
                      include_holes: bool = False):
    rng = np.random.default_rng(cfg["seed"] + 1)
    centres = {p.page_id: _ink_centres(p) for p in pairs}
    # Half of the patches are centred on ink so validation reflects glyph quality, not paper.
    vcfg = dict(cfg, batch=cfg["val_patches"], ink_patch_prob=0.5, augment=None, halftone_augment=None)
    return make_batch(pairs, centres, vcfg, rng, torch.device("cpu"),
                      include_protection=include_protection, include_holes=include_holes)


def evaluate_patches(model: RestorationNet, data, device: torch.device, cfg: dict) -> dict:
    if len(data) == 5:
        x, y, ink, prot, holes = (t.to(device) for t in data)
    elif len(data) == 4:
        x, y, ink, prot = (t.to(device) for t in data)
        holes = None
    else:
        x, y, ink = (t.to(device) for t in data)
        prot = None
        holes = None
    model.eval()
    with torch.no_grad():
        pred, mask_logits = model.forward_with_aux(x)
        loss, parts = loss_fn(pred, y, ink, cfg, protection=prot, mask_logits=mask_logits, holes=holes)
        mse = float(((pred - y) ** 2).mean())
        ref_in = x if x.shape[-2:] == y.shape[-2:] else F.interpolate(x, size=y.shape[-2:], mode="nearest")
        base_mse = float(((ref_in - y) ** 2).mean())
    model.train()
    psnr = lambda m: 10 * math.log10(1.0 / max(m, 1e-12))
    out = {"val_loss": float(loss), "val_l1": parts["l1"], "val_ssim": parts["ssim"],
           "val_psnr": psnr(mse), "input_psnr": psnr(base_mse)}
    for key in ("grad", "stroke", "counter", "protect", "protect_chroma", "chroma", "aux_mask"):
        if key in parts:
            out[f"val_{key}"] = parts[key]
    return out


def _git_commit() -> str:
    try:
        return subprocess.run(["git", "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def train(config_path: Path, dataset: Path, out_dir: Path, fonts_dir: Path | None = None) -> dict:
    cfg = load_config(config_path)
    if out_dir.exists() and any(out_dir.iterdir()):
        raise TrainConfigError(f"output directory must be empty: {out_dir}")
    out_dir.mkdir(parents=True, exist_ok=True)

    resolved_fonts_dir = fonts_dir if fonts_dir is not None else (dataset.parent / "fonts")
    font_paths = _resolve_font_paths(resolved_fonts_dir)
    if cfg.get("small_text_augment") and not font_paths:
        raise TrainConfigError(
            f"small_text_augment configured but no OFL fonts found under {resolved_fonts_dir}; pass --fonts-dir"
        )

    torch.manual_seed(cfg["seed"])
    rng = np.random.default_rng(cfg["seed"])
    device = pick_device(cfg["device"])
    model_cfg = ModelConfig.from_json(cfg["model"])
    train_pairs = load_pairs(dataset, "train", scale=model_cfg.scale)
    val_pairs = load_pairs(dataset, "val", scale=model_cfg.scale)
    centres = {p.page_id: _ink_centres(p) for p in train_pairs}
    val_data = fixed_val_patches(val_pairs, cfg, include_protection=True, include_holes=True)

    model = RestorationNet(model_cfg).to(device).train()
    opt = torch.optim.AdamW(model.parameters(), lr=cfg["lr"], weight_decay=cfg.get("weight_decay", 0.0))
    warmup = max(int(cfg["steps"] * 0.03), 1)
    sched = torch.optim.lr_scheduler.LambdaLR(
        opt, lambda s: min((s + 1) / warmup, 0.5 * (1 + math.cos(math.pi * min(s / cfg["steps"], 1.0))) + 0.01))

    (out_dir / "config.json").write_text(json.dumps(cfg, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    meta = {
        "dataset_manifest_sha256": sha256_file(dataset / "manifest.json"),
        "generator_version": GENERATOR_VERSION,
        "git_commit": _git_commit(),
        "torch": torch.__version__,
        "device": str(device),
        "scale": model_cfg.scale,
        "aux_mask_head": model_cfg.aux_mask_head,
        "aux_residual_split": model_cfg.aux_residual_split,
        "train_pages": len(train_pairs),
        "val_pages": len(val_pairs),
        "parameters": count_parameters(model),
        "license": "MIT OR Apache-2.0",
        "pretrained_weights": "none (random initialisation)",
        "splits_read": ["train", "val"],
        "small_text_augment_enabled": bool(cfg.get("small_text_augment") and font_paths),
        "small_text_fonts_count": len(font_paths),
    }
    (out_dir / "meta.json").write_text(json.dumps(meta, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    def save(name: str, step: int, metrics: dict) -> None:
        torch.save({"model": {k: v.cpu() for k, v in model.state_dict().items()},
                    "model_config": model_cfg.to_json(), "step": step, "val": metrics}, out_dir / name)

    best, log = math.inf, (out_dir / "train_log.jsonl").open("w", encoding="utf-8")
    start = time.time()
    last_val = {}
    for step in range(1, cfg["steps"] + 1):
        x, y, ink, prot, holes = make_batch(train_pairs, centres, cfg, rng, device,
                                            include_protection=True, include_holes=True,
                                            font_paths=font_paths)
        pred, mask_logits = model.forward_with_aux(x)
        loss, parts = loss_fn(pred, y, ink, cfg, protection=prot, mask_logits=mask_logits, holes=holes)
        if not torch.isfinite(loss):
            raise RuntimeError(f"non-finite loss at step {step}")
        opt.zero_grad(set_to_none=True)
        loss.backward()
        torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
        opt.step()
        sched.step()
        record = {"step": step, "loss": float(loss.detach()), "lr": sched.get_last_lr()[0], **parts}
        if step % cfg["val_every"] == 0 or step == cfg["steps"]:
            last_val = evaluate_patches(model, val_data, device, cfg)
            record.update(last_val)
            record["elapsed_s"] = round(time.time() - start, 1)
            print(f"[step {step}/{cfg['steps']}] val_loss={last_val['val_loss']:.4f} "
                  f"val_psnr={last_val['val_psnr']:.2f} (in={last_val['input_psnr']:.2f}) "
                  f"elapsed={record['elapsed_s']}s", flush=True)
            if last_val["val_loss"] < best:
                best = last_val["val_loss"]
                save("ckpt_best.pt", step, last_val)
        log.write(json.dumps(record, sort_keys=True) + "\n")
        log.flush()
    save("ckpt_last.pt", cfg["steps"], last_val)
    log.close()
    return {"best_val_loss": best, "final": last_val, "meta": meta}


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(prog="docres.train")
    p.add_argument("--config", type=Path, required=True)
    p.add_argument("--dataset", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--fonts-dir", type=Path, default=None, help="optional OFL fonts dir for small_text_augment")
    args = p.parse_args(argv)
    try:
        result = train(args.config, args.dataset, args.out, fonts_dir=args.fonts_dir)
    except (TrainConfigError, OSError, RuntimeError, ValueError) as exc:
        print(f"error: {exc}")
        return 2
    print(json.dumps({"best_val_loss": result["best_val_loss"], "final": result["final"]}, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
