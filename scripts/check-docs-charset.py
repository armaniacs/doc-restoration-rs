#!/usr/bin/env python3
"""Fail when a tracked Markdown file contains characters outside CP932 (Shift-JIS)."""

import subprocess
import sys
from pathlib import Path


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    listed = subprocess.run(
        ["git", "-C", str(root), "ls-files", "-co", "--exclude-standard", "*.md"],
        check=True, capture_output=True, text=True).stdout.split("\n")
    failed = False
    # docs/research/ holds external survey output kept verbatim with its citations.
    for rel in sorted(p for p in listed if p and not p.startswith("docs/research/")):
        path = root / rel
        if not path.is_file():
            continue
        for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            for ch in line:
                try:
                    ch.encode("cp932")
                except UnicodeEncodeError:
                    print(f"{rel}:{lineno}: U+{ord(ch):04X} {ch!r} is not representable in CP932")
                    failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
