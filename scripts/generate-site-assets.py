#!/usr/bin/env python3
"""Generate rights-clean synthetic showcase WebP assets for GitHub Pages demo.

Uses only SIL OFL-1.1 fonts (BIZ UDPGothic Regular, BIZ UDPMincho Regular) and
synthetic validation pages. Never reads private or copyrighted real scans.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

MODEL_1X = (
    "doc-restoration-1x-auxmask-v0.1.0.onnx",
    "dad50eb51f14df1abb795850140b6a7fddeffc5e716d44366444c398fc56995e",
    256,
)
MODEL_2X = (
    "doc-restoration-2x-textfirst-t128-v0.1.0.onnx",
    "65cd0e2a8b2a9dcf2b853e21c089ce4304ea7fd6e5568fe0fd7cbb9a043401f3",
    128,
)

VARIANTS = [
    {"id": "original", "label": "原本（劣化入力）"},
    {"id": "classical-1x", "label": "古典 1x（文字優先）"},
    {"id": "classical-2x", "label": "古典 2x（文字優先）"},
    {"id": "onnx-1x-fp", "label": "ONNX 1x（全頁一様）"},
    {"id": "onnx-1x-tf", "label": "ONNX 1x（文字優先）"},
    {"id": "onnx-2x-tf", "label": "ONNX 2x（文字優先）"},
    {"id": "onnx-2x-fp", "label": "ONNX 2x（全頁一様）"},
]


def _run_cli(cli: Path, args: list[str]) -> None:
    cmd = [str(cli), *args]
    res = subprocess.run(cmd, check=False, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(f"CLI failed ({res.returncode}): {' '.join(cmd)}\n{res.stderr}")


def _build_halftone_map_scene(fonts_dir: Path) -> tuple[Image.Image, Image.Image]:
    """Create a rights-clean synthetic page with fine text, ruby, '。', and monochrome halftone map."""
    w, h = 640, 960
    clean = Image.new("RGB", (w, h), (252, 251, 248))
    draw = ImageDraw.Draw(clean)

    mincho_path = fonts_dir / "biz-udpmincho-regular" / "font.ttf"
    gothic_path = fonts_dir / "biz-udpgothic-regular" / "font.ttf"
    f_title = ImageFont.truetype(str(gothic_path), 26)
    f_body = ImageFont.truetype(str(mincho_path), 24)
    f_ruby = ImageFont.truetype(str(mincho_path), 13)
    f_small = ImageFont.truetype(str(gothic_path), 20)

    draw.text((40, 32), "問3  次の地図と文章を読み、答えなさい。", fill=(22, 22, 22), font=f_title)
    draw.line((40, 72, 600, 72), fill=(35, 35, 35), width=2)

    lines = [
        "日本列島の地形と気候の特徴を確認します。",
        "冬の季節風は山脈に当たり雪を降らせます。",
        "平野では稲作や畑作がさかんに行われます。",
    ]
    y = 104
    rubies = [
        (0, 42, "にほんれっとう"),
        (1, 112, "きせつふう"),
        (2, 42, "へいや"),
    ]
    ruby_map = {idx: (x, txt) for idx, x, txt in rubies}
    for i, text in enumerate(lines):
        if i in ruby_map:
            rx, rt = ruby_map[i]
            draw.text((rx, y - 16), rt, fill=(32, 32, 32), font=f_ruby)
        draw.text((40, y), text, fill=(24, 24, 24), font=f_body)
        y += 56

    # Small structured table to inspect thin rule sharpening.
    tx0, ty0, tx1, ty1 = 40, 286, 600, 412
    draw.rectangle((tx0, ty0, tx1, ty1), outline=(30, 30, 30), width=2)
    draw.line((tx0, ty0 + 42, tx1, ty0 + 42), fill=(30, 30, 30), width=1)
    draw.line((tx0, ty0 + 84, tx1, ty0 + 84), fill=(30, 30, 30), width=1)
    draw.line((172, ty0, 172, ty1), fill=(30, 30, 30), width=1)
    draw.line((388, ty0, 388, ty1), fill=(30, 30, 30), width=1)
    rows = [
        ("区分", "主な地形", "降水の特徴"),
        ("日本海側", "平野・海岸段丘", "冬に雪が多い。"),
        ("太平洋側", "リアス海岸", "夏に雨が多い。"),
    ]
    for r_idx, row in enumerate(rows):
        ry = ty0 + 10 + r_idx * 42
        draw.text((54, ry), row[0], fill=(22, 22, 22), font=f_small)
        draw.text((186, ry), row[1], fill=(22, 22, 22), font=f_small)
        draw.text((404, ry), row[2], fill=(22, 22, 22), font=f_small)

    # High-density monochrome halftone diagram with white-outlined labels/symbols.
    mx0, my0, mx1, my1 = 40, 444, 600, 756
    arr = np.asarray(clean).copy()
    yy, xx = np.mgrid[my0:my1, mx0:mx1]
    bayer4 = (
        np.array(
            [
                [0, 8, 2, 10],
                [12, 4, 14, 6],
                [3, 11, 1, 9],
                [15, 7, 13, 5],
            ],
            dtype=np.float32,
        )
        / 16.0
    )
    tile = bayer4[(yy - my0) % 4, (xx - mx0) % 4]
    cx, cy = (mx0 + mx1) * 0.5, (my0 + my1) * 0.5
    dist = np.sqrt(((xx - cx) / 210.0) ** 2 + ((yy - cy) / 116.0) ** 2)
    wave = 0.08 * np.sin((xx - mx0) * 0.032) + 0.06 * np.cos((yy - my0) * 0.045)
    land = (dist + wave) < 0.92
    ridge = (dist + wave) < 0.56
    peak = (dist + wave) < 0.28

    patch = np.full((my1 - my0, mx1 - mx0, 3), 246, dtype=np.uint8)
    # Light sea stipple
    sea_dots = (~land) & (tile > 0.86)
    patch[sea_dots] = 185
    # Dense monochrome halftone land (triggers halftone guard)
    land_dots = land & (tile < 0.78)
    patch[land_dots] = 105
    ridge_dots = ridge & (tile < 0.88)
    patch[ridge_dots] = 68
    peak_fill = peak & (tile < 0.94)
    patch[peak_fill] = 45
    arr[my0:my1, mx0:mx1] = patch

    clean = Image.fromarray(arr)
    draw = ImageDraw.Draw(clean)
    draw.rectangle((mx0, my0, mx1, my1), outline=(28, 28, 28), width=2)
    # White-outlined symbols & labels over dense halftone
    for sx, sy, lbl in [(205, 560, "ア"), (320, 610, "イ"), (435, 595, "ウ")]:
        draw.ellipse((sx - 20, sy - 20, sx + 20, sy + 20), fill=(250, 250, 250), outline=(25, 25, 25), width=2)
        draw.text((sx, sy), lbl, fill=(20, 20, 20), font=f_small, anchor="mm")
    # Small legend and footer lines
    draw.text((54, 458), "図A 模式地形図（濃網掛け保護）", fill=(24, 24, 24), font=f_small)
    draw.text((40, 782), "最も標高が高い地点の記号を選びなさい。", fill=(24, 24, 24), font=f_body)
    draw.text((40, 830), "句点「。」や濁点「が・ば・ぷ」を確認。", fill=(24, 24, 24), font=f_body)
    draw.text((528, 898), "- 1 -", fill=(55, 55, 55), font=f_small)

    # Deterministic faded-scan degradation + exact 2x2 area-averaged LR
    rng = np.random.default_rng(3703)
    deg = clean.filter(ImageFilter.GaussianBlur(0.55))
    darr = np.asarray(deg, dtype=np.float32)
    darr = darr * 0.78 + 210.0 * 0.22
    # Subtle horizontal paper shading + light monochrome grain
    ramp = np.linspace(0.92, 1.0, w, dtype=np.float32)[None, :, None]
    darr *= ramp
    noise = rng.normal(0.0, 4.5, (h, w, 1)).astype(np.float32)
    darr = np.clip(np.rint(darr + noise), 0, 255).astype(np.uint8)
    degraded = Image.fromarray(darr)
    lr = degraded.resize((w // 2, h // 2), Image.BOX)
    return degraded, lr


def _save_webp(src: Path | Image.Image, dst: Path, *, lossless: bool) -> int:
    img = src if isinstance(src, Image.Image) else Image.open(src)
    img = img.convert("RGB")
    if lossless:
        img.save(dst, format="WEBP", lossless=True, quality=100, method=4)
    else:
        img.save(dst, format="WEBP", quality=92, method=4)
    return dst.stat().st_size


def _render_variants(
    cli: Path,
    models_dir: Path,
    degraded_png: Path,
    degraded_lr_png: Path,
    out_dir: Path,
    *,
    lossless: bool,
) -> dict[str, str]:
    m1_path = models_dir / MODEL_1X[0]
    m2_path = models_dir / MODEL_2X[0]
    if not m1_path.is_file() or not m2_path.is_file():
        raise FileNotFoundError(f"missing official ONNX models in {models_dir}")

    out_dir.mkdir(parents=True, exist_ok=True)
    files: dict[str, str] = {}
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        jobs = [
            ("classical-1x", degraded_png, ["--method", "classical", "--scale", "1x", "--region", "text-first"]),
            ("classical-2x", degraded_lr_png, ["--method", "classical", "--scale", "2x", "--region", "text-first"]),
            (
                "onnx-1x-fp",
                degraded_png,
                [
                    "--method", "onnx", "--scale", "1x", "--region", "full-page",
                    "--tile-size", str(MODEL_1X[2]), "--model", str(m1_path), "--model-sha256", MODEL_1X[1],
                ],
            ),
            (
                "onnx-1x-tf",
                degraded_png,
                [
                    "--method", "onnx", "--scale", "1x", "--region", "text-first",
                    "--tile-size", str(MODEL_1X[2]), "--model", str(m1_path), "--model-sha256", MODEL_1X[1],
                ],
            ),
            (
                "onnx-2x-tf",
                degraded_lr_png,
                [
                    "--method", "onnx", "--scale", "2x", "--region", "text-first",
                    "--tile-size", str(MODEL_2X[2]), "--model", str(m2_path), "--model-sha256", MODEL_2X[1],
                ],
            ),
            (
                "onnx-2x-fp",
                degraded_lr_png,
                [
                    "--method", "onnx", "--scale", "2x", "--region", "full-page",
                    "--tile-size", str(MODEL_2X[2]), "--model", str(m2_path), "--model-sha256", MODEL_2X[1],
                ],
            ),
        ]

        size0 = _save_webp(degraded_png, out_dir / "original.webp", lossless=lossless)
        files["original"] = f"{out_dir.name}/original.webp"
        print(f"  {out_dir.name}/original.webp: {size0} B ({'lossless' if lossless else 'q92'})")
        for vid, src_in, extra in jobs:
            png_out = tmp / f"{vid}.png"
            _run_cli(cli, ["restore", str(src_in), "-o", str(png_out), *extra])
            size = _save_webp(png_out, out_dir / f"{vid}.webp", lossless=lossless)
            files[vid] = f"{out_dir.name}/{vid}.webp"
            print(f"  {out_dir.name}/{vid}.webp: {size} B ({'lossless' if lossless else 'q92'})")
    return files


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate synthetic demo assets for GitHub Pages.")
    ap.add_argument("--cli", type=Path, required=True, help="Path to release doc-restoration binary")
    ap.add_argument("--models-dir", type=Path, required=True, help="Directory with official v0.1.0 ONNX models")
    ap.add_argument("--dataset-dir", type=Path, required=True, help="Synthetic dataset root containing val-0003/val-0008")
    ap.add_argument("--fonts-dir", type=Path, required=True, help="Directory with pinned OFL-1.1 fonts")
    ap.add_argument("--out-dir", type=Path, default=Path("site/assets/demo"))
    args = ap.parse_args()

    out_root = args.out_dir
    out_root.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory() as td:
        hm_deg = Path(td) / "halftone-map-deg.png"
        hm_lr = Path(td) / "halftone-map-lr.png"
        im_deg, im_lr = _build_halftone_map_scene(args.fonts_dir)
        im_deg.save(hm_deg)
        im_lr.save(hm_lr)

        specs = [
            {
                "id": "ruby-photo",
                "title": "薄文字・ルビ・図版保護",
                "summary": "SIL OFL-1.1 明朝・ゴシック混在＋カラー図版（合成 val-0003）。2x 超解像で極小ルビを引き締めつつ、下部のカラー図版を滑らかに保ちます。",
                "degraded": args.dataset_dir / "degraded" / "val-0003.png",
                "degraded_lr": args.dataset_dir / "degraded_lr" / "val-0003.png",
                "lossless": False,
                "defaultA": "original",
                "defaultB": "onnx-2x-tf",
                "defaultSplit": 52,
                "presets": [
                    {"label": "全体", "x": 50, "y": 50, "zoom": 1},
                    {"label": "ルビ・本文 (400%)", "x": 28, "y": 28, "zoom": 4, "a": "original", "b": "onnx-2x-tf"},
                    {"label": "カラー図版保護 (200%)", "x": 48, "y": 76, "zoom": 2, "a": "classical-2x", "b": "onnx-2x-tf"},
                ],
            },
            {
                "id": "illum-shadow",
                "title": "強照明ムラ・紙地影",
                "summary": "強い片側照明ムラと高ノイズを加えた合成頁（val-0008）。1x の全頁一様モード（aux_residual_split）は紙地の影ごと均一な白へ整えます。",
                "degraded": args.dataset_dir / "degraded" / "val-0008.png",
                "degraded_lr": args.dataset_dir / "degraded_lr" / "val-0008.png",
                "lossless": False,
                "defaultA": "original",
                "defaultB": "onnx-1x-fp",
                "defaultSplit": 50,
                "presets": [
                    {"label": "全体", "x": 50, "y": 50, "zoom": 1},
                    {"label": "左端の紙地影 (200%)", "x": 18, "y": 32, "zoom": 2, "a": "onnx-1x-tf", "b": "onnx-1x-fp"},
                    {"label": "本文ノイズ除去 (400%)", "x": 35, "y": 22, "zoom": 4, "a": "classical-1x", "b": "onnx-1x-fp"},
                ],
            },
            {
                "id": "halftone-map",
                "title": "濃網掛け保護・無彩色",
                "summary": "句点「。」・細画ルビ・表枠線・濃網掛け図版と白抜き記号を含む合成頁。網掛けの黒潰れやモノクロ文字の色転びを抑える PBI-37c ガードを確認できます。",
                "degraded": hm_deg,
                "degraded_lr": hm_lr,
                "lossless": False,
                "defaultA": "classical-2x",
                "defaultB": "onnx-2x-tf",
                "defaultSplit": 50,
                "presets": [
                    {"label": "全体", "x": 50, "y": 50, "zoom": 1},
                    {"label": "濃網掛け・白抜き保護 (200%)", "x": 50, "y": 62, "zoom": 2, "a": "classical-2x", "b": "onnx-2x-tf"},
                    {"label": "細画ルビ・本文 (400%)", "x": 34, "y": 17, "zoom": 4, "a": "original", "b": "onnx-2x-tf"},
                    {"label": "句点「。」・濁点 (400%)", "x": 38, "y": 88, "zoom": 4, "a": "original", "b": "onnx-2x-tf"},
                ],
            },
        ]

        manifest_scenes = []
        for s in specs:
            print(f"Generating scene: {s['id']}")
            sdir = out_root / s["id"]
            files = _render_variants(
                args.cli,
                args.models_dir,
                s["degraded"],
                s["degraded_lr"],
                sdir,
                lossless=s["lossless"],
            )
            with Image.open(sdir / "original.webp") as im:
                sw, sh = im.size
            manifest_scenes.append(
                {
                    "id": s["id"],
                    "title": s["title"],
                    "summary": s["summary"],
                    "width": sw,
                    "height": sh,
                    "defaultA": s["defaultA"],
                    "defaultB": s["defaultB"],
                    "defaultSplit": s["defaultSplit"],
                    "files": files,
                    "presets": s["presets"],
                }
            )

    manifest = {
        "schemaVersion": 1,
        "provenance": "100% synthetic SIL OFL-1.1 pages generated locally (BIZ UDPGothic Regular, BIZ UDPMincho Regular); no real scans.",
        "variants": VARIANTS,
        "scenes": manifest_scenes,
    }
    manifest_path = out_root / "scenes.json"
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    total_bytes = sum(p.stat().st_size for p in out_root.rglob("*") if p.is_file())
    print(f"wrote {manifest_path} (total demo assets: {total_bytes / 1024:.1f} KiB)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
