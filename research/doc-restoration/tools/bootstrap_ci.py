"""Percentile bootstrap confidence intervals from a `docres.eval-report/1` report.json.

Pages are resampled with replacement inside each family; the macro statistic
(mean over families of the micro-aggregated rate) is recomputed per draw.
For every method other than the baseline the paired difference against the
baseline is reported, resampling the same page ids for both methods.
"""
import argparse
import json
import random
import sys
from pathlib import Path


def _rates(pages):
    chars = sum(p["hallucination"]["reference_chars"] for p in pages)
    h = [sum(p["hallucination"][k] for p in pages) for k in ("insertions", "substitutions", "deletions")]
    return {"cer": sum(h) / chars, "ins_sub_per_1000": 1000 * (h[0] + h[1]) / chars}


def macro(by_family, ids_by_family):
    out = {"cer": 0.0, "ins_sub_per_1000": 0.0}
    for family, ids in ids_by_family.items():
        rates = _rates([by_family[family][i] for i in ids])
        for k in out:
            out[k] += rates[k] / len(ids_by_family)
    return out


def load(*report_paths):
    """Merge methods from several reports over the same pages; the first report wins on a name clash."""
    methods = {}
    for report_path in report_paths:
        report = json.loads(Path(report_path).read_text(encoding="utf-8"))
        for m in report["methods"]:
            if m["name"] in methods:
                continue
            fam = {}
            for p in m["pages"]:
                fam.setdefault(p["family"], {})[p["page_id"]] = p
            methods[m["name"]] = fam
    base = next(iter(methods.values()))
    for name, fam in methods.items():
        if {f: set(v) for f, v in fam.items()} != {f: set(v) for f, v in base.items()}:
            raise ValueError(f"method {name!r} covers different pages than the others; reports are not comparable")
    return methods


def interval(values, alpha=0.05):
    values = sorted(values)
    lo = values[int(len(values) * alpha / 2)]
    hi = values[min(len(values) - 1, int(len(values) * (1 - alpha / 2)))]
    return lo, hi


def bootstrap(methods, baseline="identity", draws=2000, seed=0):
    rng = random.Random(seed)
    families = {f: sorted(ids) for f, ids in ((f, methods[baseline][f]) for f in methods[baseline])}
    samples = {name: {"cer": [], "ins_sub_per_1000": []} for name in methods}
    diffs = {name: {"cer": [], "ins_sub_per_1000": []} for name in methods if name != baseline}
    for _ in range(draws):
        ids = {f: [rng.choice(v) for _ in v] for f, v in families.items()}
        stat = {name: macro(fam, ids) for name, fam in methods.items()}
        for name, s in stat.items():
            for k, v in s.items():
                samples[name][k].append(v)
        for name in diffs:
            for k in diffs[name]:
                diffs[name][k].append(stat[name][k] - stat[baseline][k])
    point = {name: macro(fam, {f: sorted(v) for f, v in fam.items()}) for name, fam in methods.items()}
    return point, samples, diffs


def render(point, samples, diffs, baseline, draws):
    rows = [f"# Bootstrap 95% intervals ({draws} draws, page resampling within family)", "",
            "| method | CER | CER 95% | ins+sub/1000 | ins+sub 95% |", "| --- | --- | --- | --- | --- |"]
    for name, p in point.items():
        c, h = interval(samples[name]["cer"]), interval(samples[name]["ins_sub_per_1000"])
        rows.append(f"| {name} | {p['cer']:.4f} | {c[0]:.4f} - {c[1]:.4f} | {p['ins_sub_per_1000']:.1f} | {h[0]:.1f} - {h[1]:.1f} |")
    rows += ["", f"## Paired difference vs {baseline} (negative CER is better)", "",
             "| method | dCER | 95% | dins+sub/1000 | 95% |", "| --- | --- | --- | --- | --- |"]
    for name, d in diffs.items():
        c, h = interval(d["cer"]), interval(d["ins_sub_per_1000"])
        pc = point[name]["cer"] - point[baseline]["cer"]
        ph = point[name]["ins_sub_per_1000"] - point[baseline]["ins_sub_per_1000"]
        rows.append(f"| {name} | {pc:+.4f} | {c[0]:+.4f} - {c[1]:+.4f} | {ph:+.1f} | {h[0]:+.1f} - {h[1]:+.1f} |")
    return "\n".join(rows) + "\n"


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("report", type=Path, nargs="+", help="one or more report.json over the same pages")
    p.add_argument("--baseline", default="identity", help="method the paired differences are taken against")
    p.add_argument("--draws", type=int, default=2000)
    p.add_argument("--seed", type=int, default=0)
    args = p.parse_args(argv)
    methods = load(*args.report)
    point, samples, diffs = bootstrap(methods, args.baseline, args.draws, args.seed)
    sys.stdout.write(render(point, samples, diffs, args.baseline, args.draws))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
