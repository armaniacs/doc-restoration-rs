"""Dataset audit: every file must be registered, hashed and traceable to a license."""

from __future__ import annotations

import json
from pathlib import Path

from . import schema
from .fonts import FONT_MANIFEST, sha256_file

_EXPECTED_DATA_LICENSE = "Apache-2.0"


def _load(path: Path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise ValueError(f"cannot read {path}: {exc}") from exc


def audit_dataset(root: Path) -> list[str]:
    """Return a list of problems; an empty list means the dataset is clean."""
    problems: list[str] = []
    manifest_path = root / "manifest.json"
    if not manifest_path.is_file():
        return [f"manifest.json not found in {root}"]
    try:
        manifest = _load(manifest_path)
        schema.validate_manifest(manifest)
    except (ValueError, schema.SchemaError) as exc:
        return [f"manifest invalid: {exc}"]

    registered: set[str] = {"manifest.json", "LICENSE-DATA.txt"}
    if manifest["license"]["generated_data"] != _EXPECTED_DATA_LICENSE:
        problems.append(f"generated data license must be {_EXPECTED_DATA_LICENSE}")
    if not (root / "LICENSE-DATA.txt").is_file():
        problems.append("LICENSE-DATA.txt missing")

    for font in manifest["fonts"]:
        known = FONT_MANIFEST.get(font["id"])
        if known is None:
            problems.append(f"font {font['id']!r} is not in the pinned font manifest")
            continue
        if font["sha256"] != known.font_sha256 or font["license_file_sha256"] != known.license_sha256:
            problems.append(f"font {font['id']!r} hashes differ from the pinned manifest")
        license_rel = f"licenses/{font['id']}-OFL.txt"
        registered.add(license_rel)
        license_file = root / license_rel
        if not license_file.is_file():
            problems.append(f"license file missing: {license_rel}")
        elif sha256_file(license_file) != font["license_file_sha256"]:
            problems.append(f"license file hash mismatch: {license_rel}")
    font_hashes = {f["id"]: f["sha256"] for f in manifest["fonts"]}

    for entry in manifest["pages"]:
        meta_rel = entry["meta_path"]
        registered.add(meta_rel)
        meta_file = root / meta_rel
        if not meta_file.is_file():
            problems.append(f"page metadata missing: {meta_rel}")
            continue
        if sha256_file(meta_file) != entry["meta_sha256"]:
            problems.append(f"page metadata hash mismatch: {meta_rel}")
        try:
            meta = _load(meta_file)
            schema.validate_page(meta)
        except (ValueError, schema.SchemaError) as exc:
            problems.append(f"page metadata invalid ({meta_rel}): {exc}")
            continue
        if meta["page_id"] != entry["page_id"] or meta["split"] != entry["split"]:
            problems.append(f"manifest entry disagrees with {meta_rel}")
        if font_hashes.get(meta["font"]["id"]) != meta["font"]["sha256"]:
            problems.append(f"{meta_rel}: font is not a registered manifest font")
        for key, file_entry in meta["files"].items():
            registered.add(file_entry["path"])
            target = root / file_entry["path"]
            if not target.is_file():
                problems.append(f"{meta_rel}: {key} missing ({file_entry['path']})")
            elif sha256_file(target) != file_entry["sha256"]:
                problems.append(f"{meta_rel}: {key} hash mismatch ({file_entry['path']})")

    for path in sorted(p for p in root.rglob("*") if p.is_file()):
        rel = path.relative_to(root).as_posix()
        if rel not in registered:
            problems.append(f"unregistered file (possible external data): {rel}")
    return problems
