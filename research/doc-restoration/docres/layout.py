"""Page templates: fixed-pitch typesetting that records exact boxes for every annotation.

Typesetting is intentionally simple (one glyph per cell, no kinsoku, no vertical glyph
substitution) because the benchmark needs known geometry, not typographic fidelity.
"""

from __future__ import annotations

import unicodedata
from dataclasses import dataclass, field

import numpy as np
from PIL import Image, ImageDraw, ImageFont

# Original sentences written for this project; no external text is used.
CORPUS: list[tuple[str, list[tuple[int, int, str]]]] = [
    ("口と田と日の字を丁寧に書く。", [(0, 1, "くち")]),
    ("がぎぐげご、ざじずぜぞ、だぢづでど。", []),
    ("ぱぴぷぺぽは半濁点を持つ。", []),
    ("小さな「っ」や「ゃ」や「ょ」を拾う。", []),
    ("鬱蒼とした森の画像を読み取る。", [(0, 2, "うっそう")]),
    ("数字は2026年12月20日の三行目にある。", []),
    ("薄い灰色の図版と黄色の背景を区別する。", []),
    ("縦書きの列は右から左へ読み進める。", []),
    ("文字の線が潰れず、穴が塞がらないこと。", []),
    ("句読点、中黒、括弧の位置を保つ。", []),
    ("復元は元の字形を作り変えてはならない。", []),
    ("固定ピッチで並べた見本の文章である。", []),
    ("問1 (1) x + 2y = 10、a - b = 3/4 の値を求めよ。", []),
    ("問2 下線部「ア」について、次のあ〜えから選びなさい。", [(2, 5, "かせんぶ")]),
    ("面積は 12.5 cm2 で、比は 3 : 5 である。", [(0, 2, "めんせき")]),
    ("ぱ行・ば行の細画や小さな「っ」と句点「。」を保つ。", [(6, 8, "さいかく")]),
]

HEADINGS = ["試験用の見本ページ", "合成文書の評価", "字形保存の確認"]
CAPTIONS = ["図1 写真風の模様", "図2 薄い灰色の図版", "図3 黄色の背景"]

_COUNTER_CHARS = set("口田日目回国")
_PUNCT_CHARS = set("、。，．・「」『』（）")
_SMALL_KANA = set("ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮ")
_MANY_STROKES = set("鬱蒼龍鬱驚")


def classify_char(ch: str) -> str | None:
    """Topology evaluation kind of a character, or None when it is not tracked."""
    if ch in _COUNTER_CHARS:
        return "counter"
    if ch in _PUNCT_CHARS:
        return "punctuation"
    if ch in _SMALL_KANA:
        return "small_kana"
    if ch in _MANY_STROKES:
        return "many_strokes"
    decomposed = unicodedata.normalize("NFD", ch)
    if len(decomposed) == 2:
        if decomposed[1] == "゙":
            return "dakuten"
        if decomposed[1] == "゚":
            return "handakuten"
    return None


@dataclass
class Template:
    id: str
    orientation: str
    heading: bool = False
    ruby: bool = False
    protections: tuple[str, ...] = ()
    body_lines: int = 4
    red_line: bool = False


TEMPLATES: dict[str, Template] = {t.id: t for t in (
    Template("h-body", "horizontal", body_lines=6, protections=("photo",)),
    Template("h-heading", "horizontal", heading=True, body_lines=3, protections=("light_gray", "bright_yellow")),
    Template("v-body", "vertical", body_lines=5, protections=("bleed_through",)),
    Template("mixed-ruby", "mixed", heading=True, ruby=True, body_lines=4, protections=("photo",)),
    Template("h-red", "horizontal", body_lines=3, red_line=True, protections=("light_gray",)),
)}


@dataclass
class RenderedPage:
    image: Image.Image
    mask: Image.Image
    lines: list[dict] = field(default_factory=list)
    topology_regions: list[dict] = field(default_factory=list)
    protection_regions: list[dict] = field(default_factory=list)
    orientation: str = "horizontal"


_PROTECTION_LABELS = {"photo": 1, "light_gray": 2, "bright_yellow": 3, "red_text": 4, "bleed_through": 5}
PAPER = (252, 250, 246)
INK = (20, 20, 20)
RED_INK = (200, 30, 30)


def _fill_mask(mask: Image.Image, kind: str, box: list[int]) -> None:
    ImageDraw.Draw(mask).rectangle([box[0], box[1], box[2] - 1, box[3] - 1], fill=_PROTECTION_LABELS[kind])


def _photo_texture(rng: np.random.Generator, w: int, h: int) -> Image.Image:
    coarse = rng.random((max(h // 16, 2), max(w // 16, 2), 3)) * 180 + 40
    img = Image.fromarray(coarse.astype(np.uint8)).resize((w, h), Image.BICUBIC)
    return img


def _draw_cells(draw: ImageDraw.ImageDraw, font: ImageFont.FreeTypeFont, text: str,
                origin: tuple[int, int], size: int, vertical: bool, fill: tuple[int, int, int]):
    """Draw one glyph per cell; return the cell boxes in text order."""
    cells = []
    x0, y0 = origin
    for i, ch in enumerate(text):
        cx, cy = (x0, y0 + i * size) if vertical else (x0 + i * size, y0)
        draw.text((cx + size // 2, cy + size // 2), ch, font=font, fill=fill, anchor="mm")
        cells.append([cx, cy, cx + size, cy + size])
    return cells


def _record_line(page: RenderedPage, line_id: str, text: str, cells: list[list[int]], vertical: bool,
                 ruby: list[dict] | None = None) -> None:
    box = [min(c[0] for c in cells), min(c[1] for c in cells), max(c[2] for c in cells), max(c[3] for c in cells)]
    entry = {"id": line_id, "text": text, "bbox": box, "vertical": vertical,
             "reading_order": len(page.lines)}
    if ruby:
        entry["ruby"] = ruby
    page.lines.append(entry)
    for ch, cell in zip(text, cells):
        kind = classify_char(ch)
        if kind:
            page.topology_regions.append({"char": ch, "kind": kind, "line_id": line_id, "bbox": cell})


def _fit(text: str, capacity: int) -> str:
    return text[:capacity]


def render_page(template_id: str, size_px: tuple[int, int], dpi: int, font_path: str,
                rng: np.random.Generator) -> RenderedPage:
    t = TEMPLATES[template_id]
    w, h = size_px
    cell = max(int(round(dpi / 6)), 8)
    margin = max(int(w * 0.06), cell)
    font = ImageFont.truetype(font_path, cell)
    image = Image.new("RGB", (w, h), PAPER)
    mask = Image.new("L", (w, h), 0)
    draw = ImageDraw.Draw(image)
    page = RenderedPage(image=image, mask=mask, orientation=t.orientation)

    text_bottom = int(h * 0.62) if t.protections else h - margin
    cursor_y = margin
    sentences = [CORPUS[i] for i in rng.permutation(len(CORPUS))]
    if t.ruby:
        # Stable sort: ruby-bearing sentences first so every ruby page carries annotations.
        sentences.sort(key=lambda s: not s[1])
    next_sentence = iter(sentences * 4)

    if t.heading:
        big = int(cell * 1.5)
        big_font = ImageFont.truetype(font_path, big)
        text = _fit(HEADINGS[int(rng.integers(len(HEADINGS)))], (w - 2 * margin) // big)
        cells = _draw_cells(draw, big_font, text, (margin, cursor_y), big, False, INK)
        _record_line(page, f"l{len(page.lines)}", text, cells, False)
        cursor_y += big + cell

    if t.orientation == "vertical" or t.orientation == "mixed":
        _vertical_body(page, t, draw, font, cell, margin, cursor_y, text_bottom, next_sentence)
    else:
        capacity = (w - 2 * margin) // cell
        for _ in range(t.body_lines):
            if cursor_y + cell > text_bottom:
                break
            text, _ruby = next(next_sentence)
            text = _fit(text, capacity)
            color = INK
            if t.red_line and len(page.lines) == 1:
                color = RED_INK
            cells = _draw_cells(draw, font, text, (margin, cursor_y), cell, False, color)
            _record_line(page, f"l{len(page.lines)}", text, cells, False)
            if color is RED_INK:
                page.protection_regions.append({"kind": "red_text", "bbox": page.lines[-1]["bbox"][:]})
                _fill_mask(mask, "red_text", page.lines[-1]["bbox"])
            cursor_y += cell * 2

    _draw_protections(page, t, draw, font, cell, margin, int(h * 0.66), rng)
    return page


def _vertical_body(page, t, draw, font, cell, margin, top, bottom, next_sentence):
    w = page.image.width
    column_h = max((bottom - top) // cell, 1)
    column_pitch = cell * 3 if t.ruby else cell * 2
    x = w - margin - cell
    for _ in range(t.body_lines):
        if x < margin:
            break
        text, ruby_spec = next(next_sentence)
        text = _fit(text, column_h)
        cells = _draw_cells(draw, font, text, (x, top), cell, True, INK)
        ruby_entries = []
        if t.ruby:
            ruby_font = ImageFont.truetype(font.path, max(cell // 2, 6))
            for start, end, reading in ruby_spec:
                if end > len(text):
                    continue
                base = cells[start:end]
                rx = max(c[2] for c in base)
                ry0 = min(c[1] for c in base)
                rcells = _draw_cells(draw, ruby_font, reading, (rx, ry0), max(cell // 2, 6), True, INK)
                box = [rcells[0][0], rcells[0][1], max(c[2] for c in rcells), rcells[-1][3]]
                ruby_entries.append({"base_start": start, "base_end": end, "text": reading, "bbox": box})
        _record_line(page, f"l{len(page.lines)}", text, cells, True, ruby_entries)
        x -= column_pitch


def _draw_protections(page: RenderedPage, t: Template, draw, font, cell: int, margin: int, top: int,
                      rng: np.random.Generator) -> None:
    w, h = page.image.size
    if not t.protections:
        return
    slot_w = (w - 2 * margin) // len(t.protections)
    height = max(min(h - top - margin - cell * 2, int(h * 0.22)), cell * 2)
    for i, kind in enumerate(t.protections):
        x0 = margin + i * slot_w
        box = [x0, top, x0 + slot_w - cell, top + height]
        if box[2] - box[0] < cell or box[3] > h:
            continue
        width, hh = box[2] - box[0], box[3] - box[1]
        if kind == "photo":
            page.image.paste(_photo_texture(rng, width, hh), (box[0], box[1]))
        elif kind == "light_gray":
            draw.rectangle([box[0], box[1], box[2] - 1, box[3] - 1], fill=(232, 232, 232), outline=(210, 210, 210))
        elif kind == "bright_yellow":
            draw.rectangle([box[0], box[1], box[2] - 1, box[3] - 1], fill=(255, 244, 60))
        elif kind == "bleed_through":
            draw.rectangle([box[0], box[1], box[2] - 1, box[3] - 1], fill=(246, 240, 226))
            ghost = Image.new("L", (width, hh), 0)
            gd = ImageDraw.Draw(ghost)
            for row in range(0, hh - cell, cell * 2):
                gd.text((width // 2, row + cell // 2), "裏写り" * 3, font=font, fill=40, anchor="mm")
            ghost = ghost.transpose(Image.FLIP_LEFT_RIGHT)
            tint = Image.new("RGB", (width, hh), (214, 206, 190))
            page.image.paste(tint, (box[0], box[1]), ghost)
        page.protection_regions.append({"kind": kind, "bbox": box})
        _fill_mask(page.mask, kind, box)
        caption = CAPTIONS[i % len(CAPTIONS)]
        cap_cap = max((slot_w - cell) // cell, 1)
        caption = caption[:cap_cap]
        cells = _draw_cells(draw, font, caption, (x0, box[3] + cell // 2), cell, False, INK)
        if cells[-1][3] <= h:
            _record_line(page, f"l{len(page.lines)}", caption, cells, False)
