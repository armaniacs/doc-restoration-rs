"""OCR-independent glyph fidelity: nearest-template classification of every character cell.

Each cell of a method output is cropped using the generator's own cell geometry and matched
against templates rendered from the dataset font. A cell that the clean page classifies
correctly but a method output classifies as another character is a glyph substitution
introduced by degradation or restoration, which the OCR-based proxy cannot separate from
OCR misreads. On rotated pages, every method except `clean` is assumed to be in the
degraded orientation and is rotated back to the clean page geometry before cropping.

Usage: glyph_fidelity.py <dataset> --fonts-dir DIR [--split val] [--unseal-test] NAME=DIR [NAME=DIR ...]
The method `degraded` (the dataset's degraded PNG) and `clean` are always included.
"""
import argparse
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from docres import fonts  # noqa: E402
from docres.degrade import PAPER_FILL  # noqa: E402


def cell_boxes(line):
    """Cell boxes in text order, or None when the geometry is not fixed-pitch (ruby lines)."""
    if line.get("ruby"):
        return None
    x0, y0, x1, y1 = line["bbox"]
    vertical = line["vertical"]
    size = (x1 - x0) if vertical else (y1 - y0)
    n = len(line["text"])
    if size <= 0 or (y1 - y0 if vertical else x1 - x0) != size * n:
        return None
    return size, [[x0, y0 + i * size, x0 + size, y0 + (i + 1) * size] if vertical
                  else [x0 + i * size, y0, x0 + (i + 1) * size, y1] for i in range(n)]


class Templates:
    def __init__(self, font_path):
        self.font_path = str(font_path)
        self._fonts, self._cache = {}, {}

    def render(self, ch, size):
        key = (ch, size)
        if key not in self._cache:
            font = self._fonts.setdefault(size, ImageFont.truetype(self.font_path, size))
            im = Image.new("L", (size, size), 255)
            ImageDraw.Draw(im).text((size // 2, size // 2), ch, font=font, fill=0, anchor="mm")
            self._cache[key] = _unit(np.asarray(im, dtype=np.float32))
        return self._cache[key]

    def matrix(self, vocab, size):
        return np.stack([self.render(c, size) for c in vocab])


def _unit(a):
    a = 255.0 - a
    a = a - a.mean()
    n = np.linalg.norm(a)
    return (a / n if n > 1e-6 else a).ravel()


def classify(crop, matrix, vocab):
    """Nearest template by normalised correlation; blank crops get None."""
    v = _unit(np.asarray(crop.convert("L"), dtype=np.float32))
    if not v.any():
        return None
    return vocab[int(np.argmax(matrix @ v))]


def evaluate(dataset, templates, methods, split="val"):
    """Return {method: {page_id: [(true_char, predicted_char, family), ...]}}.

    `templates` may be a single `Templates` instance or a dict keyed by font id.
    """
    dataset = Path(dataset)
    pages = sorted((dataset / "meta").glob(f"{split}-*.json"))
    metas = [json.loads(p.read_text(encoding="utf-8")) for p in pages]
    vocab = sorted({ch for m in metas for ln in m["lines"] for ch in ln["text"] if not ch.isspace()})
    matrices = {}
    out = {name: {} for name in methods}
    for meta in metas:
        angle = float(meta["degradation"]["params"].get("rotation_deg", 0.0))
        font_id = meta["font"]["id"]
        tmpl = templates[font_id] if isinstance(templates, dict) else templates
        for name, resolver in methods.items():
            image = Image.open(resolver(meta)).convert("RGB")
            if angle and name != "clean":
                image = image.rotate(-angle, resample=Image.BICUBIC, fillcolor=PAPER_FILL)
            rows = []
            for line in meta["lines"]:
                geo = cell_boxes(line)
                if geo is None:
                    continue
                size, boxes = geo
                mkey = (font_id if isinstance(templates, dict) else "", size)
                if mkey not in matrices:
                    matrices[mkey] = tmpl.matrix(vocab, size)
                for ch, box in zip(line["text"], boxes):
                    if ch.isspace():
                        continue
                    rows.append((ch, classify(image.crop(tuple(box)), matrices[mkey], vocab),
                                 meta["degradation"]["family"]))
            out[name][meta["page_id"]] = rows
    return out


def summarize(results, baseline="degraded"):
    summary = {}
    for name, pages in results.items():
        per_family = defaultdict(lambda: [0, 0])
        for rows in pages.values():
            for ch, pred, family in rows:
                per_family[family][0] += pred == ch
                per_family[family][1] += 1
        total = [sum(v[0] for v in per_family.values()), sum(v[1] for v in per_family.values())]
        summary[name] = {"accuracy": total[0] / total[1],
                         "by_family": {f: v[0] / v[1] for f, v in sorted(per_family.items())}}
    base = results[baseline]
    for name, pages in results.items():
        fixed = regressed = 0
        flips = Counter()
        by_family = defaultdict(lambda: {"cells": 0, "fixed": 0, "regressed": 0})
        for pid, rows in pages.items():
            for (ch, p, family), (_, b, _) in zip(rows, base[pid]):
                by_family[family]["cells"] += 1
                if p == ch and b != ch:
                    fixed += 1
                    by_family[family]["fixed"] += 1
                elif p != ch and b == ch:
                    regressed += 1
                    by_family[family]["regressed"] += 1
                    flips[(ch, p)] += 1
        summary[name]["vs_" + baseline] = {"fixed": fixed, "regressed": regressed,
                                           "top_regressions": [[a, b, n] for (a, b), n in flips.most_common(8)]}
        summary[name]["by_family_vs_" + baseline] = {
            family: {**counts, "flipped_per_1000": 1000.0 * counts["regressed"] / counts["cells"]}
            for family, counts in sorted(by_family.items())}
    return summary


def render_markdown(summary, baseline="degraded"):
    rows = [f"# Glyph fidelity (nearest-template, OCR independent)", "",
            f"| method | accuracy | fixed vs {baseline} | regressed vs {baseline} |", "| --- | --- | --- | --- |"]
    for name, s in summary.items():
        v = s["vs_" + baseline]
        rows.append(f"| {name} | {s['accuracy']:.4f} | {v['fixed']} | {v['regressed']} |")
    for name, s in summary.items():
        if s["vs_" + baseline]["top_regressions"]:
            pairs = ", ".join(f"{a}->{b} x{n}" for a, b, n in s["vs_" + baseline]["top_regressions"])
            rows.append(f"\n{name} top regressions: {pairs}")
    return "\n".join(rows) + "\n"


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("dataset", type=Path)
    p.add_argument("method", nargs="*", help="NAME=DIR with <page_id>.png outputs")
    p.add_argument("--fonts-dir", type=Path, required=True)
    p.add_argument("--split", default="val", choices=("train", "val", "test"))
    p.add_argument("--unseal-test", action="store_true",
                   help="required to evaluate the sealed test split")
    p.add_argument("--json", type=Path, help="also write the summary as JSON")
    args = p.parse_args(argv)
    if args.split == "test" and not args.unseal_test:
        print("glyph_fidelity: the test split is sealed; pass --unseal-test to evaluate it", file=sys.stderr)
        return 2
    try:
        manifest = json.loads((args.dataset / "manifest.json").read_text(encoding="utf-8"))
        templates_by_font = {
            f["id"]: Templates(fonts.load_font(args.fonts_dir, f["id"])[0])
            for f in manifest["fonts"]
        }
    except (OSError, ValueError, KeyError, fonts.FontError) as exc:
        print(f"glyph_fidelity: {exc}", file=sys.stderr)
        return 2
    methods = {
        "clean": lambda m, d=args.dataset: d / m["files"]["clean_png"]["path"],
        "degraded": lambda m, d=args.dataset: d / m["files"]["degraded_png"]["path"],
    }
    for item in args.method:
        name, _, directory = item.partition("=")
        methods[name] = lambda m, d=Path(directory): d / f"{m['page_id']}.png"
    results = evaluate(args.dataset, templates_by_font, methods, args.split)
    summary = summarize(results)
    if args.json:
        args.json.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    sys.stdout.write(render_markdown(summary))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
