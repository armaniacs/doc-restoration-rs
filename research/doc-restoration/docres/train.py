"""Train the restoration network from scratch on the synthetic train split.

Only train (fitting) and val (model selection) are read; the data loader refuses test.
Requires the training extras (torch). Run: python -m docres.train --config C --dataset D --out O
"""

from __future__ import annotations

import argparse
import json
import math
import subprocess
import time
from pathlib import Path

import numpy as np
import torch
import torch.nn.functional as F

from . import GENERATOR_VERSION
from .data import Pair, load_pairs, sample_patch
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


def loss_fn(pred: torch.Tensor, target: torch.Tensor, ink: torch.Tensor, cfg: dict) -> tuple[torch.Tensor, dict]:
    # Ink pixels are a small share of a page; upweighting them keeps the model from settling on
    # a blank-paper solution that already scores well on plain L1.
    weight = 1.0 + cfg["ink_weight"] * ink.unsqueeze(1)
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
    return total, parts


def _ink_centres(pair: Pair) -> np.ndarray:
    return np.argwhere(pair.ink)


def photometric_augment(deg: np.ndarray, cfg: dict, rng: np.random.Generator) -> np.ndarray:
    """Input-only illumination ramp and Gaussian noise; the target patch is left untouched.

    The ranges are narrower than the illum-noise family's, so that family stays mostly
    unseen; any overlap is stated in the results memo.
    """
    aug = cfg.get("augment")
    if not aug or rng.random() >= aug["prob"]:
        return deg
    size = deg.shape[-1]
    depth = rng.uniform(0.0, aug["illumination_max"])
    ramp = np.linspace(1.0 - depth, 1.0, size, dtype=np.float32)
    if rng.random() < 0.5:
        ramp = ramp[::-1]
    deg = deg * (ramp[None, None, :] if rng.random() < 0.5 else ramp[None, :, None])
    sigma = rng.uniform(0.0, aug["noise_sigma_max"]) / 255.0
    deg = deg + rng.normal(0.0, sigma, deg.shape).astype(np.float32)
    return np.clip(deg, 0.0, 1.0).astype(np.float32)


def make_batch(pairs: list[Pair], centres: dict[str, np.ndarray], cfg: dict, rng: np.random.Generator,
               device: torch.device) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    size = cfg["patch"]
    xs, ys, inks = [], [], []
    for _ in range(cfg["batch"]):
        pair = pairs[int(rng.integers(len(pairs)))]
        h, w, _ = pair.clean.shape
        pts = centres[pair.page_id]
        if len(pts) and rng.random() < cfg["ink_patch_prob"]:
            cy, cx = pts[int(rng.integers(len(pts)))]
            y = int(np.clip(cy - size // 2, 0, h - size))
            x = int(np.clip(cx - size // 2, 0, w - size))
            sl = (slice(y, y + size), slice(x, x + size))
            deg, clean, ink = (pair.degraded[sl].transpose(2, 0, 1), pair.clean[sl].transpose(2, 0, 1), pair.ink[sl])
        else:
            deg, clean, ink = sample_patch(pair, size, rng)
        xs.append(photometric_augment(deg, cfg, rng))
        ys.append(clean)
        inks.append(ink.astype(np.float32))
    to = lambda a: torch.from_numpy(np.stack(a)).to(device)
    return to(xs), to(ys), to(inks)


def fixed_val_patches(pairs: list[Pair], cfg: dict) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
    rng = np.random.default_rng(cfg["seed"] + 1)
    centres = {p.page_id: _ink_centres(p) for p in pairs}
    # Half of the patches are centred on ink so validation reflects glyph quality, not paper.
    vcfg = dict(cfg, batch=cfg["val_patches"], ink_patch_prob=0.5, augment=None)
    return make_batch(pairs, centres, vcfg, rng, torch.device("cpu"))


def evaluate_patches(model: RestorationNet, data, device: torch.device, cfg: dict) -> dict:
    x, y, ink = (t.to(device) for t in data)
    model.eval()
    with torch.no_grad():
        pred = model(x)
        loss, parts = loss_fn(pred, y, ink, cfg)
        mse = float(((pred - y) ** 2).mean())
        base_mse = float(((x - y) ** 2).mean())
    model.train()
    psnr = lambda m: 10 * math.log10(1.0 / max(m, 1e-12))
    return {"val_loss": float(loss), "val_l1": parts["l1"], "val_ssim": parts["ssim"],
            "val_psnr": psnr(mse), "input_psnr": psnr(base_mse)}


def _git_commit() -> str:
    try:
        return subprocess.run(["git", "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"


def train(config_path: Path, dataset: Path, out_dir: Path) -> dict:
    cfg = load_config(config_path)
    if out_dir.exists() and any(out_dir.iterdir()):
        raise TrainConfigError(f"output directory must be empty: {out_dir}")
    out_dir.mkdir(parents=True, exist_ok=True)

    torch.manual_seed(cfg["seed"])
    rng = np.random.default_rng(cfg["seed"])
    device = pick_device(cfg["device"])
    train_pairs = load_pairs(dataset, "train")
    val_pairs = load_pairs(dataset, "val")
    centres = {p.page_id: _ink_centres(p) for p in train_pairs}
    val_data = fixed_val_patches(val_pairs, cfg)

    model_cfg = ModelConfig.from_json(cfg["model"])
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
        "train_pages": len(train_pairs),
        "val_pages": len(val_pairs),
        "parameters": count_parameters(model),
        "license": "MIT OR Apache-2.0",
        "pretrained_weights": "none (random initialisation)",
        "splits_read": ["train", "val"],
    }
    (out_dir / "meta.json").write_text(json.dumps(meta, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    def save(name: str, step: int, metrics: dict) -> None:
        torch.save({"model": {k: v.cpu() for k, v in model.state_dict().items()},
                    "model_config": model_cfg.to_json(), "step": step, "val": metrics}, out_dir / name)

    best, log = math.inf, (out_dir / "train_log.jsonl").open("w", encoding="utf-8")
    start = time.time()
    last_val = {}
    for step in range(1, cfg["steps"] + 1):
        x, y, ink = make_batch(train_pairs, centres, cfg, rng, device)
        loss, parts = loss_fn(model(x), y, ink, cfg)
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
    args = p.parse_args(argv)
    try:
        result = train(args.config, args.dataset, args.out)
    except (TrainConfigError, OSError, RuntimeError, ValueError) as exc:
        print(f"error: {exc}")
        return 2
    print(json.dumps({"best_val_loss": result["best_val_loss"], "final": result["final"]}, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
