"""Deterministic dataset generation with all-or-nothing output."""

from __future__ import annotations

import json
import os
import platform
import shutil
import time
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import PIL
from PIL import Image, features

from . import GENERATOR_VERSION, schema
from .degrade import FAMILIES, NEUTRAL, apply_degradation, sample_params
from .fonts import FONT_MANIFEST, load_font, sha256_file
from .layout import TEMPLATES, render_page
from .stages import PROFILES, apply_stages, sample_stages

# Families never cross splits. The second-order profiles differ in strength, so val and
# test hold out stronger degradations than train sees.
SPLIT_FAMILIES = {
    "train": ["blur-lowres", "motion-fade", "second-order-mild", "faded-scan"],
    "val": ["illum-noise", "second-order-mid"],
    "test": ["jpeg-rotate", "second-order-full"],
}
DEFAULT_COUNTS = {"train": 8, "val": 4, "test": 4}
# Pillow stamps the current time into the PDF unless dates are given, which breaks byte equality.
_PDF_EPOCH = time.gmtime(946684800)
MAX_BASE_SEED = 99_999
MAX_PAGES_PER_SPLIT = 9_999


class GenerationError(ValueError):
    pass


@dataclass(frozen=True)
class GenerationSpec:
    out_dir: Path
    fonts_dir: Path
    font_id: str = "biz-udpgothic-regular"
    font_ids: tuple[str, ...] | None = None
    scale: int = 1
    base_seed: int = 0
    counts: tuple[tuple[str, int], ...] = tuple(DEFAULT_COUNTS.items())
    size_px: tuple[int, int] = (1240, 1754)
    dpi: int = 150
    # Disables sinc stages in the second-order profiles; all random draws are still made,
    # so a sinc / no-sinc pair from one seed differs only by sinc.
    sinc: bool = True


def page_seed(base_seed: int, split: str, index: int) -> int:
    # Split offset keeps seeds disjoint across splits by construction.
    return schema.SPLITS.index(split) * 10**9 + base_seed * 10**4 + index


def _resolve_font_ids(spec: GenerationSpec) -> tuple[str, ...]:
    raw = spec.font_ids if spec.font_ids is not None else (spec.font_id,)
    deduped = tuple(dict.fromkeys(raw))
    if not deduped:
        raise GenerationError("at least one font id is required")
    for fid in deduped:
        if fid not in FONT_MANIFEST:
            raise GenerationError(f"unknown font id {fid!r}")
    return deduped


def _validate_spec(spec: GenerationSpec) -> tuple[dict[str, int], tuple[str, ...]]:
    if not 0 <= spec.base_seed <= MAX_BASE_SEED:
        raise GenerationError(f"base_seed must be within [0, {MAX_BASE_SEED}]")
    if spec.dpi not in schema.DPI_VALUES:
        raise GenerationError(f"dpi must be one of {list(schema.DPI_VALUES)}")
    if spec.scale not in (1, 2):
        raise GenerationError("scale must be 1 or 2")
    lo, hi = schema.PAGE_SIZE_RANGE_PX
    if len(spec.size_px) != 2 or not all(lo <= v <= hi for v in spec.size_px):
        raise GenerationError(f"page size must be within [{lo}, {hi}] px per side")
    if spec.scale == 2 and (spec.size_px[0] % 2 or spec.size_px[1] % 2):
        raise GenerationError("page size dimensions must be even when scale == 2")
    counts = dict(spec.counts)
    if set(counts) != set(schema.SPLITS):
        raise GenerationError(f"counts must define exactly {list(schema.SPLITS)}")
    for split, n in counts.items():
        if not 0 <= n <= MAX_PAGES_PER_SPLIT:
            raise GenerationError(f"count for {split} must be within [0, {MAX_PAGES_PER_SPLIT}]")
    font_ids = _resolve_font_ids(spec)
    if spec.out_dir.exists() and (not spec.out_dir.is_dir() or any(spec.out_dir.iterdir())):
        raise GenerationError(f"output directory must not exist or must be empty: {spec.out_dir}")
    return counts, font_ids


def _write_json(path: Path, obj) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(obj, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def _file_entry(root: Path, rel: str) -> dict:
    return {"path": rel, "sha256": sha256_file(root / rel)}


def _downsample_2x_area(img: Image.Image) -> Image.Image:
    """Exact 2x2 block average with zero 0.5 px subpixel shift."""
    arr = np.asarray(img.convert("RGB"), dtype=np.float64)
    h, w, _ = arr.shape
    lr = np.rint(arr.reshape(h // 2, 2, w // 2, 2, 3).mean(axis=(1, 3))).astype(np.uint8)
    return Image.fromarray(lr)


def _build_page(root: Path, split: str, index: int, spec: GenerationSpec, font_id: str,
                font_path: Path, font_sha: str, families: list[str], templates: list[str]) -> dict:
    page_id = f"{split}-{index:04d}"
    seed = page_seed(spec.base_seed, split, index)
    rng = np.random.default_rng(seed)
    template_id = templates[index % len(templates)]
    family = families[index % len(families)]

    page = render_page(template_id, spec.size_px, spec.dpi, str(font_path), rng)
    if family in PROFILES:
        # Multi-stage profiles keep the single-stage params neutral; the stages carry the values.
        params = dict(NEUTRAL)
        stages = sample_stages(family, rng, spec.sinc)
        degraded = apply_stages(page.image, stages, seed)
        degradation = {"family": family, "params": params, "stages": stages, "sinc": spec.sinc}
    else:
        params = sample_params(family, rng)
        degraded = apply_degradation(page.image, params, seed)
        degradation = {"family": family, "params": params}

    paths = {
        "clean_png": f"clean/{page_id}.png",
        "degraded_png": f"degraded/{page_id}.png",
        "degraded_pdf": f"pdf/{page_id}.pdf",
        "protection_mask_png": f"masks/{page_id}.png",
    }
    if spec.scale == 2:
        paths["degraded_lr_png"] = f"degraded_lr/{page_id}.png"
    for rel in paths.values():
        (root / rel).parent.mkdir(parents=True, exist_ok=True)
    page.image.save(root / paths["clean_png"], dpi=(spec.dpi, spec.dpi))
    degraded.save(root / paths["degraded_png"], dpi=(spec.dpi, spec.dpi))
    if spec.scale == 2:
        degraded_lr = _downsample_2x_area(degraded)
        lr_dpi = max(spec.dpi // 2, 1)
        degraded_lr.save(root / paths["degraded_lr_png"], dpi=(lr_dpi, lr_dpi))
    degraded.save(root / paths["degraded_pdf"], "PDF", resolution=float(spec.dpi),
                  creationDate=_PDF_EPOCH, modDate=_PDF_EPOCH)
    page.mask.save(root / paths["protection_mask_png"], dpi=(spec.dpi, spec.dpi))

    lines = page.lines
    meta = {
        "schema": schema.PAGE_SCHEMA,
        "page_id": page_id,
        "split": split,
        "seed": seed,
        "template_id": template_id,
        "orientation": page.orientation,
        "dpi": spec.dpi,
        "size_px": list(spec.size_px),
        "font": {"id": font_id, "sha256": font_sha},
        "degradation": degradation,
        "ground_truth": "\n".join(ln["text"] for ln in sorted(lines, key=lambda ln: ln["reading_order"])),
        "lines": lines,
        "topology_regions": page.topology_regions,
        "protection_regions": page.protection_regions,
        "files": {key: _file_entry(root, rel) for key, rel in paths.items()},
    }
    schema.validate_page(meta)
    _write_json(root / f"meta/{page_id}.json", meta)
    return meta


def _environment() -> dict:
    return {
        "python": platform.python_version(),
        "pillow": PIL.__version__,
        "numpy": np.__version__,
        "freetype": features.version("freetype2") or "unknown",
    }


def generate(spec: GenerationSpec) -> Path:
    counts, font_ids = _validate_spec(spec)
    loaded_fonts = [load_font(spec.fonts_dir, fid) for fid in font_ids]

    spec.out_dir.parent.mkdir(parents=True, exist_ok=True)
    staging = spec.out_dir.parent / f".{spec.out_dir.name}.part-{os.getpid()}"
    if staging.exists():
        shutil.rmtree(staging)
    staging.mkdir()
    try:
        templates = sorted(TEMPLATES)
        pages, split_info = [], {}
        for split in schema.SPLITS:
            families = SPLIT_FAMILIES[split]
            assert all(f in FAMILIES or f in PROFILES for f in families)
            seeds = []
            for index in range(counts[split]):
                font_path, font_spec = loaded_fonts[index % len(loaded_fonts)]
                meta = _build_page(staging, split, index, spec, font_spec.id, font_path,
                                   font_spec.font_sha256, families, templates)
                seeds.append(meta["seed"])
                pages.append({
                    "page_id": meta["page_id"], "split": split,
                    "meta_path": f"meta/{meta['page_id']}.json",
                    "meta_sha256": sha256_file(staging / f"meta/{meta['page_id']}.json"),
                })
            split_info[split] = {
                "count": counts[split],
                "templates": templates if counts[split] else [],
                "degradation_families": families,
                "seeds": seeds,
            }

        licenses = staging / "licenses"
        licenses.mkdir()
        manifest_fonts = []
        for font_path, font_spec in loaded_fonts:
            shutil.copyfile(font_path.parent / font_spec.license_filename, licenses / f"{font_spec.id}-OFL.txt")
            manifest_fonts.append({
                "id": font_spec.id,
                "sha256": font_spec.font_sha256,
                "license": font_spec.license_name,
                "license_file_sha256": font_spec.license_sha256,
            })
        (staging / "LICENSE-DATA.txt").write_text(
            "Generated images, PDFs and annotations: Apache-2.0 (SPDX: Apache-2.0).\n"
            "The font is not redistributed here; its OFL text is in licenses/.\n", encoding="utf-8")

        manifest = {
            "schema": schema.MANIFEST_SCHEMA,
            "generator_version": GENERATOR_VERSION,
            "environment": _environment(),
            "license": {"generated_data": "Apache-2.0", "generator_code": "MIT OR Apache-2.0"},
            "fonts": manifest_fonts,
            "splits": split_info,
            "pages": pages,
        }
        schema.validate_manifest(manifest)
        _write_json(staging / "manifest.json", manifest)

        if spec.out_dir.exists():
            spec.out_dir.rmdir()
        staging.replace(spec.out_dir)
    except BaseException:
        shutil.rmtree(staging, ignore_errors=True)
        raise
    return spec.out_dir / "manifest.json"
