from __future__ import annotations

import argparse
import json
import shlex
import sys
from pathlib import Path

from . import audit, evaluate, fonts, generate, infer, tiling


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
    g.add_argument("--fonts", help="comma-separated font ids to alternate across pages (overrides --font)")
    g.add_argument("--scale", type=int, choices=(1, 2), default=1,
                   help="2 also saves exact 2x2 area-averaged degraded_lr_png for 2x SR training")
    g.add_argument("--seed", type=int, default=0)
    for split, n in generate.DEFAULT_COUNTS.items():
        g.add_argument(f"--{split}", type=int, default=n, help=f"pages in the {split} split")
    g.add_argument("--size", type=int, nargs=2, metavar=("W", "H"), default=[1240, 1754])
    g.add_argument("--dpi", type=int, default=150)
    g.add_argument("--no-sinc", action="store_true", help="disable sinc stages in the second-order profiles")

    a = sub.add_parser("audit", help="audit a generated dataset; exits non-zero on any problem")
    a.add_argument("dataset", type=Path)

    r = sub.add_parser("restore", help="restore degraded pages of a split with an ONNX model through tract")
    r.add_argument("dataset", type=Path)
    r.add_argument("--onnx", type=Path, required=True)
    r.add_argument("--harness", type=Path, required=True, help="binary built from tract-harness/")
    r.add_argument("--out", type=Path, required=True)
    r.add_argument("--split", choices=("train", "val", "test"), default="val")
    r.add_argument("--tile", type=int, default=256)
    r.add_argument("--overlap", type=int, default=16)
    r.add_argument("--scale", type=int, choices=(1, 2), default=1)
    r.add_argument("--input-key", choices=("degraded_png", "degraded_lr_png"), default=None)
    r.add_argument("--unseal-test", action="store_true")

    e = sub.add_parser("evaluate", help="score restoration methods on a dataset split")
    e.add_argument("dataset", type=Path)
    e.add_argument("--out", type=Path, required=True)
    e.add_argument("--split", choices=("train", "val", "test"), default="val")
    e.add_argument("--unseal-test", action="store_true",
                   help="required to evaluate the sealed test split")
    e.add_argument("--method", action="append", dest="methods", default=None,
                   help=f"built-in method ({', '.join(evaluate.BUILTIN_METHODS)}); default: identity")
    e.add_argument("--method-dir", action="append", default=[], metavar="NAME=DIR",
                   help="externally produced outputs named <page_id>.png")
    e.add_argument("--ocr", choices=("stub-reference",), help="test-only stub OCR")
    e.add_argument("--ocr-command", help="command run as `<command> <image>` printing {\"lines\":[{\"text\":...}]}")
    e.add_argument("--ocr-engine")
    e.add_argument("--ocr-model")
    e.add_argument("--ocr-version")
    e.add_argument("--ocr-params-json", default="{}")
    e.add_argument("--dump-ocr", type=Path, help="also write raw OCR text to <dir>/<method>/<page_id>.txt "
                   "(a debugging side output, written as pages are scored)")
    e.add_argument("--cer-aggregation", choices=("micro", "page_mean", "page_median"), default="micro")
    return p


def _run_evaluate(args) -> int:
    if args.split == "test" and not args.unseal_test:
        raise evaluate.EvaluationError("the test split is sealed; pass --unseal-test to evaluate it")
    if bool(args.ocr) == bool(args.ocr_command):
        raise evaluate.EvaluationError("give exactly one of --ocr stub-reference or --ocr-command")
    if args.ocr:
        ocr = evaluate.stub_reference_ocr()
    else:
        if not (args.ocr_engine and args.ocr_model and args.ocr_version):
            raise evaluate.EvaluationError("--ocr-command requires --ocr-engine, --ocr-model and --ocr-version")
        ocr = evaluate.command_ocr(shlex.split(args.ocr_command), args.ocr_engine, args.ocr_model,
                                   args.ocr_version, json.loads(args.ocr_params_json))
    external = {}
    for item in args.method_dir:
        name, sep, directory = item.partition("=")
        if not sep or not name or not directory:
            raise evaluate.EvaluationError(f"--method-dir expects NAME=DIR, got {item!r}")
        external[name] = Path(directory)
    cer_def = dict(evaluate.DEFAULT_CER_DEFINITION, aggregation=args.cer_aggregation)
    builtin = args.methods if args.methods is not None else ([] if external else ["identity"])
    report = evaluate.evaluate(args.dataset, args.split, ocr, builtin, external, cer_def, args.dump_ocr)
    for path in evaluate.write_report(report, args.out):
        print(path)
    return 0


def main(argv: list[str] | None = None) -> int:
    args = _parser().parse_args(argv)
    try:
        if args.command == "evaluate":
            return _run_evaluate(args)
        if args.command == "restore":
            summary = infer.restore_dataset(args.dataset, args.split, args.onnx, args.harness, args.out,
                                            args.tile, args.overlap, args.unseal_test,
                                            scale=args.scale, input_key=args.input_key)
            print(f"restored {len(summary['pages'])} pages to {args.out}")
            return 0
        if args.command == "fetch-fonts":
            for path in fonts.fetch_fonts(args.fonts_dir, args.fonts):
                print(f"fetched {path}")
            return 0
        if args.command == "generate":
            font_ids = tuple(x.strip() for x in args.fonts.split(",") if x.strip()) if args.fonts else None
            spec = generate.GenerationSpec(
                out_dir=args.out, fonts_dir=args.fonts_dir, font_id=args.font, font_ids=font_ids,
                scale=args.scale, base_seed=args.seed,
                counts=((("train", args.train)), ("val", args.val), ("test", args.test)),
                size_px=tuple(args.size), dpi=args.dpi, sinc=not args.no_sinc)
            print(generate.generate(spec))
            return 0
        problems = audit.audit_dataset(args.dataset)
        for problem in problems:
            print(f"audit: {problem}", file=sys.stderr)
        return 1 if problems else 0
    except (generate.GenerationError, evaluate.EvaluationError, infer.InferenceError, fonts.FontError,
            tiling.TilingError, OSError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
