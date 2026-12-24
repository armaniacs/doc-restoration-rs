# PBI-31 結果メモ: 領域限定・縦書き回転経路の比較

日付: 2026-12-24

## 実施内容

- `research/doc-restoration/docres/region_paths.py` を実装（stdlib + `numpy` + `pillow` のみ、`python -W error` 警告ゼロ）。
  - `dynamic_pad_box`、`group_boxes_by_aspect`、`feather_mask` / `feather_composite`（重み和 1.0 保証）、純 numpy 補助検出器 `detect_fallback_boxes`、空・低信頼度フォールバック、`vertical_rotated`（90 度回転 -> 復元 -> 逆回転）、3 経路比較ハーネス `evaluate_three_paths`。
- `docres region-bench` CLI とオフラインテスト `research/doc-restoration/tests/test_region_paths.py` を追加。
- 合成 `val` 20 頁（縦書き行あり 8 頁・36 領域、`onnx-1x-aux-fp`、リリース `doc-restoration` CLI）で 3 経路を実測（出力先 `/tmp/docres-pbi31/report/`、リポジトリ外）。

## 実測比較表（全体 20 頁）

| 経路 | PSNR (dB) | SSIM | 文字 PSNR | インク MAE | 背景 MAE | 人工彩色 | フォールバック | 時間中央値 (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `full_page` | **26.03** | **0.9088** | **19.83** | **38.93** | **9.81** | **0.13** | 0 | **786.2** |
| `region_limited` | 21.32 | 0.6463 | 19.47 | 39.12 | 11.56 | 11.41 | 0 | 979.0 |
| `vertical_rotated` | 21.29 | 0.6461 | 19.45 | 39.36 | 11.64 | 11.41 | 0 | 983.9 |

## 縦書き頁サブセット（8 頁・回転適用 36 領域）

| 経路 | PSNR (dB) | SSIM | 文字 PSNR | インク MAE | 回転適用数 | 時間中央値 (ms) |
|---|---:|---:|---:|---:|---:|---:|
| `full_page` | **25.28** | **0.9105** | **19.36** | **41.72** | 0 | **788.8** |
| `region_limited` | 19.66 | 0.6619 | 18.97 | 41.98 | 0 | 988.9 |
| `vertical_rotated` | 19.59 | 0.6615 | 18.93 | 42.57 | 36 | 985.2 |

## 判定と知見

- **全頁処理（`full_page`）が全指標・速度で最良**: `region_limited` は行ボックス外の劣化ノイズ・色ノイズがそのまま残るため全頁 PSNR/SSIM が大きく低下し（人工彩色 11.41）、文字ボックス内だけでも周囲の照明文脈を欠くため `full_page` より劣化した。
- **縦書き 90 度回転仮説は不採用**: 縦書き 36 領域に回転正規化を適用した結果、非回転 `region_limited` よりわずかに悪化（インク MAE `41.98 -> 42.57`、文字 PSNR `18.97 -> 18.93`）し、`full_page` にも及ばなかった。
- 注: 本計測の `region_limited` / `vertical_rotated` は行単位で CLI サブプロセスを起動しているため、プロセス起動・モデルロードのオーバーヘッドを含む。ただし文字領域内の画質自体が `full_page` を下回るため、現行 Rust ライブラリ（全頁推論 + `TextRegionConfig` ソフトマスク合成）の方針を維持し、90 度回転経路は採用しない。
- なお、`val` メタデータの `protected_regions` は 0 件のため、保護領域の定量差は `-`（`PubLayNet` 側の実測で評価済み）。
