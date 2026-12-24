# 外部ゼロショット評価: PubLayNet validation 20 頁（v0.1.0 凍結モデル）

日付: 2026-12-24

## 1. 目的と条件

`doc-restoration` `v0.1.0` / `v0.1.1` の公式モデル（PBI-37c）を、学習・チューニングに一切使っていない英語学術 PDF レイアウトデータセット **PubLayNet**（`validation` 分割 20 頁）に対して完全ゼロショットで実測した。

- データ取得元: `jordanparker6/publaynet`（`validation`、`offset=0`, `stride=5`, `count=20`、全頁 `612x792` px）
- 権利条件: アノテーション `CDLA-Permissive-1.0`、画像 PubMed Central OA（商用利用可）。取得画像・出力画像は Git リポジトリ外へ配置
- 領域内訳: 文字ボックス 240 個（`4,721,498` px、20 頁）、保護ボックス（`table`/`figure`）24 個（`1,736,629` px、17 頁）
- 劣化条件: `degrade_for_zero_shot`（`seed=20261224`、`GaussianBlur(0.65)` -> 薄インク `0.78*x + 212*0.22` -> 横方向照明ムラ `0.94..1.0` -> 単色ガウス雑音 `sigma=4.0` -> JPEG `q=78`、2x 入力は `Image.BOX` 厳密 2x2 平均 `306x396`）
- 推論基盤: Apple M1（`arm64`）、`--release` ビルド済み `doc-restoration` CLI（`tract-onnx = "=0.23.11"`、SHA-256 検証付き）

## 2. 再現コマンド

リポジトリ外（例: `/tmp/docres-external-bench`）へ取得・評価する。

```sh
# 1. PubLayNet validation 20 頁を取得（リポジトリ外のみ許可）
PYTHONPATH=research/doc-restoration uv run --no-project --with numpy --with pillow \
  python -m docres.cli external-bench fetch-publaynet \
  --out /tmp/docres-external-bench/publaynet \
  --count 20 --offset 0 --stride 5

# 2. 凍結 v0.1.0 公式モデルで 7 方式をゼロショット評価
PYTHONPATH=research/doc-restoration uv run --no-project --with numpy --with pillow \
  python -m docres.cli external-bench eval-publaynet \
  --data-dir /tmp/docres-external-bench/publaynet \
  --out /tmp/docres-external-bench/publaynet-report \
  --cli /path/to/doc-restoration \
  --models-dir /path/to/v0.1.0-release-assets \
  --limit 20
```

## 3. 実測結果（20 頁平均、時間のみ中央値）

| 方式 | PSNR (dB) | SSIM | 文字 PSNR (dB) | 文字インク MAE | 文字背景 MAE | 保護 PSNR (dB) | 保護輝度差 | 保護彩度 MAE | 人工彩色 MAE | 時間中央値 (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `identity` | 19.80 | 0.7682 | 18.36 | 43.95 | 22.47 | 20.17 | 0.0399 | 1.94 | 0.15 | 0.0 |
| `classical-1x` | 17.62 | 0.8040 | 15.44 | 67.48 | 16.28 | 19.17 | 0.0503 | 2.17 | 0.11 | 301.4 |
| `classical-2x` | 16.50 | 0.7587 | 14.40 | 34.48 | 23.89 | 16.93 | 0.0453 | 2.36 | 0.10 | 109.5 |
| `onnx-1x-aux-fp` | 19.44 | **0.8139** | 16.95 | 47.51 | **10.68** | **20.87** | **0.0152** | 2.01 | 0.01 | 2690.1 |
| `onnx-1x-aux-tf` | 18.99 | 0.7839 | 16.95 | 47.51 | 10.88 | 20.56 | 0.0240 | 2.28 | 0.04 | 3157.7 |
| `onnx-2x-fp` | 15.09 | 0.6519 | 12.57 | 73.33 | 19.23 | 17.03 | 0.0219 | 2.77 | **0.00** | 740.7 |
| `onnx-2x-tf` | 15.07 | 0.6549 | 12.57 | 73.33 | 19.28 | 17.06 | 0.0230 | 2.63 | 0.02 | 640.6 |

`protected_*` は保護ボックスを持つ 17 頁の平均、`text_*` は全 20 頁の平均。

## 4. 分析と正直なドメインギャップ

- **`1x` モデル（特に `onnx-1x-aux-fp`）はドメイン外でも背景除去・図版保護・無彩色維持が安定**:
  - SSIM **0.8139**、文字背景 MAE **10.68**（`identity` 22.47 から半減以上）、保護 PSNR **20.87 dB**、保護輝度差 **0.0152** と、いずれも全 7 方式で最良だった。
  - 人工彩色 MAE は **0.01**（`onnx-2x-fp` は **0.00**）であり、Rust 側の `clamp_invented_chroma` を含む無彩色保護がドメイン外でも機能している。
  - 一方で文字インク MAE は `47.51`（`identity` 43.95）で、`classical-1x`（67.48）より大きく改善するものの、極小英字の濃度は若干揺らぐ。
- **`2x` モデルは低解像度（`306x396`）英語学術紙面で明確なドメインギャップを示す**:
  - PubLayNet の `612x792`（72 DPI 相当）をさらに 2x 縮小した `306x396` では英字本文が数画素高になり、日本語明朝・ゴシック中心で学習した `onnx-2x-fp/tf` は PSNR `15.09 / 15.07 dB`・SSIM `0.6519 / 0.6549`・文字インク MAE `73.33` へ低下した。
  - 現時点の `v0.1.0` `2x` モデルは、文字が極端に小さい英語 72 DPI スキャンへのゼロショット適用は不向きであり、`1x`（`onnx-1x-aux-fp`）または高 DPI 展開後の利用が安全。
- **処理時間中央値（`612x792`）**: `classical-2x` `109.5 ms`、`classical-1x` `301.4 ms`、`onnx-2x-tf` `640.6 ms`、`onnx-2x-fp` `740.7 ms`、`onnx-1x-aux-fp` `2690.1 ms`、`onnx-1x-aux-tf` `3157.7 ms`。

## 5. Manga109-s ローカル評価手順（承認取得後に 1 コマンド）

`Manga109`（学術・非商用限定）は使用せず、Hugging Face 上で個別承認済みの **`hal-utokyo/Manga109-s`**（商用 R&D 可・非再配布・全頁掲載 20% 未満・帰属表示必須）のみを使用する。ローカルへ展開後（リポジトリ外）に以下 1 コマンドで同一指標を計測できる。

```sh
PYTHONPATH=research/doc-restoration uv run --no-project --with numpy --with pillow \
  python -m docres.cli external-bench eval-manga109s \
  --data-dir /path/to/Manga109-s \
  --out /tmp/docres-external-bench/manga109s-report \
  --cli /path/to/doc-restoration \
  --models-dir /path/to/v0.1.0-release-assets \
  --ack-manga109s-license \
  --max-pages-per-volume 2 \
  --limit 20
```

`--ack-manga109s-license` 未指定時は拒否し、巻あたり抽出頁数は自動的に 20% 未満へ制限される。
