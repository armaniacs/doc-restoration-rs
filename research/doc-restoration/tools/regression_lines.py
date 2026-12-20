"""Per-line comparison of two methods from `evaluate --dump-ocr` output.

A reference line is "correct" for a method when its normalized text appears
among the method's OCR lines (the same rule as `error_lines` in the report).
Lines correct for the baseline but wrong for the candidate are regressions
introduced by restoration; the reverse are fixes.
"""
import argparse
import json
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from docres import metrics  # noqa: E402

CER_DEF = {"unicode_normalization": "NFKC", "strip_whitespace": True, "denominator": "reference_length"}


def _lines(text):
    out = [metrics.normalize_text(x, CER_DEF) for x in text.split("\n")]
    return [x for x in out if x]


def compare(dataset, dump, baseline, candidate, split="val", examples=5):
    meta_dir = Path(dataset) / "meta"
    stats = defaultdict(lambda: {"lines": 0, "fixed": 0, "regressed": 0, "both_wrong": 0, "both_right": 0})
    samples = defaultdict(list)
    for meta_path in sorted(meta_dir.glob(f"{split}-*.json")):
        meta = json.loads(meta_path.read_text(encoding="utf-8"))
        page_id = meta_path.stem
        family = meta["degradation"]["family"]
        base_set = set(_lines((Path(dump) / baseline / f"{page_id}.txt").read_text(encoding="utf-8")))
        cand_set = set(_lines((Path(dump) / candidate / f"{page_id}.txt").read_text(encoding="utf-8")))
        for ref_line in _lines(meta["ground_truth"]):
            s = stats[family]
            s["lines"] += 1
            b, c = ref_line in base_set, ref_line in cand_set
            key = "both_right" if b and c else "fixed" if c else "regressed" if b else "both_wrong"
            s[key] += 1
            if key == "regressed" and len(samples[family]) < examples:
                near = min(cand_set, default="", key=lambda x: _distance(ref_line, x))
                samples[family].append((page_id, ref_line, near))
    return stats, samples


def _distance(a, b):
    ins, sub, dele = metrics.edit_ops(list(a), list(b))
    return ins + sub + dele


def render(stats, samples, baseline, candidate):
    rows = [f"# Line-level comparison: {baseline} -> {candidate}", "",
            "| family | lines | fixed | regressed | both wrong | both right |", "| --- | --- | --- | --- | --- | --- |"]
    for family in sorted(stats):
        s = stats[family]
        rows.append(f"| {family} | {s['lines']} | {s['fixed']} | {s['regressed']} | {s['both_wrong']} | {s['both_right']} |")
    for family in sorted(samples):
        rows += ["", f"## Regressed lines ({family})", ""]
        rows += [f"- {pid}: ref `{ref}` / nearest candidate line `{near}`" for pid, ref, near in samples[family]]
    return "\n".join(rows) + "\n"


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("dataset", type=Path)
    p.add_argument("dump", type=Path, help="directory written by `evaluate --dump-ocr`")
    p.add_argument("--baseline", default="identity")
    p.add_argument("--candidate", required=True)
    p.add_argument("--split", default="val")
    p.add_argument("--examples", type=int, default=5)
    args = p.parse_args(argv)
    stats, samples = compare(args.dataset, args.dump, args.baseline, args.candidate, args.split, args.examples)
    sys.stdout.write(render(stats, samples, args.baseline, args.candidate))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
