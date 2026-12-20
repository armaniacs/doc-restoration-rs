from __future__ import annotations

import argparse
import sys
from pathlib import Path

from . import audit, fonts, generate


def _parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(prog="docres")
    sub = p.add_subparsers(dest="command", required=True)

    f = sub.add_parser("fetch-fonts", help="download pinned OFL fonts (the only command that uses the network)")
    f.add_argument("--fonts-dir", type=Path, required=True)
    f.add_argument("--font", action="append", dest="fonts", help="font id; default: all pinned fonts")

    g = sub.add_parser("generate", help="generate a deterministic synthetic dataset")
    g.add_argument("--out", type=Path, required=True)
    g.add_argument("--fonts-dir", type=Path, required=True)
    g.add_argument("--font", default="biz-udpgothic-regular")
    g.add_argument("--seed", type=int, default=0)
    for split, n in generate.DEFAULT_COUNTS.items():
        g.add_argument(f"--{split}", type=int, default=n, help=f"pages in the {split} split")
    g.add_argument("--size", type=int, nargs=2, metavar=("W", "H"), default=[1240, 1754])
    g.add_argument("--dpi", type=int, default=150)

    a = sub.add_parser("audit", help="audit a generated dataset; exits non-zero on any problem")
    a.add_argument("dataset", type=Path)
    return p


def main(argv: list[str] | None = None) -> int:
    args = _parser().parse_args(argv)
    try:
        if args.command == "fetch-fonts":
            for path in fonts.fetch_fonts(args.fonts_dir, args.fonts):
                print(f"fetched {path}")
            return 0
        if args.command == "generate":
            spec = generate.GenerationSpec(
                out_dir=args.out, fonts_dir=args.fonts_dir, font_id=args.font, base_seed=args.seed,
                counts=((("train", args.train)), ("val", args.val), ("test", args.test)),
                size_px=tuple(args.size), dpi=args.dpi)
            print(generate.generate(spec))
            return 0
        problems = audit.audit_dataset(args.dataset)
        for problem in problems:
            print(f"audit: {problem}", file=sys.stderr)
        return 1 if problems else 0
    except (generate.GenerationError, fonts.FontError, OSError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
