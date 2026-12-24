#!/usr/bin/env python3
"""Validate GitHub Pages static site integrity, links, asset manifest, and size budget."""

from __future__ import annotations

import json
import re
import sys
from html.parser import HTMLParser
from pathlib import Path

MAX_ASSETS_BYTES = 4 * 1024 * 1024
LOCAL_HOME_RE = re.compile("(/" + "Users/|/" + "home/[A-Za-z0-9._-]+/)")


class LinkExtractor(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.refs: list[tuple[str, str]] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        for key, val in attrs:
            if not val:
                continue
            if (tag in ("a", "link") and key == "href") or (tag in ("img", "script") and key == "src"):
                self.refs.append((tag, val))


def is_external_or_anchor(ref: str) -> bool:
    return ref.startswith(("http://", "https://", "#", "mailto:", "data:"))


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    site = root / "site"
    if not site.is_dir():
        print("error: site/ directory missing", file=sys.stderr)
        return 1

    errors: list[str] = []
    html_files = sorted(site.glob("*.html"))
    if not html_files:
        errors.append("no HTML files found in site/")

    for html_path in html_files:
        text = html_path.read_text(encoding="utf-8")
        if LOCAL_HOME_RE.search(text):
            errors.append(f"{html_path.relative_to(root)}: contains local home path")
        parser = LinkExtractor()
        parser.feed(text)
        for tag, ref in parser.refs:
            if is_external_or_anchor(ref):
                continue
            clean = ref.split("#", 1)[0].split("?", 1)[0]
            if not clean:
                continue
            target = (html_path.parent / clean).resolve()
            try:
                target.relative_to(site.resolve())
            except ValueError:
                errors.append(f"{html_path.relative_to(root)}: ref escapes site/: {ref}")
                continue
            if not target.exists():
                errors.append(f"{html_path.relative_to(root)}: missing local {tag} target: {ref}")

    scenes_path = site / "assets" / "demo" / "scenes.json"
    if not scenes_path.is_file():
        errors.append("missing site/assets/demo/scenes.json")
    else:
        data = json.loads(scenes_path.read_text(encoding="utf-8"))
        variant_ids = {v["id"] for v in data.get("variants", [])}
        scenes = data.get("scenes", [])
        if len(scenes) < 1:
            errors.append("scenes.json contains no scenes")
        for scene in scenes:
            sid = scene.get("id", "<unknown>")
            files = scene.get("files", {})
            if set(files.keys()) != variant_ids:
                errors.append(f"scene {sid}: files keys do not match variants list")
            for vid, rel in files.items():
                fpath = scenes_path.parent / rel
                if not fpath.is_file():
                    errors.append(f"scene {sid} ({vid}): missing asset {fpath.relative_to(root)}")

    assets_dir = site / "assets"
    total_bytes = sum(p.stat().st_size for p in assets_dir.rglob("*") if p.is_file()) if assets_dir.is_dir() else 0
    if total_bytes > MAX_ASSETS_BYTES:
        errors.append(f"site/assets size {total_bytes} B exceeds budget {MAX_ASSETS_BYTES} B")

    for js_path in sorted(site.glob("*.js")):
        if LOCAL_HOME_RE.search(js_path.read_text(encoding="utf-8")):
            errors.append(f"{js_path.relative_to(root)}: contains local home path")

    if errors:
        for err in errors:
            print(f"error: {err}", file=sys.stderr)
        return 1

    print(f"check-site: OK ({len(html_files)} HTML pages, {total_bytes / 1024:.1f} KiB assets)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
