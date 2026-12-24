from __future__ import annotations

import argparse
import json
import shlex
import sys
from pathlib import Path

from . import audit, evaluate, external_bench, fonts, generate, infer, real_capture, region_paths, tiling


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

    xb = sub.add_parser("external-bench", help="fetch and evaluate zero-shot external benchmarks outside the repo")
    xb_sub = xb.add_subparsers(dest="external_command", required=True)

    xf = xb_sub.add_parser("fetch-publaynet", help="fetch a strided PubLayNet validation subset outside the repo")
    xf.add_argument("--out", type=Path, required=True)
    xf.add_argument("--count", type=int, default=20)
    xf.add_argument("--offset", type=int, default=0)
    xf.add_argument("--stride", type=int, default=5)

    xp = xb_sub.add_parser("eval-publaynet", help="evaluate frozen v0.1.0 models on local PubLayNet subset")
    xp.add_argument("--data-dir", type=Path, required=True)
    xp.add_argument("--out", type=Path, required=True)
    xp.add_argument("--cli", type=Path, required=True)
    xp.add_argument("--models-dir", type=Path, required=True)
    xp.add_argument("--methods", default=",".join(external_bench.ALL_METHODS))
    xp.add_argument("--limit", type=int, default=20)
    xp.add_argument("--seed", type=int, default=20261224)

    xm = xb_sub.add_parser("eval-manga109s", help="evaluate frozen v0.1.0 models on local Manga109-s")
    xm.add_argument("--data-dir", type=Path, required=True)
    xm.add_argument("--out", type=Path, required=True)
    xm.add_argument("--cli", type=Path, required=True)
    xm.add_argument("--models-dir", type=Path, required=True)
    xm.add_argument("--ack-manga109s-license", action="store_true")
    xm.add_argument("--methods", default=",".join(external_bench.ALL_METHODS))
    xm.add_argument("--limit", type=int, default=20)
    xm.add_argument("--max-pages-per-volume", type=int, default=2)
    xm.add_argument("--seed", type=int, default=20261224)

    rb = sub.add_parser("region-bench", help="compare full_page, region_limited, and vertical_rotated paths (PBI-31)")
    rb.add_argument("--dataset", type=Path, required=True)
    rb.add_argument("--split", choices=("train", "val"), default="val")
    rb.add_argument("--cli", type=Path, required=True)
    rb.add_argument("--models-dir", type=Path, required=True)
    rb.add_argument("--out", type=Path, required=True)
    rb.add_argument("--method", default="onnx-1x-aux-fp")
    rb.add_argument("--limit", type=int, default=20)

    rc = sub.add_parser("real-capture", help="audit or evaluate rights-clean real-capture evaluation sets (PBI-32)")
    rc_sub = rc.add_subparsers(dest="real_capture_command", required=True)
    rca = rc_sub.add_parser("audit", help="audit real-capture ledger schema, path, and SHA-256")
    rca.add_argument("--data-dir", type=Path, required=True)
    rce = rc_sub.add_parser("eval", help="evaluate real-capture set separately from synthetic test")
    rce.add_argument("--data-dir", type=Path, required=True)
    rce.add_argument("--out", type=Path, required=True)
    rce.add_argument("--cli", type=Path, required=True)
    rce.add_argument("--models-dir", type=Path, required=True)
    rce.add_argument("--methods", default=",".join(external_bench.ALL_METHODS))
    rce.add_argument("--max-shift", type=int, default=8)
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
        if args.command == "region-bench":
            report = region_paths.evaluate_three_paths(
                args.dataset,
                args.split,
                args.cli,
                args.models_dir,
                args.out,
                method_id=args.method,
                limit=args.limit,
            )
            print(f"evaluated {report['pages']} pages across 3 paths -> {args.out}")
            return 0
        if args.command == "real-capture":
            if args.real_capture_command == "audit":
                audited = real_capture.audit_real_capture_ledger(args.data_dir)
                print(f"real-capture audit OK ({audited['count']} entries)")
                return 0
            methods = [m.strip() for m in args.methods.split(",") if m.strip()]
            restorer = external_bench.cli_restorer(args.cli, args.models_dir)
            report = real_capture.evaluate_real_capture_set(
                args.data_dir, methods, restorer, args.out, max_shift=args.max_shift
            )
            print(f"evaluated {report['count']} real captures -> {args.out}")
            return 0
        if args.command == "external-bench":
            if args.external_command == "fetch-publaynet":
                manifest = external_bench.fetch_publaynet_validation(
                    args.out, count=args.count, offset=args.offset, stride=args.stride
                )
                print(manifest)
                return 0
            methods = [m.strip() for m in args.methods.split(",") if m.strip()]
            restorer = external_bench.cli_restorer(args.cli, args.models_dir)
            if args.external_command == "eval-publaynet":
                samples = external_bench.load_publaynet_samples(args.data_dir, limit=args.limit)
                report = external_bench.evaluate_external_benchmark(
                    samples, methods, restorer, args.out, dataset_name="PubLayNet", seed=args.seed
                )
                print(f"evaluated {report['pages']} PubLayNet pages -> {args.out}")
                return 0
            samples = external_bench.load_manga109s_samples(
                args.data_dir,
                ack_license=args.ack_manga109s_license,
                max_pages_per_volume=args.max_pages_per_volume,
                limit=args.limit,
            )
            report = external_bench.evaluate_external_benchmark(
                samples, methods, restorer, args.out, dataset_name="Manga109-s", seed=args.seed
            )
            print(f"evaluated {report['pages']} Manga109-s pages -> {args.out}")
            return 0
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
    except (generate.GenerationError, evaluate.EvaluationError, external_bench.ExternalBenchError,
            region_paths.RegionPathError, real_capture.RealCaptureError,
            infer.InferenceError, fonts.FontError, tiling.TilingError, OSError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
