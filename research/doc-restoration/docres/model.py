"""Depthwise-separable U-Net for 1x/2x text-first document restoration.

Operator choices keep the exported graph simple for pure-Rust runtimes (`tract-onnx 0.23.11`):
BatchNorm (folded into convolutions at export), ReLU, strided convolutions for downsampling,
PixelShuffle (`DepthToSpace`) for upsampling, and optional Sigmoid-gated residual masking.
There is no GroupNorm and every shape is static.
"""

from __future__ import annotations

from dataclasses import asdict, dataclass

import torch
from torch import nn


@dataclass(frozen=True)
class ModelConfig:
    width: int = 16
    blocks: tuple[int, int, int] = (1, 1, 2)
    expansion: int = 2
    scale: int = 1
    aux_mask_head: bool = False
    aux_residual_split: bool = False

    def __post_init__(self) -> None:
        if self.scale not in (1, 2):
            raise ValueError(f"scale must be 1 or 2, got {self.scale}")

    def to_json(self) -> dict:
        d = asdict(self)
        d["blocks"] = list(self.blocks)
        return d

    @staticmethod
    def from_json(d: dict) -> "ModelConfig":
        return ModelConfig(
            width=int(d["width"]),
            blocks=tuple(int(b) for b in d["blocks"]),
            expansion=int(d["expansion"]),
            scale=int(d.get("scale", 1)),
            aux_mask_head=bool(d.get("aux_mask_head", False)),
            aux_residual_split=bool(d.get("aux_residual_split", False)),
        )


class Block(nn.Module):
    def __init__(self, channels: int, expansion: int):
        super().__init__()
        hidden = channels * expansion
        self.body = nn.Sequential(
            nn.Conv2d(channels, channels, 3, padding=1, groups=channels, bias=False),
            nn.Conv2d(channels, hidden, 1, bias=False),
            nn.BatchNorm2d(hidden),
            nn.ReLU(inplace=True),
            nn.Conv2d(hidden, channels, 1, bias=False),
            nn.BatchNorm2d(channels),
        )

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        return x + self.body(x)


def _stage(channels: int, count: int, expansion: int) -> nn.Sequential:
    return nn.Sequential(*[Block(channels, expansion) for _ in range(count)])


class RestorationNet(nn.Module):
    """Predicts a residual (optionally gated by an auxiliary text mask) clamped to [0, 1]."""

    def __init__(self, cfg: ModelConfig):
        super().__init__()
        self.cfg = cfg
        self.scale = cfg.scale
        self.aux_mask_head = cfg.aux_mask_head
        self.aux_residual_split = cfg.aux_residual_split
        w = cfg.width
        e = cfg.expansion
        self.head = nn.Conv2d(3, w, 3, padding=1)
        self.enc0 = _stage(w, cfg.blocks[0], e)
        self.down0 = nn.Conv2d(w, 2 * w, 3, stride=2, padding=1)
        self.enc1 = _stage(2 * w, cfg.blocks[1], e)
        self.down1 = nn.Conv2d(2 * w, 4 * w, 3, stride=2, padding=1)
        self.mid = _stage(4 * w, cfg.blocks[2], e)
        self.up1 = nn.Sequential(nn.Conv2d(4 * w, 8 * w, 1), nn.PixelShuffle(2))
        self.dec1 = _stage(2 * w, cfg.blocks[1], e)
        self.up0 = nn.Sequential(nn.Conv2d(2 * w, 4 * w, 1), nn.PixelShuffle(2))
        self.dec0 = _stage(w, cfg.blocks[0], e)

        if self.scale == 2:
            # Frozen zero-shift 2x skip upsampler using only Conv + DepthToSpace.
            skip_conv = nn.Conv2d(3, 12, 1, bias=False)
            with torch.no_grad():
                skip_conv.weight.zero_()
                for c in range(3):
                    for k in range(4):
                        skip_conv.weight[c * 4 + k, c, 0, 0] = 1.0
            skip_conv.weight.requires_grad_(False)
            self.skip_conv = skip_conv
            self.skip_shuffle = nn.PixelShuffle(2)
            self.up_sr = nn.Sequential(
                nn.Conv2d(w, 4 * w, 3, padding=1),
                nn.ReLU(inplace=True),
                nn.PixelShuffle(2),
            )
        else:
            self.skip_conv = None
            self.skip_shuffle = None
            self.up_sr = None

        self.mask_head = nn.Conv2d(w, 1, 1) if self.aux_mask_head else None
        self.tail = nn.Conv2d(w, 3, 3, padding=1)
        # Start as the identity so early training only has to learn the correction.
        nn.init.zeros_(self.tail.weight)
        nn.init.zeros_(self.tail.bias)
        if self.aux_mask_head and self.aux_residual_split:
            self.text_tail = nn.Conv2d(w, 3, 3, padding=1)
            nn.init.zeros_(self.text_tail.weight)
            nn.init.zeros_(self.text_tail.bias)
        else:
            self.text_tail = None

    def forward_with_aux(self, x: torch.Tensor) -> tuple[torch.Tensor, torch.Tensor | None]:
        s0 = self.enc0(self.head(x))
        s1 = self.enc1(self.down0(s0))
        m = self.mid(self.down1(s1))
        d1 = self.dec1(self.up1(m) + s1)
        d0 = self.dec0(self.up0(d1) + s0)
        if self.scale == 2:
            feat = self.up_sr(d0)
            base = self.skip_shuffle(self.skip_conv(x))
        else:
            feat = d0
            base = x
        mask_logits = None
        if self.mask_head is not None:
            mask_logits = self.mask_head(feat)
            if self.text_tail is not None:
                # Base residual handles smooth paper/illumination/denoise; text_tail sharpens gated text.
                delta = self.tail(feat) + torch.sigmoid(mask_logits) * self.text_tail(feat)
            else:
                delta = torch.sigmoid(mask_logits) * self.tail(feat)
        else:
            delta = self.tail(feat)
        return torch.clamp(base + delta, 0.0, 1.0), mask_logits

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        out, _ = self.forward_with_aux(x)
        return out


def count_parameters(model: nn.Module) -> int:
    return sum(p.numel() for p in model.parameters())
