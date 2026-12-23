"""Pinned OFL font manifest and explicit font acquisition.

Nothing here runs implicitly: generation only calls load_font(), which fails when the
font is absent or its SHA-256 differs. Network access happens only in fetch_fonts(),
which the user invokes through the `fetch-fonts` command.
"""

from __future__ import annotations

import hashlib
import os
import tempfile
import urllib.request
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class FontSpec:
    id: str
    font_url: str
    font_sha256: str
    license_name: str
    license_url: str
    license_sha256: str
    font_filename: str = "font.ttf"
    license_filename: str = "OFL.txt"


# URLs point at a fixed google/fonts commit so the bytes cannot drift under the hash.
_GOOGLE_FONTS_COMMIT = "6ce172f74aa355ea43eb964fa4a91570a4d3064d"
_BASE_GOTHIC = f"https://raw.githubusercontent.com/google/fonts/{_GOOGLE_FONTS_COMMIT}/ofl/bizudpgothic"
_BASE_MINCHO = f"https://raw.githubusercontent.com/google/fonts/{_GOOGLE_FONTS_COMMIT}/ofl/bizudpmincho"

FONT_MANIFEST: dict[str, FontSpec] = {
    "biz-udpgothic-regular": FontSpec(
        id="biz-udpgothic-regular",
        font_url=f"{_BASE_GOTHIC}/BIZUDPGothic-Regular.ttf",
        font_sha256="258d7156c165f2ff774b6efee637c22c3b950de0d8a10e501137061bc8085d01",
        license_name="OFL-1.1",
        license_url=f"{_BASE_GOTHIC}/OFL.txt",
        license_sha256="e753d7155d53c747d037a445e584c8ecfca6dd79846db610417e282a736b28bc",
    ),
    "biz-udpmincho-regular": FontSpec(
        id="biz-udpmincho-regular",
        font_url=f"{_BASE_MINCHO}/BIZUDPMincho-Regular.ttf",
        font_sha256="dbcea04578ac1e9d3484525e870ce491bd04361768f4d2ba4b827d96e20f891d",
        license_name="OFL-1.1",
        license_url=f"{_BASE_MINCHO}/OFL.txt",
        license_sha256="ef0ed524b3bd012f37015e986809eed6f67905456ebfc1ebd7fcc2765282ee01",
    ),
}


class FontError(RuntimeError):
    pass


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def font_paths(fonts_dir: Path, spec: FontSpec) -> tuple[Path, Path]:
    base = fonts_dir / spec.id
    return base / spec.font_filename, base / spec.license_filename


def load_font(fonts_dir: Path, font_id: str) -> tuple[Path, FontSpec]:
    """Return the verified font path. Never touches the network."""
    spec = FONT_MANIFEST.get(font_id)
    if spec is None:
        raise FontError(f"unknown font id {font_id!r}; known: {sorted(FONT_MANIFEST)}")
    font_path, license_path = font_paths(fonts_dir, spec)
    for path, expected, label in ((font_path, spec.font_sha256, "font"),
                                  (license_path, spec.license_sha256, "license")):
        if not path.is_file():
            raise FontError(f"{label} file missing: {path} (run `fetch-fonts` explicitly)")
        actual = sha256_file(path)
        if actual != expected:
            raise FontError(f"{label} SHA-256 mismatch for {path}: expected {expected}, got {actual}")
    return font_path, spec


def _download(url: str, expected_sha256: str, dest: Path) -> None:
    if not url.startswith("https://"):
        raise FontError(f"refusing non-HTTPS url: {url}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(dir=dest.parent, prefix=".part-")
    tmp = Path(tmp_name)
    try:
        with os.fdopen(fd, "wb") as out, urllib.request.urlopen(url, timeout=60) as resp:
            digest = hashlib.sha256()
            for chunk in iter(lambda: resp.read(1 << 20), b""):
                digest.update(chunk)
                out.write(chunk)
        if digest.hexdigest() != expected_sha256:
            raise FontError(f"SHA-256 mismatch for {url}: expected {expected_sha256}, got {digest.hexdigest()}")
        tmp.replace(dest)
    finally:
        tmp.unlink(missing_ok=True)


def fetch_fonts(fonts_dir: Path, font_ids: list[str] | None = None) -> list[Path]:
    """Download pinned fonts and licenses; a hash mismatch leaves no file behind."""
    ids = font_ids or sorted(FONT_MANIFEST)
    fetched = []
    for font_id in ids:
        spec = FONT_MANIFEST.get(font_id)
        if spec is None:
            raise FontError(f"unknown font id {font_id!r}; known: {sorted(FONT_MANIFEST)}")
        font_path, license_path = font_paths(fonts_dir, spec)
        _download(spec.license_url, spec.license_sha256, license_path)
        _download(spec.font_url, spec.font_sha256, font_path)
        fetched.append(font_path)
    return fetched
