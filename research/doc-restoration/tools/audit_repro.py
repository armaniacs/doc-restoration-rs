#!/usr/bin/env python3
"""Audit a reproduction manifest and the artifact tree referenced by it.

Usage: audit_repro.py <manifest.json> --root DIR
Exits 0 when the manifest is valid and every referenced artifact matches its SHA-256,
schema, dataset metadata and report contents. Exits 1 on audit problems, 2 on input errors.
"""

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from docres import repro  # noqa: E402


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("--root", type=Path, required=True, help="artifact root directory")
    args = parser.parse_args(argv)
    try:
        manifest = json.loads(args.manifest.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        print(f"audit_repro: cannot read manifest: {exc}", file=sys.stderr)
        return 2
    problems = repro.audit_artifacts(args.root, manifest)
    for problem in problems:
        print(f"audit_repro: {problem}", file=sys.stderr)
    if problems:
        return 1
    print(f"audit_repro: OK ({args.manifest})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
