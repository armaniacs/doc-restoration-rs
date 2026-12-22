"""Artifact audit for a reproduction manifest and its result files."""

from __future__ import annotations

import json
from pathlib import Path

from . import audit, schema
from .fonts import sha256_file


def _load_json(path: Path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise ValueError(f"cannot read {path}: {exc}") from exc


def _check_file(root: Path, ref: dict, label: str, problems: list[str]) -> Path | None:
    path = root / ref["path"]
    if not path.is_file():
        problems.append(f"{label}: missing file {ref['path']}")
        return None
    actual = sha256_file(path)
    if actual != ref["sha256"]:
        problems.append(
            f"{label}: SHA-256 mismatch for {ref['path']} (expected {ref['sha256']}, got {actual})")
    return path


def _audit_dataset(root: Path, manifest: dict, problems: list[str]) -> dict[str, str]:
    """Audit the dataset bundle and return {page_id: family} for the evaluated split."""
    spec = manifest["dataset"]
    dataset_dir = root / spec["path"]
    manifest_path = dataset_dir / "manifest.json"
    expected_pages: dict[str, str] = {}
    if not manifest_path.is_file():
        problems.append(f"dataset: missing {spec['path']}/manifest.json")
        return expected_pages
    actual_sha = sha256_file(manifest_path)
    if actual_sha != spec["manifest_sha256"]:
        problems.append(
            f"dataset: manifest SHA-256 mismatch (expected {spec['manifest_sha256']}, got {actual_sha})")
    try:
        dataset_manifest = _load_json(manifest_path)
        schema.validate_manifest(dataset_manifest)
    except (ValueError, schema.SchemaError) as exc:
        problems.append(f"dataset: manifest invalid: {exc}")
        return expected_pages

    if dataset_manifest["generator_version"] != spec["generator_version"]:
        problems.append("dataset: generator version differs from manifest")
    if dataset_manifest["license"] != spec["license"]:
        problems.append("dataset: license differs from manifest")
    fonts = {f["id"]: f for f in dataset_manifest["fonts"]}
    font = fonts.get(spec["font"]["id"])
    if font is None:
        problems.append(f"dataset: font {spec['font']['id']!r} is missing")
    else:
        for key in ("sha256", "license", "license_file_sha256"):
            if font[key] != spec["font"][key]:
                problems.append(f"dataset: font {key} differs from manifest")

    base_seed = spec["seed"]
    for split in schema.SPLITS:
        entry = dataset_manifest["splits"][split]
        count = spec["counts"][split]
        if entry["count"] != count:
            problems.append(f"dataset: {split} count differs from manifest")
        expected_seeds = [schema.SPLITS.index(split) * 10**9 + base_seed * 10**4 + i
                          for i in range(count)]
        if entry["seeds"] != expected_seeds:
            problems.append(f"dataset: {split} seeds do not match the recorded seed")
        page_entries = [p for p in dataset_manifest["pages"] if p["split"] == split]
        if len(page_entries) != count:
            problems.append(f"dataset: {split} page entries differ from the recorded count")

    test_split = manifest["evaluation"]["split"]
    families = set(dataset_manifest["splits"][test_split]["degradation_families"])
    if families != set(manifest["evaluation"]["families"]):
        unknown = sorted(families - set(manifest["evaluation"]["families"]))
        if unknown:
            problems.append(f"dataset: unknown degradation family in {test_split} split: {unknown}")
        else:
            problems.append(f"dataset: {test_split} families differ from manifest")

    for entry in dataset_manifest["pages"]:
        meta_path = dataset_dir / entry["meta_path"]
        if not meta_path.is_file():
            continue
        try:
            meta = _load_json(meta_path)
        except ValueError as exc:
            problems.append(f"dataset: {exc}")
            continue
        if meta.get("dpi") != spec["dpi"] or meta.get("size_px") != spec["size_px"]:
            problems.append(f"dataset: {entry['page_id']} dpi or size differs from manifest")
        family = meta.get("degradation", {}).get("family")
        if entry["split"] == test_split:
            if family not in set(manifest["evaluation"]["families"]):
                problems.append(
                    f"dataset: unknown degradation family {family!r} in {entry['page_id']}")
            else:
                expected_pages[entry["page_id"]] = family

    for problem in audit.audit_dataset(dataset_dir):
        problems.append(f"dataset: {problem}")
    return expected_pages


def audit_artifacts(root: Path, manifest: dict) -> list[str]:
    """Return problems found in the manifest and the artifacts under root."""
    problems: list[str] = []
    try:
        schema.validate_repro_manifest(manifest)
    except schema.SchemaError as exc:
        return [f"manifest invalid: {exc}"]
    root = Path(root)
    evaluation = manifest["evaluation"]

    expected_pages = _audit_dataset(root, manifest, problems)

    for name, model in sorted(manifest["models"].items()):
        for role in ("config", "checkpoint", "onnx", "audit"):
            _check_file(root, model[role], f"model {name} {role}", problems)
        config_path = root / model["config"]["path"]
        if config_path.is_file():
            try:
                _load_json(config_path)
            except ValueError as exc:
                problems.append(f"model {name}: config invalid: {exc}")
        audit_path = root / model["audit"]["path"]
        if audit_path.is_file():
            try:
                info = _load_json(audit_path)
            except ValueError as exc:
                problems.append(f"model {name}: audit metadata invalid: {exc}")
            else:
                checks = (
                    ("sha256", model["onnx"]["sha256"]),
                    ("license", model["license"]),
                    ("opset", model["opset"]),
                    ("parameters", model["parameters"]),
                )
                for key, expected in checks:
                    if info.get(key) != expected:
                        problems.append(f"model {name}: audit {key} differs from manifest")
                if sorted(info.get("operators", [])) != sorted(model["operators"]):
                    problems.append(f"model {name}: audit operators differ from manifest")

    for ocr_name, result in sorted(manifest["results"].items()):
        report_path = _check_file(root, result["report"], f"results {ocr_name} report", problems)
        dump_dir = root / result["dump_dir"]
        if not dump_dir.is_dir():
            problems.append(f"results {ocr_name}: missing dump directory {result['dump_dir']}")
        else:
            for method in evaluation["methods"]:
                if not (dump_dir / method).is_dir():
                    problems.append(f"results {ocr_name}: missing dump directory for {method}")
        if report_path is None:
            continue
        try:
            report = _load_json(report_path)
            schema.validate_eval_report(report)
        except (ValueError, schema.SchemaError) as exc:
            problems.append(f"results {ocr_name}: report invalid: {exc}")
            continue
        if report["dataset_manifest_sha256"] != manifest["dataset"]["manifest_sha256"]:
            problems.append(f"results {ocr_name}: report dataset manifest SHA-256 differs from manifest")
        if report["cer_definition"] != evaluation["cer_definition"]:
            problems.append(f"results {ocr_name}: CER definition differs from manifest")
        for key in ("engine", "model", "version"):
            if report["ocr"].get(key) != result["ocr"][key]:
                problems.append(f"results {ocr_name}: OCR {key} differs from manifest")
        methods = {m["name"]: m for m in report["methods"]}
        if set(methods) != set(evaluation["methods"]):
            problems.append(f"results {ocr_name}: method set differs from manifest")
        for method_name, method in sorted(methods.items()):
            page_ids = [p["page_id"] for p in method["pages"]]
            if len(set(page_ids)) != len(page_ids):
                problems.append(f"results {ocr_name}.{method_name}: duplicate page ids")
            if expected_pages:
                if set(page_ids) != set(expected_pages):
                    problems.append(f"results {ocr_name}.{method_name}: page ids differ from dataset")
            families = set()
            for page in method["pages"]:
                family = page["family"]
                families.add(family)
                if family not in set(evaluation["families"]):
                    problems.append(
                        f"results {ocr_name}.{method_name}: unknown degradation family {family!r}")
                elif expected_pages and expected_pages.get(page["page_id"]) != family:
                    problems.append(
                        f"results {ocr_name}.{method_name}: {page['page_id']} family differs from dataset")
            if families != set(evaluation["families"]):
                problems.append(f"results {ocr_name}.{method_name}: families differ from manifest")

    glyph = manifest["glyph_fidelity"]
    glyph_path = _check_file(
        root, {"path": glyph["path"], "sha256": glyph["sha256"]}, "glyph_fidelity", problems)
    if glyph_path is not None:
        try:
            glyph_data = _load_json(glyph_path)
        except ValueError as exc:
            problems.append(f"glyph_fidelity: {exc}")
        else:
            for method in glyph["methods"]:
                entry = glyph_data.get(method)
                if not isinstance(entry, dict):
                    problems.append(f"glyph_fidelity: method {method!r} is missing")
                    continue
                families = set(entry.get("by_family_vs_degraded", {}))
                if families != set(evaluation["families"]):
                    problems.append(f"glyph_fidelity: method {method!r} families differ from manifest")

    deps = manifest["dependencies"]
    for key in ("requirements", "requirements_train", "tract_harness_cargo_lock"):
        _check_file(root, deps[key], f"dependencies {key}", problems)

    licenses = manifest["licenses"]
    if licenses["font"]["id"] != manifest["dataset"]["font"]["id"] or \
            licenses["font"]["license"] != manifest["dataset"]["font"]["license"]:
        problems.append("licenses: font differs from dataset font")
    if licenses["generated_data"] != manifest["dataset"]["license"]["generated_data"]:
        problems.append("licenses: generated data license differs from dataset")
    for name, model in manifest["models"].items():
        if model["license"] != licenses["model"]:
            problems.append(f"licenses: model {name} license differs from manifest")
    return problems
