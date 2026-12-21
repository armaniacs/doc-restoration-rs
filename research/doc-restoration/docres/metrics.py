"""Evaluation metrics. Definitions are documented in README ("Evaluation metrics").

Every function fails loudly (MetricError) on empty references and non-finite results
instead of returning a value that would silently bend an average.
"""

from __future__ import annotations

import math
import unicodedata
from collections import deque

import numpy as np

# Reported when two images are identical; PSNR is otherwise infinite and not JSON-safe.
PSNR_IDENTICAL_DB = 99.0


class MetricError(ValueError):
    pass


# ---------------------------------------------------------------- text metrics

def normalize_text(text: str, cer_def: dict) -> str:
    form = cer_def["unicode_normalization"]
    if form != "none":
        text = unicodedata.normalize(form, text)
    if cer_def["strip_whitespace"]:
        text = "".join(text.split())
    return text


def edit_ops(ref: list, hyp: list) -> tuple[int, int, int]:
    """Minimum edit script as (insertions, substitutions, deletions); ties prefer substitution."""
    n, m = len(ref), len(hyp)
    dist = [[0] * (m + 1) for _ in range(n + 1)]
    for i in range(n + 1):
        dist[i][0] = i
    for j in range(m + 1):
        dist[0][j] = j
    for i in range(1, n + 1):
        for j in range(1, m + 1):
            cost = 0 if ref[i - 1] == hyp[j - 1] else 1
            dist[i][j] = min(dist[i - 1][j - 1] + cost, dist[i - 1][j] + 1, dist[i][j - 1] + 1)
    ins = sub = dele = 0
    i, j = n, m
    while i > 0 or j > 0:
        if i > 0 and j > 0:
            cost = 0 if ref[i - 1] == hyp[j - 1] else 1
            if dist[i][j] == dist[i - 1][j - 1] + cost:
                sub += cost
                i, j = i - 1, j - 1
                continue
        if i > 0 and dist[i][j] == dist[i - 1][j] + 1:
            dele += 1
            i -= 1
        else:
            ins += 1
            j -= 1
    return ins, sub, dele


def _require_reference(ref: str) -> None:
    if not ref:
        raise MetricError("reference text is empty after normalization")


def text_metrics(reference: str, hypothesis: str, cer_def: dict) -> dict:
    """CER, WER (line tokens), and hallucination counts for one page."""
    ref = normalize_text(reference, cer_def)
    hyp = normalize_text(hypothesis, cer_def)
    _require_reference(ref)
    ins, sub, dele = edit_ops(list(ref), list(hyp))
    distance = ins + sub + dele
    denom = len(ref) if cer_def["denominator"] == "reference_length" else max(len(ref), len(hyp))
    cer = distance / denom

    ref_lines = [normalize_text(x, cer_def) for x in reference.split("\n")]
    hyp_lines = [normalize_text(x, cer_def) for x in hypothesis.split("\n")]
    ref_lines = [x for x in ref_lines if x]
    hyp_lines = [x for x in hyp_lines if x]
    li, ls, ld = edit_ops(ref_lines, hyp_lines)
    wer = (li + ls + ld) / len(ref_lines)
    hyp_set = set(hyp_lines)
    return {
        "cer": cer,
        "wer": wer,
        "hallucination": {
            "insertions": ins, "substitutions": sub, "deletions": dele,
            "reference_chars": len(ref),
            "reference_lines": len(ref_lines),
            "error_lines": sum(1 for line in ref_lines if line not in hyp_set),
        },
    }


# --------------------------------------------------------------- image metrics

def to_gray(img: np.ndarray) -> np.ndarray:
    arr = img.astype(np.float64)
    if arr.ndim == 2:
        return arr
    return 0.299 * arr[..., 0] + 0.587 * arr[..., 1] + 0.114 * arr[..., 2]


def psnr(ref: np.ndarray, out: np.ndarray) -> float:
    if ref.shape != out.shape:
        raise MetricError(f"shape mismatch: {ref.shape} vs {out.shape}")
    mse = float(np.mean((ref.astype(np.float64) - out.astype(np.float64)) ** 2))
    if mse == 0.0:
        return PSNR_IDENTICAL_DB
    return 10.0 * math.log10(255.0 ** 2 / mse)


def _box_mean(a: np.ndarray, k: int) -> np.ndarray:
    pad = np.pad(a, ((1, 0), (1, 0)))
    c = pad.cumsum(0).cumsum(1)
    s = c[k:, k:] - c[:-k, k:] - c[k:, :-k] + c[:-k, :-k]
    return s / (k * k)


def ssim(ref: np.ndarray, out: np.ndarray, window: int = 7) -> float:
    """Mean SSIM with a uniform window on luminance (not the Gaussian-window reference variant)."""
    a, b = to_gray(ref), to_gray(out)
    if a.shape != b.shape:
        raise MetricError(f"shape mismatch: {a.shape} vs {b.shape}")
    if min(a.shape) < window:
        raise MetricError("image smaller than SSIM window")
    c1, c2 = (0.01 * 255) ** 2, (0.03 * 255) ** 2
    mu_a, mu_b = _box_mean(a, window), _box_mean(b, window)
    var_a = _box_mean(a * a, window) - mu_a ** 2
    var_b = _box_mean(b * b, window) - mu_b ** 2
    cov = _box_mean(a * b, window) - mu_a * mu_b
    score = ((2 * mu_a * mu_b + c1) * (2 * cov + c2)) / ((mu_a ** 2 + mu_b ** 2 + c1) * (var_a + var_b + c2))
    return float(score.mean())


# ----------------------------------------------------------- topology metrics

def otsu_ink(gray: np.ndarray) -> np.ndarray:
    """Binary ink mask (True = dark) using Otsu's threshold on the crop itself."""
    hist = np.bincount(np.clip(gray, 0, 255).astype(np.uint8).ravel(), minlength=256).astype(np.float64)
    total = hist.sum()
    sum_all = float((np.arange(256) * hist).sum())
    best_t, best_var, w0, sum0 = 0, -1.0, 0.0, 0.0
    for t in range(256):
        w0 += hist[t]
        if w0 == 0:
            continue
        w1 = total - w0
        if w1 == 0:
            break
        sum0 += t * hist[t]
        m0, m1 = sum0 / w0, (sum_all - sum0) / w1
        var = w0 * w1 * (m0 - m1) ** 2
        if var > best_var:
            best_var, best_t = var, t
    # A flat crop has no ink; the strict inequality keeps it empty.
    if best_var <= 0:
        return np.zeros(gray.shape, dtype=bool)
    return gray <= best_t


def _components(mask: np.ndarray, eight: bool) -> list[list[tuple[int, int]]]:
    h, w = mask.shape
    seen = np.zeros_like(mask, dtype=bool)
    steps = [(-1, 0), (1, 0), (0, -1), (0, 1)]
    if eight:
        steps += [(-1, -1), (-1, 1), (1, -1), (1, 1)]
    comps = []
    for y in range(h):
        for x in range(w):
            if mask[y, x] and not seen[y, x]:
                seen[y, x] = True
                queue, comp = deque([(y, x)]), []
                while queue:
                    cy, cx = queue.popleft()
                    comp.append((cy, cx))
                    for dy, dx in steps:
                        ny, nx = cy + dy, cx + dx
                        if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not seen[ny, nx]:
                            seen[ny, nx] = True
                            queue.append((ny, nx))
                comps.append(comp)
    return comps


def glyph_topology(gray_crop: np.ndarray) -> dict:
    """Ink components (8-connected), holes (4-connected background not touching the border), ink area."""
    ink = otsu_ink(gray_crop)
    holes = 0
    h, w = ink.shape
    for comp in _components(~ink, eight=False):
        if not any(y in (0, h - 1) or x in (0, w - 1) for y, x in comp):
            holes += 1
    return {"components": len(_components(ink, eight=True)), "holes": holes, "ink": int(ink.sum())}


_DIACRITIC_KINDS = ("dakuten", "handakuten", "punctuation", "small_kana")


def topology_counts(ref_gray: np.ndarray, out_gray: np.ndarray, regions: list[dict]) -> dict:
    """Compare glyph topology of each known region between the reference and the output."""
    counts = {"regions_evaluated": 0, "counter_total": 0, "counter_preserved": 0,
              "diacritic_total": 0, "diacritic_preserved": 0, "component_count_delta_sum": 0}
    for region in regions:
        x0, y0, x1, y1 = region["bbox"]
        ref_t = glyph_topology(ref_gray[y0:y1, x0:x1])
        out_t = glyph_topology(out_gray[y0:y1, x0:x1])
        if ref_t["ink"] == 0:
            continue
        counts["regions_evaluated"] += 1
        counts["component_count_delta_sum"] += out_t["components"] - ref_t["components"]
        if region["kind"] == "counter" and ref_t["holes"] >= 1:
            counts["counter_total"] += 1
            counts["counter_preserved"] += int(out_t["holes"] >= ref_t["holes"])
        elif region["kind"] in _DIACRITIC_KINDS:
            counts["diacritic_total"] += 1
            area_ratio = out_t["ink"] / ref_t["ink"]
            counts["diacritic_preserved"] += int(
                out_t["components"] >= ref_t["components"] and 0.5 <= area_ratio <= 2.0)
    return counts


# ----------------------------------------------------------- protection metric

def _hsv(rgb: np.ndarray) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    x = rgb.astype(np.float64) / 255.0
    mx, mn = x.max(-1), x.min(-1)
    delta = mx - mn
    r, g, b = x[..., 0], x[..., 1], x[..., 2]
    hue = np.zeros_like(mx)
    nz = delta > 0
    rc = nz & (mx == r)
    gc = nz & (mx == g) & ~rc
    bc = nz & ~rc & ~gc
    hue[rc] = ((g - b)[rc] / delta[rc]) % 6
    hue[gc] = (b - r)[gc] / delta[gc] + 2
    hue[bc] = (r - g)[bc] / delta[bc] + 4
    sat = np.where(mx > 0, delta / np.where(mx > 0, mx, 1), 0.0)
    return hue * 60.0, sat, mx


def _region_stats(rgb: np.ndarray, pixels: np.ndarray) -> tuple[float, float, float]:
    hue, sat, val = _hsv(rgb[pixels])
    lum = float(to_gray(rgb)[pixels].mean() / 255.0)
    # Hue is circular and meaningless for grey pixels, so average it as a saturation-weighted vector.
    rad = np.deg2rad(hue)
    vx, vy = float((sat * np.cos(rad)).sum()), float((sat * np.sin(rad)).sum())
    angle = math.degrees(math.atan2(vy, vx)) % 360.0 if math.hypot(vx, vy) > 1e-9 else 0.0
    return lum, angle, float(sat.mean())


def protection_deltas(ref_rgb: np.ndarray, out_rgb: np.ndarray, label_mask: np.ndarray,
                      regions: list[dict], labels: dict[str, int]) -> dict:
    """Mean absolute change of luminance, hue and saturation inside protected regions.

    Only pixels whose mask label equals the region's kind count, so overlapping regions
    and pixels outside the mask are ignored.
    """
    lum_d, hue_d, sat_d, used = 0.0, 0.0, 0.0, 0
    for region in regions:
        x0, y0, x1, y1 = region["bbox"]
        pixels = np.zeros(label_mask.shape, dtype=bool)
        pixels[y0:y1, x0:x1] = label_mask[y0:y1, x0:x1] == labels[region["kind"]]
        if not pixels.any():
            continue
        lr, hr, sr = _region_stats(ref_rgb, pixels)
        lo, ho, so = _region_stats(out_rgb, pixels)
        diff = abs(hr - ho) % 360.0
        lum_d += abs(lr - lo)
        hue_d += min(diff, 360.0 - diff) if (sr > 0.05 or so > 0.05) else 0.0
        sat_d += abs(sr - so)
        used += 1
    if used == 0:
        return {"regions_evaluated": 0, "luminance_delta": 0.0, "hue_delta_deg": 0.0, "saturation_delta": 0.0}
    return {"regions_evaluated": used, "luminance_delta": lum_d / used,
            "hue_delta_deg": hue_d / used, "saturation_delta": sat_d / used}


# ----------------------------------------------------------------- aggregation

def _sum(pages: list[dict], group: str, key: str) -> int:
    return sum(p[group][key] for p in pages)


def aggregate(pages: list[dict], cer_def: dict) -> dict:
    """Aggregate page entries into one metrics dict; rates are derived from summed counts."""
    if not pages:
        raise MetricError("cannot aggregate zero pages")
    cers = [p["cer"] for p in pages]
    if cer_def["aggregation"] == "micro":
        if cer_def["denominator"] != "reference_length":
            raise MetricError("micro CER requires denominator reference_length")
        errors = sum(h["insertions"] + h["substitutions"] + h["deletions"] for h in (p["hallucination"] for p in pages))
        cer = errors / _sum(pages, "hallucination", "reference_chars")
    elif cer_def["aggregation"] == "page_median":
        cer = float(np.median(cers))
    else:
        cer = float(np.mean(cers))

    ref_chars = _sum(pages, "hallucination", "reference_chars")
    ref_lines = _sum(pages, "hallucination", "reference_lines")
    metrics = {
        "cer": cer,
        "wer": float(np.mean([p["wer"] for p in pages])),
        "insertion_per_1000": _sum(pages, "hallucination", "insertions") / ref_chars * 1000.0,
        "substitution_per_1000": _sum(pages, "hallucination", "substitutions") / ref_chars * 1000.0,
        "error_line_rate": _sum(pages, "hallucination", "error_lines") / ref_lines,
    }
    counter_total = _sum(pages, "topology", "counter_total")
    diacritic_total = _sum(pages, "topology", "diacritic_total")
    regions = _sum(pages, "topology", "regions_evaluated")
    # None marks "no such region in this group"; it is never replaced by a default rate.
    metrics["counter_preserved_rate"] = (
        _sum(pages, "topology", "counter_preserved") / counter_total if counter_total else None)
    metrics["diacritic_preserved_rate"] = (
        _sum(pages, "topology", "diacritic_preserved") / diacritic_total if diacritic_total else None)
    metrics["component_count_delta_mean"] = (
        _sum(pages, "topology", "component_count_delta_sum") / regions if regions else None)

    weight = _sum(pages, "protection", "regions_evaluated")
    for key in ("luminance_delta", "hue_delta_deg", "saturation_delta"):
        metrics[key] = (sum(p["protection"][key] * p["protection"]["regions_evaluated"] for p in pages) / weight
                        if weight else None)
    for key in ("psnr_db", "ssim", "cpu_ms"):
        values = [p[key] for p in pages if key in p]
        metrics[key] = float(np.mean(values)) if values else None
    for key, value in metrics.items():
        if value is not None and not math.isfinite(value):
            raise MetricError(f"non-finite aggregate {key}")
    return metrics


def macro_average(by_family: dict[str, dict]) -> dict:
    """Unweighted mean over families, skipping families where a metric is undefined."""
    names = sorted({k for entry in by_family.values() for k in entry["metrics"]})
    out = {}
    for name in names:
        values = [e["metrics"][name] for e in by_family.values() if e["metrics"].get(name) is not None]
        out[name] = float(np.mean(values)) if values else None
    return out
