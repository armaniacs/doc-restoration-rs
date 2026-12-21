"""Character-level state transitions between two methods from `evaluate --dump-ocr` output.

Every reference character is aligned (difflib, normalized page text) to each method's OCR text
and labelled ok (matched), sub (inside a replaced block) or del (inside a deleted block).
The 3 x 3 transition table shows, for instance, how many characters a baseline dropped but a
candidate now reads wrongly: those raise the substitution count while lowering CER, so the
(insertions + substitutions) proxy alone cannot tell them from a candidate that corrupted a
character the baseline read correctly (ok -> sub).
"""
import argparse
import json
import sys
from collections import Counter
from difflib import SequenceMatcher
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from docres import metrics  # noqa: E402

CER_DEF = {"unicode_normalization": "NFKC", "strip_whitespace": True, "denominator": "reference_length"}
STATES = ("ok", "sub", "del")


def char_states(reference: str, hypothesis: str) -> list[str]:
    ref = metrics.normalize_text(reference, CER_DEF)
    hyp = metrics.normalize_text(hypothesis, CER_DEF)
    states = ["del"] * len(ref)
    for tag, i1, i2, _j1, _j2 in SequenceMatcher(None, ref, hyp, autojunk=False).get_opcodes():
        if tag == "equal":
            label = "ok"
        elif tag == "replace":
            label = "sub"
        else:
            label = "del"
        for i in range(i1, i2):
            states[i] = label
    return states


def transitions(dataset, dump, baseline, candidate, split="val"):
    counts = {}
    for meta_path in sorted((Path(dataset) / "meta").glob(f"{split}-*.json")):
        meta = json.loads(meta_path.read_text(encoding="utf-8"))
        family = meta["degradation"]["family"]
        texts = {n: (Path(dump) / n / f"{meta['page_id']}.txt").read_text(encoding="utf-8") for n in (baseline, candidate)}
        base = char_states(meta["ground_truth"], texts[baseline])
        cand = char_states(meta["ground_truth"], texts[candidate])
        table = counts.setdefault(family, Counter())
        for b, c in zip(base, cand):
            table[(b, c)] += 1
    return counts


def render(counts, baseline, candidate):
    rows = [f"# Character transitions: {baseline} (rows) -> {candidate} (columns)", ""]
    for family in sorted(counts):
        t = counts[family]
        total = sum(t.values())
        rows += [f"## {family} ({total} reference characters)", "",
                 f"| {baseline} \\ {candidate} | ok | sub | del |", "| --- | --- | --- | --- |"]
        for b in STATES:
            rows.append(f"| {b} | " + " | ".join(str(t[(b, c)]) for c in STATES) + " |")
        harmed = t[("ok", "sub")] + t[("ok", "del")]
        recovered = t[("sub", "ok")] + t[("del", "ok")]
        converted = t[("del", "sub")]
        rows += ["", f"- recovered (not ok -> ok): {recovered}", f"- harmed (ok -> not ok): {harmed}",
                 f"- dropped before, misread now (del -> sub): {converted}", ""]
    return "\n".join(rows)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("dataset", type=Path)
    p.add_argument("dump", type=Path)
    p.add_argument("--baseline", default="identity")
    p.add_argument("--candidate", required=True)
    p.add_argument("--split", default="val")
    args = p.parse_args(argv)
    sys.stdout.write(render(transitions(args.dataset, args.dump, args.baseline, args.candidate, args.split),
                            args.baseline, args.candidate))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
