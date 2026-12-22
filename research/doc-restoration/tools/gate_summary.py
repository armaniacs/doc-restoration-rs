"""Gate and character-transition summary for a full evaluation report.

Reads one `docres.eval-report/1` report per OCR, the matching `evaluate --dump-ocr`
directories, and `glyph_fidelity.py --json` summaries. It evaluates the
pre-registered hallucination gate and auxiliary gates H1-H3 per family and OCR.

Definitions:
- pre-registered gate: candidate insertion+substitution per 1000 reference
  characters is not above the PBI-15 baseline on the same family and OCR.
- H1: ok -> non-ok characters per 1000 (against identity) are at most
  max(2 * PBI-15 rate, PBI-15 rate + 5).
- H2: non-ok -> ok recoveries are more numerous than ok -> non-ok harms.
- H3: template glyph flips per 1000 cells are at most 5.
"""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import char_transitions  # noqa: E402


class GateError(ValueError):
    pass


def _method(report, name):
    for method in report["methods"]:
        if method["name"] == name:
            return method
    raise GateError(f"method {name!r} is missing from the report")


def rates_by_family(report, method_name):
    pages = _method(report, method_name)["pages"]
    grouped = {}
    for page in pages:
        grouped.setdefault(page["family"], []).append(page)
    out = {}
    for family, group in sorted(grouped.items()):
        chars = sum(p["hallucination"]["reference_chars"] for p in group)
        if chars <= 0:
            raise GateError(f"{method_name}/{family}: no reference characters")
        ins = sum(p["hallucination"]["insertions"] for p in group)
        sub = sum(p["hallucination"]["substitutions"] for p in group)
        dele = sum(p["hallucination"]["deletions"] for p in group)
        out[family] = {
            "character_count": chars,
            "cer": (ins + sub + dele) / chars,
            "ins_sub_per_1000": 1000.0 * (ins + sub) / chars,
        }
    return out


def transition_summary(counts):
    total = sum(counts.values())
    if total <= 0:
        raise GateError("transition table has no characters")
    harmed = counts[("ok", "sub")] + counts[("ok", "del")]
    recovered = counts[("sub", "ok")] + counts[("del", "ok")]
    return {
        "characters": total,
        "ok_to_sub": counts[("ok", "sub")],
        "ok_to_del": counts[("ok", "del")],
        "sub_to_ok": counts[("sub", "ok")],
        "del_to_ok": counts[("del", "ok")],
        "del_to_sub": counts[("del", "sub")],
        "harmed": harmed,
        "recovered": recovered,
        "harmed_per_1000": 1000.0 * harmed / total,
        "recovered_per_1000": 1000.0 * recovered / total,
    }


def auxiliary_gates(candidate, pbi15, flipped_per_1000):
    threshold = max(2.0 * pbi15["harmed_per_1000"], pbi15["harmed_per_1000"] + 5.0)
    return {
        "H1": {"harmed_per_1000": candidate["harmed_per_1000"], "threshold": threshold,
               "pass": candidate["harmed_per_1000"] <= threshold},
        "H2": {"recovered_per_1000": candidate["recovered_per_1000"],
               "harmed_per_1000": candidate["harmed_per_1000"],
               "pass": candidate["recovered"] > candidate["harmed"]},
        "H3": {"flipped_per_1000": flipped_per_1000, "pass": flipped_per_1000 <= 5.0},
    }


def _glyph_flip(glyph, method, family):
    try:
        detail = glyph[method]["by_family_vs_degraded"][family]
    except KeyError as exc:
        raise GateError(f"glyph summary misses {method}/{family}") from exc
    return float(detail["flipped_per_1000"])


def _macro(family_rates):
    families = sorted(family_rates)
    if not families:
        raise GateError("no degradation families")
    return {key: sum(family_rates[f][key] for f in families) / len(families)
            for key in ("cer", "ins_sub_per_1000")}


def summarize(dataset, reports, dumps, glyphs, candidate, pbi15, baseline, split):
    names = sorted(reports)
    if names != sorted(dumps) or names != sorted(glyphs):
        raise GateError("OCR names must match across reports, dumps and glyph summaries")
    out = {"candidate": candidate, "pbi15": pbi15, "baseline": baseline, "split": split, "ocr": {}}
    for name in names:
        report = json.loads(Path(reports[name]).read_text(encoding="utf-8"))
        glyph = json.loads(Path(glyphs[name]).read_text(encoding="utf-8"))
        cand_rates = rates_by_family(report, candidate)
        pbi_rates = rates_by_family(report, pbi15)
        if sorted(cand_rates) != sorted(pbi_rates):
            raise GateError(f"{name}: candidate and PBI-15 cover different families")
        cand_trans = char_transitions.transitions(dataset, dumps[name], baseline, candidate, split)
        pbi_trans = char_transitions.transitions(dataset, dumps[name], baseline, pbi15, split)
        families = {}
        for family in sorted(cand_rates):
            if family not in cand_trans or family not in pbi_trans:
                raise GateError(f"{name}/{family}: missing OCR dump pages")
            cand_t = transition_summary(cand_trans[family])
            pbi_t = transition_summary(pbi_trans[family])
            gates = auxiliary_gates(cand_t, pbi_t, _glyph_flip(glyph, candidate, family))
            families[family] = {
                "candidate": cand_rates[family],
                "pbi15": pbi_rates[family],
                "cer_improved_vs_pbi15": cand_rates[family]["cer"] < pbi_rates[family]["cer"],
                "predefined_gate": {
                    "candidate_ins_sub_per_1000": cand_rates[family]["ins_sub_per_1000"],
                    "pbi15_ins_sub_per_1000": pbi_rates[family]["ins_sub_per_1000"],
                    "pass": cand_rates[family]["ins_sub_per_1000"] <= pbi_rates[family]["ins_sub_per_1000"],
                },
                "transitions": {"candidate": cand_t, "pbi15": pbi_t},
                **gates,
            }
        cand_macro, pbi_macro = _macro(cand_rates), _macro(pbi_rates)
        out["ocr"][name] = {
            "families": families,
            "macro": {"candidate": cand_macro, "pbi15": pbi_macro,
                      "cer_improved_vs_pbi15": cand_macro["cer"] < pbi_macro["cer"]},
            "all_auxiliary_gates": all(
                row["H1"]["pass"] and row["H2"]["pass"] and row["H3"]["pass"] for row in families.values()),
            "all_predefined_gates": all(row["predefined_gate"]["pass"] for row in families.values()),
            "all_cer_improved": all(row["cer_improved_vs_pbi15"] for row in families.values()),
        }
    out["summary"] = {
        "all_ocr_auxiliary_gates": all(v["all_auxiliary_gates"] for v in out["ocr"].values()),
        "all_ocr_predefined_gates": all(v["all_predefined_gates"] for v in out["ocr"].values()),
        "all_ocr_cer_improved": all(v["all_cer_improved"] for v in out["ocr"].values()),
    }
    return out


def render_markdown(summary):
    rows = [f"# Gate summary: {summary['candidate']} vs {summary['pbi15']} ({summary['split']})", "",
            "| OCR | family | cand CER | PBI-15 CER | dCER | cand ins+sub | PBI-15 ins+sub | predefined | "
            "cand harmed/1000 | PBI-15 harmed/1000 | H1 limit | H1 | H2 rec/harmed/1000 | H2 | H3 flips/1000 | H3 |",
            "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
    for ocr_name, ocr in summary["ocr"].items():
        for family, row in ocr["families"].items():
            c, p = row["candidate"], row["pbi15"]
            t = row["transitions"]
            verdict = lambda ok: "pass" if ok else "fail"
            rows.append(
                f"| {ocr_name} | {family} | {c['cer']:.4f} | {p['cer']:.4f} | {c['cer'] - p['cer']:+.4f} | "
                f"{c['ins_sub_per_1000']:.1f} | {p['ins_sub_per_1000']:.1f} | "
                f"{verdict(row['predefined_gate']['pass'])} | {row['H1']['harmed_per_1000']:.1f} | "
                f"{t['pbi15']['harmed_per_1000']:.1f} | {row['H1']['threshold']:.1f} | "
                f"{verdict(row['H1']['pass'])} | "
                f"{row['H2']['recovered_per_1000']:.1f}/{row['H2']['harmed_per_1000']:.1f} | "
                f"{verdict(row['H2']['pass'])} | {row['H3']['flipped_per_1000']:.2f} | "
                f"{verdict(row['H3']['pass'])} |")
        macro = ocr["macro"]
        rows += ["", f"OCR {ocr_name}: macro CER {macro['candidate']['cer']:.4f} vs "
                     f"{macro['pbi15']['cer']:.4f}; auxiliary gates "
                     f"{'pass' if ocr['all_auxiliary_gates'] else 'fail'}; predefined gates "
                     f"{'pass' if ocr['all_predefined_gates'] else 'fail'}; CER improved "
                     f"{'yes' if ocr['all_cer_improved'] else 'no'}.", ""]
    s = summary["summary"]
    rows += ["## Summary", "",
             f"- all OCR auxiliary gates H1-H3: {'pass' if s['all_ocr_auxiliary_gates'] else 'fail'}",
             f"- all OCR pre-registered gates: {'pass' if s['all_ocr_predefined_gates'] else 'fail'}",
             f"- all OCR CER improved over PBI-15: {'yes' if s['all_ocr_cer_improved'] else 'no'}"]
    return "\n".join(rows) + "\n"


def _parse(items):
    out = {}
    for item in items:
        name, sep, path = item.partition("=")
        if not sep or not name or not path:
            raise GateError(f"expected NAME=PATH, got {item!r}")
        if name in out:
            raise GateError(f"duplicate OCR name {name!r}")
        out[name] = Path(path)
    return out


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dataset", type=Path)
    parser.add_argument("--candidate", default="w24aug")
    parser.add_argument("--pbi15", default="enhance-0.8")
    parser.add_argument("--baseline", default="identity")
    parser.add_argument("--split", default="test")
    parser.add_argument("--report", action="append", required=True, metavar="OCR=PATH")
    parser.add_argument("--dump", action="append", required=True, metavar="OCR=DIR")
    parser.add_argument("--glyph", action="append", required=True, metavar="OCR=PATH")
    parser.add_argument("--json", type=Path)
    args = parser.parse_args(argv)
    try:
        summary = summarize(args.dataset, _parse(args.report), _parse(args.dump), _parse(args.glyph),
                            args.candidate, args.pbi15, args.baseline, args.split)
    except (OSError, ValueError, KeyError) as exc:
        print(f"gate_summary: {exc}", file=sys.stderr)
        return 2
    if args.json:
        args.json.write_text(json.dumps(summary, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
                             encoding="utf-8")
    sys.stdout.write(render_markdown(summary))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
