"""Versioned output schemas shared by the dataset generator and the evaluation harness.

Validators are hand-written so that the research package needs only Pillow and NumPy.
Every validator raises SchemaError with a JSON-path-like location.
"""

from __future__ import annotations

import math
import re
from pathlib import PurePosixPath
from typing import Any, Callable

PAGE_SCHEMA = "docres.page/1"
MANIFEST_SCHEMA = "docres.manifest/1"
EVAL_REPORT_SCHEMA = "docres.eval-report/1"
REPRO_MANIFEST_SCHEMA = "docres.repro-manifest/1"

SPLITS = ("train", "val", "test")
ORIENTATIONS = ("horizontal", "vertical", "mixed")
DPI_VALUES = (150, 300)
TOPOLOGY_KINDS = ("counter", "dakuten", "handakuten", "punctuation", "small_kana", "many_strokes")
PROTECTION_KINDS = ("photo", "light_gray", "bright_yellow", "red_text", "bleed_through")

# Closed ranges for every degradation parameter. Generators must reject values outside.
# Extra keys are rejected so that new degradations extend the schema explicitly.
DEGRADATION_RANGES: dict[str, tuple[float, float]] = {
    "blur_sigma": (0.0, 3.0),
    "motion_length_px": (0.0, 7.0),
    "downscale": (1.0, 4.0),
    "fade": (0.0, 0.5),
    "illumination": (0.0, 0.4),
    "noise_sigma": (0.0, 30.0),
    "jpeg_quality": (30.0, 95.0),
    "rotation_deg": (-3.0, 3.0),
}
PAGE_SIZE_RANGE_PX = (64, 4096)

_SHA256 = re.compile(r"^[0-9a-f]{64}$")
_ID = re.compile(r"^[a-z0-9][a-z0-9_.-]*$")


class SchemaError(ValueError):
    pass


def _fail(path: str, msg: str) -> None:
    raise SchemaError(f"{path}: {msg}")


def _obj(value: Any, path: str, required: dict[str, Callable[[Any, str], None]],
         optional: dict[str, Callable[[Any, str], None]] | None = None) -> None:
    if not isinstance(value, dict):
        _fail(path, "expected object")
    optional = optional or {}
    for key in value:
        if key not in required and key not in optional:
            _fail(f"{path}.{key}", "unknown field")
    for key, check in required.items():
        if key not in value:
            _fail(f"{path}.{key}", "missing required field")
        check(value[key], f"{path}.{key}")
    for key, check in optional.items():
        if key in value:
            check(value[key], f"{path}.{key}")


def _str(value: Any, path: str) -> None:
    if not isinstance(value, str):
        _fail(path, "expected string")


def _nonempty_str(value: Any, path: str) -> None:
    _str(value, path)
    if not value:
        _fail(path, "must not be empty")


def _id(value: Any, path: str) -> None:
    _str(value, path)
    if not _ID.match(value):
        _fail(path, "must match [a-z0-9][a-z0-9_.-]*")


def _sha256(value: Any, path: str) -> None:
    _str(value, path)
    if not _SHA256.match(value):
        _fail(path, "expected 64 lowercase hex characters")


def _int(value: Any, path: str) -> None:
    if isinstance(value, bool) or not isinstance(value, int):
        _fail(path, "expected integer")


def _num(value: Any, path: str) -> None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        _fail(path, "expected number")
    if not math.isfinite(value):
        _fail(path, "must be finite")


def _nonneg_num(value: Any, path: str) -> None:
    _num(value, path)
    if value < 0:
        _fail(path, "must be >= 0")


def _enum(allowed: tuple) -> Callable[[Any, str], None]:
    def check(value: Any, path: str) -> None:
        if value not in allowed:
            _fail(path, f"must be one of {list(allowed)}")
    return check


def _list(item: Callable[[Any, str], None]) -> Callable[[Any, str], None]:
    def check(value: Any, path: str) -> None:
        if not isinstance(value, list):
            _fail(path, "expected array")
        for i, v in enumerate(value):
            item(v, f"{path}[{i}]")
    return check


def _bool(value: Any, path: str) -> None:
    if not isinstance(value, bool):
        _fail(path, "expected boolean")


def _bbox(value: Any, path: str) -> None:
    """Pixel box [x0, y0, x1, y1] on the clean page; x1 > x0 and y1 > y0."""
    if not isinstance(value, list) or len(value) != 4:
        _fail(path, "expected [x0, y0, x1, y1]")
    for i, v in enumerate(value):
        _int(v, f"{path}[{i}]")
    if value[0] < 0 or value[1] < 0 or value[2] <= value[0] or value[3] <= value[1]:
        _fail(path, "box must be non-negative with positive width and height")


def _size(value: Any, path: str) -> None:
    if not isinstance(value, list) or len(value) != 2:
        _fail(path, "expected [width, height]")
    lo, hi = PAGE_SIZE_RANGE_PX
    for i, v in enumerate(value):
        _int(v, f"{path}[{i}]")
        if not lo <= v <= hi:
            _fail(f"{path}[{i}]", f"must be within [{lo}, {hi}]")


def validate_degradation_params(params: Any, path: str = "params") -> None:
    if not isinstance(params, dict):
        _fail(path, "expected object")
    for key in params:
        if key not in DEGRADATION_RANGES:
            _fail(f"{path}.{key}", "unknown degradation parameter")
    for key, (lo, hi) in DEGRADATION_RANGES.items():
        if key not in params:
            _fail(f"{path}.{key}", "missing required field")
        _num(params[key], f"{path}.{key}")
        if not lo <= params[key] <= hi:
            _fail(f"{path}.{key}", f"must be within [{lo}, {hi}]")


KERNEL_SIZES = tuple(range(7, 22, 2))
INTERPOLATIONS = ("area", "bilinear", "bicubic")


def _span(lo: float, hi: float, hi2: float | None = None) -> dict:
    """Closed range for pass 1; pass 2 may narrow the upper bound (Real-ESRGAN second stage)."""
    return {"range": {1: (lo, hi), 2: (lo, hi if hi2 is None else hi2)}}


_SIGMA = _span(0.2, 3.0, 1.5)
_KERNEL = {"choice": KERNEL_SIZES}
_ANGLE = _span(-math.pi, math.pi)
_GAUSS = {"sigma_x": _SIGMA, "sigma_y": _SIGMA, "rotation_rad": _ANGLE, "kernel_size": _KERNEL}
_FLAG = {"choice": (0, 1)}

# Ranges follow Real-ESRGAN's published settings (survey report section C.1).
STAGE_SPECS: dict[str, dict[str, dict]] = {
    "blur-gaussian": _GAUSS,
    "blur-generalized": {**_GAUSS, "beta": _span(0.5, 4.0)},
    "blur-plateau": {**_GAUSS, "beta": _span(1.0, 2.0)},
    # The lower cutoff bound depends on kernel_size and final; checked in _stage_extra.
    "sinc": {"cutoff_rad": _span(math.pi / 5, math.pi), "kernel_size": _KERNEL, "final": _FLAG},
    "resize": {"scale": _span(0.15, 1.5, 1.2), "interpolation": {"choice": INTERPOLATIONS}},
    "noise-gaussian": {"sigma": _span(1.0, 30.0, 25.0), "gray": _FLAG},
    "noise-poisson": {"scale": _span(0.05, 3.0, 2.5), "gray": _FLAG},
    "jpeg": {"quality": _span(30.0, 95.0)},
    "restore-size": {},
}


def _validate_stage(value: Any, path: str) -> None:
    _obj(value, path, {"name": _id, "params": _dict}, {"pass": _enum((1, 2))})
    spec = STAGE_SPECS.get(value["name"])
    if spec is None:
        return  # unknown stage names are tolerated so the schema can be extended
    params, stage_pass = value["params"], value.get("pass", 1)
    for key in params:
        if key not in spec:
            _fail(f"{path}.params.{key}", "unknown stage parameter")
    for key, rule in spec.items():
        where = f"{path}.params.{key}"
        if key not in params:
            _fail(where, "missing required field")
        if "choice" in rule:
            if params[key] not in rule["choice"] or isinstance(params[key], bool):
                _fail(where, f"must be one of {list(rule['choice'])}")
        else:
            _num(params[key], where)
            lo, hi = rule["range"][stage_pass]
            if not lo <= params[key] <= hi:
                _fail(where, f"must be within [{lo}, {hi}] for pass {stage_pass}")
    if value["name"] == "sinc":
        floor = math.pi / 3 if params["final"] or params["kernel_size"] < 13 else math.pi / 5
        if params["cutoff_rad"] < floor:
            _fail(f"{path}.params.cutoff_rad", f"must be >= {floor} for this kernel size / final flag")


def _degradation(value: Any, path: str) -> None:
    _obj(value, path, {
        "family": _id,
        "params": validate_degradation_params,
    }, {
        # Ordered stage list for multi-stage profiles; absent for single-stage datasets.
        "stages": _list(_validate_stage),
        # Whether sinc filtering was enabled for the profile that produced this page.
        "sinc": _bool,
    })


def _dict(value: Any, path: str) -> None:
    if not isinstance(value, dict):
        _fail(path, "expected object")


def _ruby(value: Any, path: str) -> None:
    _obj(value, path, {
        "base_start": _int,
        "base_end": _int,
        "text": _nonempty_str,
        "bbox": _bbox,
    })
    if value["base_start"] < 0 or value["base_end"] <= value["base_start"]:
        _fail(path, "base_start/base_end must satisfy 0 <= start < end")


def _line(value: Any, path: str) -> None:
    _obj(value, path, {
        "id": _id,
        "text": _nonempty_str,
        "bbox": _bbox,
        "vertical": _bool,
        "reading_order": _int,
    }, {"ruby": _list(_ruby)})
    for j, r in enumerate(value.get("ruby", [])):
        if r["base_end"] > len(value["text"]):
            _fail(f"{path}.ruby[{j}]", "base range exceeds line text length")


def _topology_region(value: Any, path: str) -> None:
    _obj(value, path, {
        "char": _nonempty_str,
        "kind": _enum(TOPOLOGY_KINDS),
        "line_id": _id,
        "bbox": _bbox,
    })
    if len(value["char"]) != 1:
        _fail(f"{path}.char", "must be a single character")


def _protection_region(value: Any, path: str) -> None:
    _obj(value, path, {"kind": _enum(PROTECTION_KINDS), "bbox": _bbox})


def _files(value: Any, path: str) -> None:
    entry = lambda v, p: _obj(v, p, {"path": _nonempty_str, "sha256": _sha256})
    _obj(value, path, {
        "clean_png": entry,
        "degraded_png": entry,
        "degraded_pdf": entry,
        "protection_mask_png": entry,
    }, {
        "degraded_lr_png": entry,
    })


def validate_page(meta: Any) -> None:
    """Validate one page metadata record (docres.page/1)."""
    _obj(meta, "page", {
        "schema": lambda v, p: v == PAGE_SCHEMA or _fail(p, f"must equal {PAGE_SCHEMA}"),
        "page_id": _id,
        "split": _enum(SPLITS),
        "seed": _int,
        "template_id": _id,
        "orientation": _enum(ORIENTATIONS),
        "dpi": _enum(DPI_VALUES),
        "size_px": _size,
        "font": lambda v, p: _obj(v, p, {"id": _id, "sha256": _sha256}),
        "degradation": _degradation,
        "ground_truth": _nonempty_str,
        "lines": _list(_line),
        "topology_regions": _list(_topology_region),
        "protection_regions": _list(_protection_region),
        "files": _files,
    })
    if meta["seed"] < 0:
        _fail("page.seed", "must be >= 0")
    ids = [ln["id"] for ln in meta["lines"]]
    if len(set(ids)) != len(ids):
        _fail("page.lines", "line ids must be unique")
    orders = sorted(ln["reading_order"] for ln in meta["lines"])
    if orders != list(range(len(orders))):
        _fail("page.lines", "reading_order must be a permutation of 0..n-1")
    by_order = sorted(meta["lines"], key=lambda ln: ln["reading_order"])
    if "\n".join(ln["text"] for ln in by_order) != meta["ground_truth"]:
        _fail("page.ground_truth", "must equal line texts joined by newline in reading order")
    known = set(ids)
    for i, region in enumerate(meta["topology_regions"]):
        if region["line_id"] not in known:
            _fail(f"page.topology_regions[{i}].line_id", "refers to an unknown line")
    width, height = meta["size_px"]
    boxes = [(f"page.lines[{i}]", ln["bbox"]) for i, ln in enumerate(meta["lines"])]
    boxes += [(f"page.topology_regions[{i}]", r["bbox"]) for i, r in enumerate(meta["topology_regions"])]
    boxes += [(f"page.protection_regions[{i}]", r["bbox"]) for i, r in enumerate(meta["protection_regions"])]
    for where, (_x0, _y0, x1, y1) in boxes:
        if x1 > width or y1 > height:
            _fail(f"{where}.bbox", "box exceeds page size")


def validate_manifest(manifest: Any) -> None:
    """Validate a dataset manifest (docres.manifest/1)."""
    _obj(manifest, "manifest", {
        "schema": lambda v, p: v == MANIFEST_SCHEMA or _fail(p, f"must equal {MANIFEST_SCHEMA}"),
        "generator_version": _nonempty_str,
        "environment": lambda v, p: _obj(v, p, {
            "python": _nonempty_str,
            "pillow": _nonempty_str,
            "numpy": _nonempty_str,
            "freetype": _nonempty_str,
        }),
        "license": lambda v, p: _obj(v, p, {"generated_data": _nonempty_str, "generator_code": _nonempty_str}),
        "fonts": _list(lambda v, p: _obj(v, p, {
            "id": _id, "sha256": _sha256, "license": _nonempty_str, "license_file_sha256": _sha256,
        })),
        "splits": lambda v, p: _obj(v, p, {s: _split_entry for s in SPLITS}),
        "pages": _list(lambda v, p: _obj(v, p, {
            "page_id": _id, "split": _enum(SPLITS), "meta_path": _nonempty_str, "meta_sha256": _sha256,
        })),
    })
    seen: dict[str, str] = {}
    for i, page in enumerate(manifest["pages"]):
        if page["page_id"] in seen:
            _fail(f"manifest.pages[{i}].page_id", "duplicate page id")
        seen[page["page_id"]] = page["split"]
    font_ids = {f["id"] for f in manifest["fonts"]}
    if not font_ids:
        _fail("manifest.fonts", "at least one font is required")
    # Split disjointness: a degradation family or seed must not cross splits. Layout
    # templates are shared deliberately so every split covers every layout class.
    for key in ("degradation_families", "seeds"):
        owner: dict[Any, str] = {}
        for split in SPLITS:
            for item in manifest["splits"][split][key]:
                if owner.setdefault(item, split) != split:
                    _fail(f"manifest.splits.{split}.{key}", f"{item!r} also appears in split {owner[item]}")


def _split_entry(value: Any, path: str) -> None:
    _obj(value, path, {
        "count": _int,
        "templates": _list(_id),
        "degradation_families": _list(_id),
        "seeds": _list(_int),
    })
    if value["count"] < 0:
        _fail(f"{path}.count", "must be >= 0")


_PAGE_METRICS = {
    "cer": _nonneg_num,
    "wer": _nonneg_num,
    "hallucination": lambda v, p: _obj(v, p, {
        "insertions": _int, "substitutions": _int, "deletions": _int,
        "reference_chars": _int,
        "reference_lines": _int, "error_lines": _int,
    }),
    # Counts instead of rates: a page without a given region class must not report a
    # made-up rate, and aggregates recompute rates from summed counts.
    "topology": lambda v, p: _obj(v, p, {
        "regions_evaluated": _int,
        "counter_total": _int, "counter_preserved": _int,
        "diacritic_total": _int, "diacritic_preserved": _int,
        "component_count_delta_sum": _int,
    }),
    "protection": lambda v, p: _obj(v, p, {
        "regions_evaluated": _int, "luminance_delta": _nonneg_num,
        "hue_delta_deg": _nonneg_num, "saturation_delta": _nonneg_num,
    }),
}
_PAGE_AUX = {"psnr_db": _num, "ssim": _num, "cpu_ms": _nonneg_num, "peak_rss_kb": _int}


def _method_entry(value: Any, path: str) -> None:
    page_entry = lambda v, p: _obj(v, p, {"page_id": _id, "family": _id, **_PAGE_METRICS}, _PAGE_AUX)
    # An aggregate holds mean values keyed by metric name plus the page count it covers.
    aggregate = lambda v, p: _obj(v, p, {"pages": _int, "metrics": _dict})
    _obj(value, path, {
        "name": _id,
        "pages": _list(page_entry),
        "by_family": lambda v, p: _dict(v, p) or [aggregate(x, f"{p}.{k}") for k, x in v.items()],
        "macro": aggregate,
    })


def validate_eval_report(report: Any) -> None:
    """Validate an evaluation report (docres.eval-report/1)."""
    _obj(report, "report", {
        "schema": lambda v, p: v == EVAL_REPORT_SCHEMA or _fail(p, f"must equal {EVAL_REPORT_SCHEMA}"),
        "dataset_manifest_sha256": _sha256,
        "ocr": lambda v, p: _obj(v, p, {
            "engine": _nonempty_str, "model": _nonempty_str, "version": _nonempty_str,
            "params": _dict,
        }, {"model_sha256": _sha256}),
        # Pre-registered CER definition; every field is mandatory so results stay comparable.
        "cer_definition": lambda v, p: _obj(v, p, {
            "unicode_normalization": _enum(("none", "NFC", "NFKC")),
            "strip_whitespace": _bool,
            "denominator": _enum(("reference_length", "max_length")),
            "aggregation": _enum(("micro", "page_mean", "page_median")),
        }),
        "methods": _list(_method_entry),
        "failures": _list(lambda v, p: _obj(v, p, {"page_id": _id, "method": _id, "reason": _nonempty_str})),
        "environment": _dict,
    }, {"generated_at": _nonempty_str})
    names = [m["name"] for m in report["methods"]]
    if len(set(names)) != len(names):
        _fail("report.methods", "method names must be unique")


def _rel_path(value: Any, path: str) -> None:
    _nonempty_str(value, path)
    p = PurePosixPath(value)
    if p.is_absolute() or ".." in p.parts or p.as_posix() != value:
        _fail(path, "must be a normalized relative path without '..'")


def _dict_of(item: Callable[[Any, str], None]) -> Callable[[Any, str], None]:
    def check(value: Any, path: str) -> None:
        if not isinstance(value, dict):
            _fail(path, "expected object")
        for key, v in value.items():
            if not isinstance(key, str) or not key:
                _fail(path, "keys must be non-empty strings")
            item(v, f"{path}.{key}")
    return check


def _file_ref(value: Any, path: str) -> None:
    _obj(value, path, {"path": _rel_path, "sha256": _sha256})


def _unique_ids(value: Any, path: str) -> None:
    if not isinstance(value, list) or not value:
        _fail(path, "expected non-empty array")
    for i, v in enumerate(value):
        _id(v, f"{path}[{i}]")
    if len(set(value)) != len(value):
        _fail(path, "duplicate id")


def _unique_strings(value: Any, path: str) -> None:
    if not isinstance(value, list) or not value:
        _fail(path, "expected non-empty array")
    for i, v in enumerate(value):
        _nonempty_str(v, f"{path}[{i}]")
    if len(set(value)) != len(value):
        _fail(path, "duplicate value")


def _size_px(value: Any, path: str) -> None:
    if not isinstance(value, list) or len(value) != 2:
        _fail(path, "expected [width, height]")
    for i, v in enumerate(value):
        _int(v, f"{path}[{i}]")


def _cer_definition(value: Any, path: str) -> None:
    _obj(value, path, {
        "unicode_normalization": _enum(("none", "NFC", "NFKC")),
        "strip_whitespace": _bool,
        "denominator": _enum(("reference_length", "max_length")),
        "aggregation": _enum(("micro", "page_mean", "page_median")),
    })


def validate_repro_manifest(manifest: Any) -> None:
    """Validate a reproduction/artifact manifest (docres.repro-manifest/1)."""
    _obj(manifest, "manifest", {
        "schema": lambda v, p: v == REPRO_MANIFEST_SCHEMA or _fail(p, f"must equal {REPRO_MANIFEST_SCHEMA}"),
        "evaluation": lambda v, p: _obj(v, p, {
            "split": _enum(SPLITS),
            "families": _unique_ids,
            "methods": _unique_ids,
            "ocr": _unique_ids,
            "candidate": _id,
            "pbi15": _id,
            "cer_definition": _cer_definition,
        }),
        "dataset": lambda v, p: _obj(v, p, {
            "path": _rel_path,
            "manifest_sha256": _sha256,
            "generator_version": _nonempty_str,
            "seed": _int,
            "counts": lambda v, q: _obj(v, q, {s: _int for s in SPLITS}),
            "size_px": _size_px,
            "dpi": _enum(DPI_VALUES),
            "font": lambda v, q: _obj(v, q, {
                "id": _id, "sha256": _sha256, "license": _nonempty_str, "license_file_sha256": _sha256,
            }),
            "license": lambda v, q: _obj(v, q, {
                "generated_data": _nonempty_str, "generator_code": _nonempty_str,
            }),
        }),
        "models": _dict_of(lambda v, p: _obj(v, p, {
            "config": _file_ref,
            "checkpoint": _file_ref,
            "onnx": _file_ref,
            "audit": _file_ref,
            "license": _nonempty_str,
            "opset": _int,
            "operators": _unique_strings,
            "parameters": _int,
        })),
        "results": _dict_of(lambda v, p: _obj(v, p, {
            "report": _file_ref,
            "dump_dir": _rel_path,
            "ocr": lambda v, q: _obj(v, q, {
                "engine": _nonempty_str, "model": _nonempty_str, "version": _nonempty_str,
            }),
        })),
        "glyph_fidelity": lambda v, p: _obj(v, p, {
            "path": _rel_path, "sha256": _sha256, "methods": _unique_ids,
        }),
        "environment": _dict_of(_nonempty_str),
        "dependencies": lambda v, p: _obj(v, p, {
            "requirements": _file_ref,
            "requirements_train": _file_ref,
            "tract_harness_cargo_lock": _file_ref,
            "licenses": _list(lambda v, q: _obj(v, q, {
                "name": _nonempty_str, "version": _nonempty_str, "license": _nonempty_str,
            })),
        }),
        "licenses": lambda v, p: _obj(v, p, {
            "repository_code": _nonempty_str,
            "generated_data": _nonempty_str,
            "model": _nonempty_str,
            "font": lambda v, q: _obj(v, q, {"id": _id, "license": _nonempty_str}),
        }),
        "commands": _dict_of(_nonempty_str),
    })
    evaluation = manifest["evaluation"]
    if evaluation["candidate"] not in evaluation["methods"] or evaluation["pbi15"] not in evaluation["methods"]:
        _fail("manifest.evaluation", "candidate and pbi15 must be listed in methods")
    if set(manifest["results"]) != set(evaluation["ocr"]):
        _fail("manifest.results", "OCR keys must match evaluation.ocr")
    if evaluation["candidate"] not in manifest["models"]:
        _fail("manifest.models", "candidate model must be present")
    if not set(manifest["glyph_fidelity"]["methods"]) <= set(evaluation["methods"]):
        _fail("manifest.glyph_fidelity.methods", "methods must be listed in evaluation.methods")
    dataset = manifest["dataset"]
    if not 0 <= dataset["seed"] <= 99999:
        _fail("manifest.dataset.seed", "must be within [0, 99999]")
    if any(v < 0 for v in dataset["counts"].values()):
        _fail("manifest.dataset.counts", "counts must be >= 0")
    if any(v < PAGE_SIZE_RANGE_PX[0] or v > PAGE_SIZE_RANGE_PX[1] for v in dataset["size_px"]):
        _fail("manifest.dataset.size_px", "size out of range")
    for name, model in manifest["models"].items():
        if model["opset"] <= 0 or model["parameters"] <= 0:
            _fail(f"manifest.models.{name}", "opset and parameters must be positive")
    if not manifest["dependencies"]["licenses"]:
        _fail("manifest.dependencies.licenses", "at least one dependency must be listed")
    for key in ("generate", "export_restore", "enhance", "evaluate", "aggregate"):
        if key not in manifest["commands"]:
            _fail(f"manifest.commands.{key}", "missing required command")
