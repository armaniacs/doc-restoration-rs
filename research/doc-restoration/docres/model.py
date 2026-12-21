"""Depthwise-separable U-Net for same-resolution document restoration.

Operator choices keep the exported graph simple for pure-Rust runtimes: BatchNorm (folded
into the convolutions at export), ReLU, strided convolutions for downsampling and
PixelShuffle for upsampling. There is no GroupNorm and every shape is static.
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

    def to_json(self) -> dict:
        d = asdict(self)
        d["blocks"] = list(self.blocks)
        return d

    @staticmethod
    def from_json(d: dict) -> "ModelConfig":
        return ModelConfig(width=int(d["width"]), blocks=tuple(int(b) for b in d["blocks"]),
                           expansion=int(d["expansion"]))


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
    """Predicts a residual added to the input; the output is clamped to [0, 1]."""

    def __init__(self, cfg: ModelConfig):
        super().__init__()
        self.cfg = cfg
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
        self.tail = nn.Conv2d(w, 3, 3, padding=1)
        # Start as the identity so early training only has to learn the correction.
        nn.init.zeros_(self.tail.weight)
        nn.init.zeros_(self.tail.bias)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        s0 = self.enc0(self.head(x))
        s1 = self.enc1(self.down0(s0))
        m = self.mid(self.down1(s1))
        d1 = self.dec1(self.up1(m) + s1)
        d0 = self.dec0(self.up0(d1) + s0)
        return torch.clamp(x + self.tail(d0), 0.0, 1.0)


def count_parameters(model: nn.Module) -> int:
    return sum(p.numel() for p in model.parameters())
