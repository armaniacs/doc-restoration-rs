# PBI-37 結果メモ: 印刷物品質・文字優先の 1x/2x モデル再設計・学習・自動安全ガード評価

- 実施日: 2026-12-23
- 対象 PBI: [2026-12-23-37-backlog-print-like-1x-2x-text-first-model.md](2026-12-23-37-backlog-print-like-1x-2x-text-first-model.md)
- ベースコミット: `c76842ac71e3221b0c32cd8a5ab03d9e18b84bfd`
- 判定: **条件付き候補あり・オーナー実スキャン目視最終判定待ち（PBI-25 は HOLD 維持）**
- 成果物保管先（リポジトリ外・未コミット）: `/tmp/docres-pbi37/`

> 補足: モデル重み（`.pt`, `.onnx`）、合成データセット、比較 PNG、および実スキャン画像は一切 git 管理下へ置いていない。

## 1. 実行環境とライセンス・データ来歴

### 実行環境
- OS / Arch: `macOS-27.2.1-arm64-arm-64bit`（Apple M1 MPS で学習、CPU で `tract-onnx` / CLI / OCR 評価）
- Python / 主要依存: Python `3.12.11`, NumPy `2.3.1`, Pillow `11.3.0`, FreeType `2.13.3`, PyTorch `2.11.0`
- 推論ランタイム: `tract-onnx 0.23.11`（`docres-tract-harness` および `doc-restoration` CLI リリースビルド）
- 副次 OCR 評価器: `pdfukei-orono-tiny / tiny / pdfukei 0.9.9`
- 事前学習重み: **未使用（`none (random initialisation)`）**
- テキスト条件付き再描画（パターン④）: **非採用（未実装・禁止維持）**

### 使用フォント（固定コミット・SHA-256 検証済み・非同梱）
Google Fonts 固定コミット `6ce172f74aa355ea43eb964fa4a91570a4d3064d` から取得し、`NOTICE` とデータセット `manifest.json` に記録。

| フォント ID | ライセンス | フォント SHA-256 | LICENSE SHA-256 |
| --- | --- | --- | --- |
| `biz-udpgothic-regular` | OFL-1.1 | `258d7156c165f2ff774b6efee637c22c3b950de0d8a10e501137061bc8085d01` | `e753d7155d53c747d037a445e584c8ecfca6dd79846db610417e282a736b28bc` |
| `biz-udpmincho-regular` | OFL-1.1 | `dbcea04578ac1e9d3484525e870ce491bd04361768f4d2ba4b827d96e20f891d` | `ef0ed524b3bd012f37015e986809eed6f67905456ebfc1ebd7fcc2765282ee01` |

### 合成データセット（`/tmp/docres-pbi37/dataset`）
- `manifest.json` SHA-256: `44e596824038a5efcedea6b3c4272c8ae8b9fb213a5491ecb76ad616225ab5a9`
- スキーマ / バージョン: `docres.manifest/1`, generator `0.1.0`
- 生成ライセンス: コード `MIT OR Apache-2.0` / 生成データ `Apache-2.0`
- 分割・件数・解像度:
  - `train`: 120 頁（seed `370000`〜`370119`, families: `blur-lowres`, `motion-fade`, `second-order-mild`, `faded-scan`）
  - `val`: 20 頁（seed `1000370000`〜`1000370019`, families: `illum-noise`, `second-order-mid`）
  - `test`: 20 頁（seed `2000370000`〜`2000370019`, families: `jpeg-rotate`, `second-order-full`, **封印維持・未読**）
  - テンプレート: `h-body`, `h-heading`, `h-red`, `mixed-ruby`, `v-body`（明朝・ゴシックを頁ごとに交互配置）
  - 寸法: `640x960` px（150 DPI 相当）、2x 学習用 LR は厳密 2x2 area average による位置ズレゼロ縮小（`degraded_lr/`）
- 追加要素: 入試風オリジナル短文 4 件（分数・数式記号・括弧・ルビ・濁点/半濁点・句読点）を `layout.py` へ追加し、`degrade.py` へ薄インク系 `faded-scan` ファミリを追加。
- `docres audit /tmp/docres-pbi37/dataset`: **PASS（exit 0）**

## 2. 実装変更サマリ（`research/doc-restoration/` および `NOTICE`）

- データ生成・検証: `fonts.py`（明朝追加）, `layout.py`（入試風短文）, `degrade.py`（`faded-scan`）, `schema.py`（`degraded_lr_png`）, `generate.py`（複数フォント交互・2x area 縮小・`faded-scan` を `SPLIT_FAMILIES["train"]` 末尾追加）, `cli.py`（`--fonts`/`--scale`/`--input-key`）, `NOTICE`
- 学習・損失・モデル: `data.py`（保護マスク連動パッチ抽出・scale 1/2）, `model.py`（ゼロシフト 2x skip + `PixelShuffle(2)` + パターン③ `mask_head`）, `train.py`（パターン② 文字画素/エッジ/ストローク/保護重み付け損失 + `aux_mask_weight` + 2x nearest 基準 PSNR）, `export.py`（`[1,3,tile*scale,tile*scale]` 検査と監査 JSON 拡張）, `tiling.py` / `infer.py`（scale 1/2・`input_key` 対応）
- 多フォント H3 評価: `tools/glyph_fidelity.py`（`manifest["fonts"]` 全フォントのテンプレート照合）
- 学習設定: `configs/pbi37-1x-textfirst.json`, `configs/pbi37-1x-auxmask.json`, `configs/pbi37-2x-textfirst.json`
- テスト: `tests/test_pbi37_textfirst.py`（2x 整合、損失勾配比率、ゼロ/全 1 マスク NaN 回避、明朝マニフェスト、煙テスト）
- Rust クレート・GUI コード: **変更なし**

## 3. 学習済みモデルと ONNX 監査結果

全 3 モデルとも `seed=37`, `steps=1800`, `batch=16`, `lr=0.002`, `weight_decay=0.0001`, `ink_weight=6.0`, `ink_dilate=1`, `ssim_weight=0.2`, `grad_weight=0.5`, `stroke_weight=0.15`, `protect_weight=1.5`, `ink_patch_prob=0.75`, `augment={prob:0.6, illumination_max:0.22, noise_sigma_max:12.0}` で学習（`1x-auxmask` のみ `aux_mask_head=true`, `aux_mask_weight=0.15`）。

| モデル名 | 設定 | パラメータ | 学習時間 | best val_loss (step 1800) | val_psnr (in->out) | val_ssim | val_stroke | val_grad | val_protect | val_aux_mask |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| `pbi37-1x-textfirst` | width 24, blocks [1,1,2], scale 1, patch 128 | 178,443 | 549.7 s | 0.5473 | 18.77 -> 23.11 dB | 0.8455 | 0.3005 | 0.3537 | 0.1172 | - |
| `pbi37-1x-auxmask` | width 24, blocks [1,1,2], scale 1, patch 128, aux | 178,468 | 534.3 s | 0.6088 | 18.77 -> 23.01 dB | 0.8036 | 0.3316 | 0.3558 | 0.1178 | 0.3129 |
| `pbi37-2x-textfirst` | width 20, blocks [1,1,2], scale 2, patch 64 | 139,379 | 267.5 s | 0.5805 | 18.13 -> 22.68 dB | 0.8734 | 0.2970 | 0.3969 | 0.1203 | - |

### ONNX ファイル（`/tmp/docres-pbi37/models/`、opset 17、静的形状）

GUI（`gui/dist/app.js:68`）は `tileSize: 256` 固定のため、`pbi37-2x-textfirst` の `ckpt_best.pt` から `--tile 256` 版（`pbi37-2x-textfirst-t256.onnx`）も追加書き出しし、リリース CLI での推論動作（`val-0003.png` 382 ms）を確認済み。

| ファイル名 | サイズ (B) | 入出力形状 | ノード数 | 演算子 | SHA-256 |
| --- | ---: | --- | ---: | --- | --- |
| `pbi37-1x-textfirst.onnx` | 721,876 | `[1,3,256,256]` -> `[1,3,256,256]` | 42 | Add, Clip, Conv, DepthToSpace, Relu | `9c2cf8f81a484d0c12eec2394504efb4d972536f9991876c081dd6f13697a3a0` |
| `pbi37-1x-auxmask.onnx` | 722,490 | `[1,3,256,256]` -> `[1,3,256,256]` | 45 | Add, Clip, Conv, DepthToSpace, Mul, Relu, Sigmoid | `7dbdd3377920ad61f79be0b316f52bda89254c9b94b5f849275a8061a2f7b693` |
| `pbi37-2x-textfirst.onnx` | 567,351 | `[1,3,128,128]` -> `[1,3,256,256]` | 47 | Add, Clip, Conv, DepthToSpace, Relu | `6c44881248c91dbca460b9b39bd9c61b0f7a51fa7716b49445bf9e7d0c133f3c` |
| `pbi37-2x-textfirst-t256.onnx` | 567,379 | `[1,3,256,256]` -> `[1,3,512,512]` | 47 | Add, Clip, Conv, DepthToSpace, Relu | `67c94bea0fe50dd03b1f6c5b6b8293df0363900ba0b9b9ffad9e9a7a87004c18` |

## 4. 自動安全ガード・性能計測結果（`val` 20 頁、`test` 封印維持）

### 4.1 A4 150 DPI CPU 速度・ピーク RSS（`docres-tract-harness`, 48 タイル）

| モデル | 入力 -> 出力 (H, W) | tile | load/opt (ms) | 初回合計 (ms) | warm 中央値 (ms/tile) | pre (ms) | post (ms) | peak RSS (KB) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `pbi37-1x-textfirst` | `1754x1240` -> `1754x1240` | 256 | 36.1 | 2376.0 | 49.08 | 13.0 | 72.2 | 221,328 |
| `pbi37-1x-auxmask` | `1754x1240` -> `1754x1240` | 256 | 16.9 | 2420.1 | 50.29 | 10.1 | 73.8 | 221,840 |
| `pbi37-2x-textfirst` | `877x620` -> `1754x1240` | 128 | 16.0 | 840.4 | 17.49 | 1.9 | 74.2 | 129,952 |

- 補助マスクヘッド（パターン③）の推論コスト増は **+2.5%**（`49.08 -> 50.29 ms/tile`）、初回合計 **+1.9%**（`2376.0 -> 2420.1 ms`）で RSS 増も約 `0.5 MB` に収まった。

### 4.2 リリース `doc-restoration` CLI 処理時間（`val` 20 頁合計 / 頁あたり）

| 方式 | 合計 (ms) | 1 頁あたり (ms) |
| --- | ---: | ---: |
| `classical-1x` | 3511.0 | 175.6 |
| `onnx-1x-tf` (text-first) | 13918.7 | 695.9 |
| `onnx-1x-fp` (full-page) | 12854.5 | 642.7 |
| `onnx-1x-aux-tf` (text-first) | 14174.1 | 708.7 |
| `bicubic-2x` | 389.6 | 19.5 |
| `classical-2x` | 1348.8 | 67.4 |
| `onnx-2x-tf` (text-first) | 6409.4 | 320.5 |
| `onnx-2x-fp` (full-page) | 6095.4 | 304.8 |

### 4.3 副次 OCR（`pdfukei 0.9.9` orono-tiny）・トポロジー・保護指標（macro 平均）

| 方式 | CER (macro) | CER `illum-noise` | CER `second-order-mid` | WER | ins/1000 | sub/1000 | counter | diacritic | lum d | hue d (deg) | sat d | PSNR (dB) | SSIM |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `identity` | 0.2072 | 0.0580 | 0.3563 | 0.5881 | 7.10 | 32.39 | 1.0000 | 0.5634 | 0.0493 | 12.38 | 0.0374 | 20.50 | 0.6329 |
| `bicubic-2x` | 0.1898 | 0.0521 | 0.3276 | 0.5065 | 7.10 | 36.41 | 0.9615 | 0.3601 | 0.0491 | 3.81 | 0.0198 | 20.23 | 0.8125 |
| `classical-1x` | 0.1991 | 0.1361 | 0.2621 | 0.7595 | 14.01 | 105.25 | 1.0000 | 0.4862 | 0.0838 | 17.08 | 0.0542 | 17.90 | 0.4460 |
| `classical-2x` | 0.1518 | 0.0840 | 0.2195 | 0.5625 | 24.58 | 70.49 | 1.0000 | 0.3977 | 0.0939 | 16.78 | 0.0610 | 18.54 | 0.7021 |
| `onnx-1x-tf` | 0.1410 | 0.0556 | 0.2264 | 0.5363 | 25.58 | 88.12 | 0.9615 | 0.7836 | 0.0274 | 13.95 | 0.0275 | 24.08 | 0.8524 |
| `onnx-1x-fp` | 0.1394 | 0.0604 | 0.2184 | 0.5363 | 21.62 | 91.04 | 0.9615 | 0.7836 | 0.0257 | 14.91 | 0.0270 | 24.79 | 0.9087 |
| `onnx-1x-aux-tf` | 0.1402 | 0.0746 | 0.2057 | 0.5482 | 24.50 | 77.81 | 0.9615 | 0.7901 | 0.0249 | 5.43 | 0.0233 | 24.04 | 0.8482 |
| `onnx-2x-tf` | 0.1324 | 0.0544 | 0.2103 | 0.4982 | 18.63 | 85.89 | 0.9615 | 0.5895 | 0.0341 | 10.33 | 0.0196 | 22.46 | 0.8764 |
| `onnx-2x-fp` | 0.1359 | 0.0592 | 0.2126 | 0.4827 | 23.90 | 89.35 | 0.9615 | 0.5895 | 0.0295 | 11.87 | 0.0213 | 23.95 | 0.9357 |

所見:
- OCR CER（副次指標）は全ニューラル候補が `identity`（`0.2072`）および `classical-1x`（`0.1991`）/ `classical-2x`（`0.1518`）を上回った（最良 `onnx-2x-tf`: `0.1324`）。
- 1x ニューラル候補は濁点保存（`diacritic`）を `0.5634 -> 0.7836〜0.7901` へ大きく改善し、輝度変化（`lum d`）も半分以下に抑えた。
- `onnx-1x-aux-tf`（パターン③）は `onnx-1x-tf` 比で `hue_delta_deg` を `13.95 -> 5.43 deg` へ大幅に下げつつ、`second-order-mid` CER（`0.2264 -> 0.2057`）と `diacritic`（`0.7836 -> 0.7901`）をわずかに改善した。

### 4.4 H3 字形忠実度（OCR 非依存・多フォントテンプレート照合 vs `degraded`）

対象セル数: `illum-noise` 716 セル / `second-order-mid` 741 セル。

| 方式 | 正解率 | `illum-noise` 反転 (/1000) | `second-order-mid` 反転 (/1000) | fixed | regressed | 主な退行（回帰内訳） |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| `clean` | 1.0000 | 0.0 | 0.0 | 17 | 0 | なし |
| `degraded` | 0.9883 | 0.0 | 0.0 | 0 | 0 | 基準 |
| `classical-1x` | 0.9938 | 0.0 | 0.0 | 8 | 0 | なし |
| `classical-2x` | 0.9911 | 1.4 | 4.0 | 8 | 4 | `。->、 x2, :->. x1, 行->日 x1` |
| `bicubic-2x` | 0.9856 | 0.0 | 8.1 | 2 | 6 | `塞->章 x1, 読->験 x1, 。->、 x1, 図->書 x1, 版->験 x1, だ->た x1` |
| `onnx-1x-aux-tf` | 0.9897 | 0.0 | 10.8 | 10 | 8 | `。->、 x7, で->て x1` |
| `onnx-1x-tf` | 0.9890 | 0.0 | 12.1 | 10 | 9 | `。->、 x5, 版->価 x1, 行->日 x1, で->て x1, 図->固 x1` |
| `onnx-1x-fp` | 0.9890 | 0.0 | 12.1 | 10 | 9 | `。->、 x5, 版->価 x1, 行->日 x1, で->て x1, 図->固 x1` |
| `onnx-2x-tf` | 0.9883 | 0.0 | 13.5 | 10 | 10 | `。->、 x5, 行->日 x1, で->て x1, 」->) x1, 線->確 x1, だ->た x1` |
| `onnx-2x-fp` | 0.9883 | 0.0 | 13.5 | 10 | 10 | `。->、 x5, 行->日 x1, で->て x1, 」->) x1, 線->確 x1, だ->た x1` |

## 5. 合成比較ストリップ目視確認と正直な課題

確認対象（`/tmp/docres-pbi37/visual-compare/`）:
- `val-0003`（`biz-udpmincho-regular`, `mixed-ruby`, `second-order-mid`, `640x960`）1x / 2x
- `val-0005`（`biz-udpmincho-regular`, `h-body`, `second-order-mid`, `640x960`）1x
- `val-0008`（`biz-udpgothic-regular`, `mixed-ruby`, `illum-noise`, `illumination=0.3354`, `noise_sigma=13.2043`, `640x960`）1x

### 強み
- ニューラル 1x・2x ともに、薄くぼやけた明朝・ゴシック文字を **印刷物調の引き締まった黒と澄んだ白紙** へ復元できた。
- `val-0003` 2x（`onnx-2x-tf`）は小文字ルビまでくっきり再現され、`classical` のような粒状ノイズ増幅・写真領域の荒れが抑えられた。
- `val-0005` では `classical` が紙地と写真へ砂嵐状のノイズを乗せるのに対し、ニューラル 1x は紙地・写真ともに滑らかに保った。

### 正直な課題（2 点・改善余地）
1. **句点 `。` の中抜き潰れ（H3 `。->、` 回帰）**: `second-order-mid` において `onnx-1x-aux-tf` で 7 件、`onnx-1x-tf` / `onnx-2x-tf` で 5 件、`。` が `、` と誤照合された（`classical-1x` は 0 件）。低解像度で句点内部が黒く埋まりやすく、画の詰まった漢字でも一部で線幅が太めになる傾向がある。
2. **強い照明ムラ + 高ノイズ境界のムラ・ハロー**: `val-0008`（`illumination=0.3354`, `noise_sigma=13.2043`）は学習時 augment 上限（`illumination_max=0.22`, `noise_sigma_max=12.0`）を超えており、頁端・見出し・写真枠周辺に暖色/暗色のムラとハローが見えた。`onnx-1x-aux-tf` の方が紙地は均一で、`hue_delta_deg` も `5.43 deg`（`onnx-1x-tf` `13.95 deg`）と小さかった。

## 6. オーナー実スキャン目視チェックリストと実行手順

PBI-25（公開モデル配布）の go / no-go を判断するため、ローカルの `dist/doc-restoration.app` またはリリース CLI で実スキャン（例: `eval-local/` や手元の入試問題 PDF。リポジトリへは絶対コミットしないこと）を確認する。

### 確認用ローカル ONNX パス
- 1x パターン②（`tileSize=256`）: `/tmp/docres-pbi37/models/pbi37-1x-textfirst.onnx`
- 1x パターン③（`tileSize=256`・推奨比較対象）: `/tmp/docres-pbi37/models/pbi37-1x-auxmask.onnx`
- 2x GUI 用（`tileSize=256`）: `/tmp/docres-pbi37/models/pbi37-2x-textfirst-t256.onnx`
- 2x CLI 高速版（`tileSize=128`）: `/tmp/docres-pbi37/models/pbi37-2x-textfirst.onnx`

### 実行コマンド例（CLI）
```sh
CLI=/Users/yaar/.cache/cargo-target/release/doc-restoration

# 1x パターン③（text-first）
"$CLI" restore <input.pdf> -o /tmp/docres-pbi37/owner-1x-aux.pdf \
  --method onnx --scale 1x --region text-first --tile-size 256 \
  --model /tmp/docres-pbi37/models/pbi37-1x-auxmask.onnx \
  --model-sha256 7dbdd3377920ad61f79be0b316f52bda89254c9b94b5f849275a8061a2f7b693

# 2x（tile 128、text-first）
"$CLI" restore <input.pdf> -o /tmp/docres-pbi37/owner-2x.pdf \
  --method onnx --scale 2x --region text-first --tile-size 128 \
  --model /tmp/docres-pbi37/models/pbi37-2x-textfirst.onnx \
  --model-sha256 6c44881248c91dbca460b9b39bd9c61b0f7a51fa7716b49445bf9e7d0c133f3c

# 原本 vs 古典（比較用ストリップ）
"$CLI" compare <input.pdf> -o /tmp/docres-pbi37/owner-compare \
  --methods original,classical --scale 2x --region text-first
```

### GUI 確認手順（`dist/doc-restoration.app`）
1. 比較 A に「原本」または「古典（標準）」、比較 B に「ONNX」を選び、上記 3 ファイル（`pbi37-1x-textfirst.onnx`, `pbi37-1x-auxmask.onnx`, `pbi37-2x-textfirst-t256.onnx`）を順に指定する（GUI 既定 `tileSize=256` と一致）。
2. `文字優先` と `全頁一様`、`分割` と `並列`、`100%` / `200%` / `400%` を切り替えて以下のチェック項目を判定する。

| チェック項目 | 確認観点 | 判定欄 |
| --- | --- | --- |
| 輪郭のキレ・黒の締まり | 印刷物のようにくっきり濃く見えるか | 未判定 |
| 句点・細画・濁点・ルビ・数式 | `。` の中抜き潰れや画潰れ、誤読を誘う崩れがないか | 未判定 |
| 紙地・余白・照明ムラ | 頁端や見出し周囲にムラ・ハローが出ていないか | 未判定 |
| 写真・図版・網掛けの保護 | `text-first` で不自然な破綻や色転びがないか | 未判定 |
| 誤字・捏造のなさ | 原本にない線や別字への変化がないか | 未判定 |

## 7. 次アクション判断案（PBI-25 着手可否）

- 現状の PBI-25 判定: **HOLD（オーナー実スキャン目視 go 待ち）**
- もし実スキャン目視で `。->、` の潰れまたは強い照明ムラ境界のハローが気になる場合は、PBI-25 前に **PBI-37b（改善ラウンド）** として次を実施する:
  1. 学習 `augment` の `illumination_max`（`0.22 -> 0.40`）と `noise_sigma_max`（`12.0 -> 18.0`）を拡張し、強照明ムラ耐性を確保する。
  2. 句点 `。` や小文字中抜きを保持する局所重み・細線損失を追加し、H3 回帰件数を低減する。
- 実スキャン目視で許容範囲であれば、`pbi37-1x-auxmask` と `pbi37-2x-textfirst` を公式候補として PBI-25（モデルマニフェスト・crates.io 公開仕上げ）へ進む。

## 8. PBI-37b 改善ラウンド結果（2026-12-23）

PBI-37 の 2 点の課題（句点 `。` の中抜き潰れ、強照明ムラ + 高ノイズ境界のムラ・ハロー）を解消するため、PBI-37b を実施した。成果物は `/tmp/docres-pbi37b/` に隔離保管し、既存 `/tmp/docres-pbi37/` と `test` 分割の封印は維持した。

### 8.1 特定した根本原因と修正内容

1. **写真内画素のインク誤ラベリング解消（`docres/data.py`）**: 従来の `ink = luminance < 0.5` では写真領域の約 80%（`val-0003` で 50,936 px / `83.4%`）が `ink` に混入していたため、`ink = (luminance < 0.5) & (~protection)` へ修正。結果として `val_aux_mask` が `0.3129 -> 0.0830` まで低下した。
2. **残差分離型補助マスクヘッド（`docres/model.py`）**: パターン③へ `aux_residual_split` を追加し、`self.tail`（紙地・照明ムラ・ノイズの滑らかな補正）と `sigmoid(mask_logits) * self.text_tail`（文字部シャープ化）に分離した。パラメータ増は `+676`（`178,443 -> 179,119`）。
3. **強照明ムラ・色転び対策（`docres/train.py`）**: 任意切り出し `subwindow_ramp`（`illumination_max=0.42`, `noise_sigma_max=22.0`, 25% で 2D 影・25% でグレースケールノイズ）、保護領域色ズレ損失 `protect_chroma_weight=2.0`、保護領域重み付き補助マスク BCE を追加した。
4. **完全閉領域の穴マスク + `.mean()` スケール損失（`docres/data.py`, `docres/train.py`）**:
   - *v1 試作の教訓*: 最初はモルフォロジカル閉処理 `closing_r2` と `/ cm.sum()` 正規化（`counter_weight=2.5`, `counter_overdark_scale=2.0`, `counter_patch_prob=0.25`, `stroke_weight=0.06`）を試したところ、`val-0008` は大幅に改善した一方、濁点・半濁点の開いた隙間まで白化してしまい、線幅が薄く白抜けして H3 が `0.9739〜0.9760`（回帰 27〜31 件）、OCR CER が `0.1664〜0.1830` へ悪化した。
   - *v2 本学習の修正*: Pillow `ImageDraw.floodfill`（4 連結）による `compute_enclosed_holes` に置換し、`。` の完全閉領域（13/13 px）のみ捕捉し `が=0, だ=0, 行=0` を維持した。さらに `.mean()` スケールへ戻し、`stroke_weight=0.15` を復帰した（1x は薄壁保護のため `counter_weight=2.0`, `counter_overdark_scale=0.5`、2x は `counter_weight=4.0`, `counter_overdark_scale=1.0`）。

### 8.2 PBI-37b 学習済みモデルと ONNX（`/tmp/docres-pbi37b/models/`、opset 17）

全 3 モデルとも `seed=37`, `steps=2400`, `batch=16`, `lr=0.002`, `ink_weight=6.0`, `ink_dilate=1`, `ssim_weight=0.2`, `grad_weight=0.5`, `stroke_weight=0.15`, `protect_weight=1.5`, `protect_chroma_weight=2.0`, `ink_patch_prob=0.65`, `augment={prob:0.70, illumination_max:0.42, noise_sigma_max:22.0, subwindow_ramp:true, gray_noise_prob:0.25}`。

| モデル名 | 設定要点 | パラメータ | 学習時間 | best step / val_loss | val_psnr (in->out) | val_ssim | val_stroke | val_aux_mask |
| --- | --- | ---: | ---: | --- | --- | ---: | ---: | ---: |
| `pbi37b-1x-textfirst` | width 24, scale 1, patch 128, counter 2.0/0.5 | 178,443 | 715.0 s | 2200 / 0.6493 | 18.28 -> 22.54 dB | 0.9085 | 0.2613 | - |
| `pbi37b-1x-auxmask` | width 24, scale 1, patch 128, aux+split, counter 2.0/0.5 | 179,119 | 745.9 s | 2400 / 0.7646 | 18.28 -> 22.27 dB | 0.9460 | 0.2423 | 0.0830 |
| `pbi37b-2x-textfirst` | width 20, scale 2, patch 64, counter 4.0/1.0 | 139,379 | 373.8 s | 2400 / 0.7382 | 17.30 -> 21.68 dB | 0.9199 | 0.2809 | - |

注: `ink` から保護領域を除外したため、`fixed_val_patches`（`input_psnr`）と損失項目が PBI-37 とは異なる。

| ファイル名 | サイズ (B) | 入出力形状 | ノード数 | 演算子 | SHA-256 |
| --- | ---: | --- | ---: | --- | --- |
| `pbi37b-1x-textfirst.onnx` | 721,876 | `[1,3,256,256]` -> `[1,3,256,256]` | 42 | Add, Clip, Conv, DepthToSpace, Relu | `47e08711745e52360a12bd554dc7bb4607d79602ae7ef3d21022724919acb451` |
| `pbi37b-1x-auxmask.onnx` | 725,538 | `[1,3,256,256]` -> `[1,3,256,256]` | 47 | Add, Clip, Conv, DepthToSpace, Mul, Relu, Sigmoid | `34e2900a5086ee3cbf9bd47aaf55233363b1857fe5820c80c3409ff276635eba` |
| `pbi37b-2x-textfirst.onnx` | 567,351 | `[1,3,128,128]` -> `[1,3,256,256]` | 47 | Add, Clip, Conv, DepthToSpace, Relu | `6ebe781bb7675dd9e4edd38ba54f8ccabddd95df006ff432c92f74d44b816a08` |
| `pbi37b-2x-textfirst-t256.onnx` | 567,379 | `[1,3,256,256]` -> `[1,3,512,512]` | 47 | Add, Clip, Conv, DepthToSpace, Relu | `ba5e0758171a9db99b3a96e3c4f101b736a07f17a7ac58117ed03e1188a94ed8` |

`pbi37b-2x-textfirst-t256.onnx`（GUI `tileSize=256` 用）はリリース CLI の `val-0003.png`（`--scale 2x --tile-size 256`）で推論確認済み（`372.5 ms`）。

### 8.3 A4 150 DPI CPU 速度・RSS と CLI 処理時間（PBI-37 vs PBI-37b）

| モデル | PBI-37 初回 / warm / RSS | PBI-37b 初回 / warm / RSS | load/opt (ms) | CLI 1 頁平均 (ms) |
| --- | --- | --- | ---: | --- |
| `1x-textfirst` | 2376.0 ms / 49.08 ms/t / 221,328 KB | 2385.5 ms / 52.87 ms/t / 221,312 KB | 53.8 | tf `696.0` / fp `642.5` |
| `1x-auxmask` | 2420.1 ms / 50.29 ms/t / 221,840 KB | 2668.7 ms / 55.35 ms/t / 222,016 KB | 17.2 | tf `766.9` / fp `716.9` |
| `2x-textfirst` (t=128) | 840.4 ms / 17.49 ms/t / 129,952 KB | 857.3 ms / 17.90 ms/t / 129,920 KB | 15.9 | tf `320.3` / fp `303.0` |

### 8.4 副次 OCR（`pdfukei 0.9.9`）・保護指標・H3 比較（PBI-37 -> PBI-37b、`val` 20 頁）

| 方式 | CER (macro) | CER `illum-noise` | CER `second-order-mid` | WER | counter | diacritic | lum d | hue d (deg) | sat d | PSNR (dB) | SSIM |
| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `onnx-1x-aux-fp` (37b) | **0.1306** | 0.0497 | 0.2115 | 0.5149 | 0.9615 | **0.8095** | 0.0360 | 4.47 | 0.0143 | 25.75 | **0.9480** |
| `onnx-1x-aux-tf` (37 -> 37b) | 0.1402 -> **0.1306** | 0.0746 -> 0.0521 | 0.2057 -> 0.2092 | 0.4911 | 0.9615 | 0.7901 -> **0.8095** | 0.0340 | 5.43 -> **2.64** | 0.0122 | 24.04 -> 25.24 | 0.8482 -> 0.8910 |
| `onnx-1x-fp` (37 -> 37b) | 0.1394 -> 0.1369 | 0.0604 -> **0.0485** | 0.2184 -> 0.2253 | 0.5119 | 0.8846 | 0.7627 | **0.0181** | 14.91 -> 8.80 | 0.0285 | 24.79 -> **26.24** | 0.9091 |
| `onnx-1x-tf` (37 -> 37b) | 0.1410 -> 0.1375 | 0.0556 -> **0.0485** | 0.2264 -> 0.2264 | **0.4804** | 0.8846 | 0.7651 | 0.0195 | 13.95 -> 4.55 | 0.0202 | 24.08 -> 25.59 | 0.8607 |
| `onnx-2x-fp` (37 -> 37b) | 0.1359 -> 0.1352 | 0.0592 -> 0.0521 | 0.2126 -> 0.2184 | 0.5214 | 0.8462 | 0.5895 -> 0.6421 | 0.0203 | 11.87 -> 7.82 | 0.0237 | 23.95 -> 25.50 | 0.9315 |
| `onnx-2x-tf` (37 -> 37b) | 0.1324 -> 0.1393 | 0.0544 -> 0.0580 | 0.2103 -> 0.2207 | 0.5274 | 0.8462 | 0.5895 -> 0.6421 | 0.0300 | 10.33 -> 6.30 | 0.0209 | 22.46 -> 23.07 | 0.8725 |

#### H3 字形忠実度（多フォントテンプレート照合 vs `degraded`）

| 方式 | PBI-37 正解率 (reg) | PBI-37b 正解率 (reg) | `mid` 反転 (/1000) | fixed | PBI-37b 主な退行内訳 |
| --- | --- | --- | ---: | ---: | --- |
| `onnx-1x-tf` / `-fp` | 0.9890 (9) | **0.9904 (7)** | 9.4 | 10 | `。->、 x4, 行->日 x1, で->て x1, 」->1 x1` |
| `onnx-1x-aux-tf` / `-fp` | 0.9897 (8) | 0.9890 (9) | 12.1 | 10 | `。->、 x6, 版->価 x1, 行->日 x1, で->て x1` |
| `onnx-2x-tf` / `-fp` | 0.9883 (10) | **0.9911 (6)** | **8.1** | 10 | `。->、 x5, 行->日 x1` |

#### `illum-noise` 左余白紙地 `L-pap` / 保護領域 `prot` MAE 比較（強照明ムラ上位 3 頁）

| 頁 (`il`, `ns`) | PBI-37 `1x-fp` / `1x-aux-tf` / `2x-fp` | PBI-37b `1x-fp` / `1x-aux-fp` / `1x-aux-tf` / `2x-fp` |
| --- | --- | --- |
| `val-0004` (`0.32`, `13.13`) | `0.196/0.088` / `0.153/0.076` / `0.194/0.093` | **`0.020/0.023`** / **`0.022/0.031`** / **`0.022/0.031`** / **`0.020/0.033`** |
| `val-0008` (`0.34`, `13.20`) | `0.218/0.070` / `0.186/0.083` / `0.205/0.078` | **`0.022/0.058`** / **`0.024/0.045`** / **`0.024/0.071`** / **`0.022/0.060`** |
| `val-0012` (`0.32`, `18.13`) | `0.177/0.100` / `0.181/0.119` / `0.154/0.103` | **`0.023/0.051`** / **`0.023/0.087`** / **`0.023/0.087`** / **`0.024/0.055`** |

注: `text-first` モードは Rust の文字領域マスクで非文字の暗い背景をそのまま保持するため、強い照明ムラ頁（`val-0004/0008/0018`）の左余白では `onnx-2x-tf` や `val-0018` の `1x-tf/aux-tf` が `L-pap=0.187〜0.244` を保持する。**紙地ムラごと白く均一化したいスキャンでは `full-page` モード（`aux_residual_split` 付き `pbi37b-1x-auxmask` 推奨）が有効**。

### 8.5 合成目視確認所見と残課題

確認画像（`/tmp/docres-pbi37b/restored/onnx-1x-{aux-fp,fp}/val-0008.png` および `/tmp/docres-pbi37b/visual-compare/{val-0003/1x,val-0005/1x,val-0008/1x-fp}/page-0001-compare.png`）:
- **`val-0008`（強照明ムラ + 高ノイズ）**: `pbi37b-1x-auxmask`（`full-page`）は左右端までムラ・ハローゼロの均一な白紙になり、文字・ルビはくっきり黒、写真内部も滑らかで破綻なし。`pbi37b-1x-textfirst` は左端にごく薄い雲状ムラが残った。
- **`val-0005`（強劣化明朝）**: `pbi37b-1x-textfirst` は背景に薄い雲状ノイズがわずかに残った一方、**`pbi37b-1x-auxmask` は紙地が完全に澄んだ白で、文字のコントラストと均一性が一段上**。
- **`val-0003`（明朝 `mixed-ruby`）**: 1x・2x ともに白抜けゼロ、小文字ルビまでくっきり印刷物調、写真も滑らか。
- **正直な残課題**: `second-order-mid` における低解像度 `。` の H3 `。->、`（`1x-tf`: `5->4`, `1x-aux`: `7->6`, `2x`: `5->5`）は完全ゼロにはなっていない（`val-0005` では目視・相関ともに中抜きが回復したが、12.5〜25 px セルの強異方性ぼけでは物理的に穴が 1〜2 px のため一部残存）。

### 8.6 オーナー実スキャン目視確認用モデル（PBI-37b 推奨セット）

- **第一推奨 1x（`aux_residual_split`、`tileSize=256`、`full-page` も推奨比較）**: `/tmp/docres-pbi37b/models/pbi37b-1x-auxmask.onnx`
- 1x パターン②（`tileSize=256`）: `/tmp/docres-pbi37b/models/pbi37b-1x-textfirst.onnx`
- 2x GUI 用（`tileSize=256`）: `/tmp/docres-pbi37b/models/pbi37b-2x-textfirst-t256.onnx`
- 2x CLI 高速版（`tileSize=128`）: `/tmp/docres-pbi37b/models/pbi37b-2x-textfirst.onnx`
- **PBI-25 判定**: 引き続き **HOLD（オーナー実スキャン目視 go 待ち）**。

## 9. PBI-37c 網掛け保護・無彩色色転び対策ラウンド結果（2026-12-23）

ローカルの実スキャン 1 頁（無彩色 A3 見開き・細画ルビ・濃網掛け地図および白抜き記号を含む。ファイル名・内容・画像は非記録）で PBI-37b を目視確認した結果、本文テキスト（特に 2x）は非常に高品質だった一方、次の 3 点の課題を検出したため PBI-37c を実施した。

- 検出課題（PBI-37b 時点）:
  1. 文字優先マスクが無彩色の高密度網掛けを文字と誤判定し、古典 2x で濃網掛けが黒潰れして白抜き記号が消失
  2. 合成データに無彩色網掛けが無く、ニューラル 1x/2x の網掛け上に擬似文字状のテクスチャが出現
  3. モノクロ黒文字・網掛けに赤褐色〜紫の色転びが発生（特に `1x-aux`）

### 9.1 修正内容

- **Rust `crates/doc-restoration/src/mask.rs`**: `estimate_halftone_guard` を追加（`dilate_max_f32` r=6/r=28 と 15x15 `box_blur_f32` 密度 >= 0.72、4 連結面積 >= 500 の濃網掛け・塗り面・写真を除外）。文字・見出し・表枠線は維持。
- **Rust `crates/doc-restoration/src/restorer.rs`**: ONNX 出力に `clamp_invented_chroma` を追加（5x5 局所彩度の低いモノクロ領域で RGB 残差を輝度のみへクランプ、赤字・写真色は保持）。
- **Python `research/doc-restoration/docres/train.py`**: 4 種の無彩色網掛け・細線・白抜き円を合成する `halftone_augment`（`prob=0.22`）と全画素色一貫性損失 `chroma_weight=1.5` を追加。
- **設定**: `configs/pbi37c-1x-auxmask.json`, `configs/pbi37c-2x-textfirst.json`（ともに `steps=2400`, `counter_weight=2.0`, `counter_overdark_scale=0.5`, `stroke_weight=0.15`, `chroma_weight=1.5`, `halftone_augment.prob=0.22`, `subwindow_ramp=true`）。

### 9.2 PBI-37c モデルと ONNX（`/tmp/docres-pbi37c/models/`、opset 17）

| ファイル名 | サイズ (B) | パラメータ | 学習時間 | best step / val_loss | val_psnr (in->out) | val_ssim | val_chroma | 入出力形状 | SHA-256 |
| --- | ---: | ---: | ---: | --- | --- | ---: | ---: | --- | --- |
| `pbi37c-1x-auxmask.onnx` | 725,538 | 179,119 | 769.1 s | 2200 / 0.7665 | 18.28 -> 22.68 dB | 0.9214 | 0.0166 | `[1,3,256,256]` -> `[1,3,256,256]` | `dad50eb51f14df1abb795850140b6a7fddeffc5e716d44366444c398fc56995e` |
| `pbi37c-2x-textfirst.onnx` | 567,351 | 139,379 | 366.2 s | 2000 / 0.8109 | 17.30 -> 21.09 dB | 0.8996 | 0.0162 | `[1,3,128,128]` -> `[1,3,256,256]` | `65cd0e2a8b2a9dcf2b853e21c089ce4304ea7fd6e5568fe0fd7cbb9a043401f3` |
| `pbi37c-2x-textfirst-t256.onnx` | 567,379 | 139,379 | (同上) | 2000 / 0.8109 | (同上) | (同上) | (同上) | `[1,3,256,256]` -> `[1,3,512,512]` | `8fb59ef0aea9ee87bfa1d8ffea1b00acfd18a04bc9e943ef6b512d810aede45d` |

- A4 150 DPI CPU 速度 / RSS（48 タイル）:
  - `pbi37c-1x-auxmask`: load `57.7 ms`, 初回 `2975.4 ms`, warm `62.37 ms/tile`, peak RSS `223,664 KB`（網掛け保護・色クランプ前後の CLI 1 頁平均は tf `853.7 ms` / fp `789.1 ms`）
  - `pbi37c-2x-textfirst` (t=128): load `15.9 ms`, 初回 `850.2 ms`, warm `17.55 ms/tile`, peak RSS `129,936 KB`（CLI 1 頁平均は tf `353.5 ms` / fp `317.7 ms`）
  - `pbi37c-2x-textfirst-t256.onnx` リリース CLI 確認（`val-0003.png`, `--scale 2x --tile-size 256`）: `384.7 ms`

### 9.3 合成 `val` 20 頁評価（副次 OCR `pdfukei 0.9.9`・保護指標・H3、`test` 封印維持）

| 方式 | CER (macro) | CER `illum` / `mid` | WER | counter | diacritic | lum d | hue d (deg) | sat d | PSNR (dB) | SSIM | H3 正解率 (reg) |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `classical-1x` (37c) | 0.2049 | 0.1432 / 0.2667 | 0.7524 | 1.0000 | 0.4862 | 0.0699 | 13.18 | 0.0452 | 18.25 | 0.4622 | 0.9938 (0) |
| `classical-2x` (37c) | 0.1530 | 0.0923 / 0.2138 | 0.5804 | 1.0000 | 0.3977 | 0.0581 | **4.68** | 0.0278 | 19.29 | 0.7279 | 0.9911 (4) |
| `onnx-1x-aux-fp` (37c) | 0.1486 | 0.0592 / 0.2379 | 0.5232 | 0.8846 | **0.8291** | 0.0329 | 5.55 | 0.0255 | **26.03** | 0.9088 | 0.9897 (8) |
| `onnx-1x-aux-tf` (37c) | 0.1526 | 0.0639 / 0.2414 | 0.5345 | 0.8846 | **0.8291** | 0.0341 | 2.42 | 0.0180 | 25.37 | 0.8657 | 0.9897 (8) |
| `onnx-2x-fp` (37c) | **0.1307** | 0.0568 / **0.2046** | 0.5274 | 0.8846 | 0.6077 | **0.0227** | 9.15 | **0.0134** | 24.84 | 0.8948 | 0.9897 (8) |
| `onnx-2x-tf` (37c) | 0.1365 | 0.0580 / 0.2149 | 0.5345 | 0.8846 | 0.6077 | 0.0345 | **1.46** | 0.0143 | 22.63 | 0.8630 | 0.9897 (8) |

- H3 退行内訳: `onnx-1x-aux` は `。->、 x6, 行->日 x1, で->て x1`、`onnx-2x` は `。->、 x6, 行->日 x1, 部->田 x1`（`mid` 反転率 `10.8 / 1000`）。
- 網掛け保護の副次効果で `classical-2x` の `hue_delta_deg` も `16.78 -> 4.68 deg` へ大きく改善。
- 強照明ムラ `L-pap` MAE は `val-0004` / `val-0008` / `val-0012` で `1x-aux-fp`: `0.0223` / `0.0239` / `0.0230`、`2x-fp`: `0.0233` / `0.0281` / `0.0255` を維持。
- 正直なトレードオフ: `onnx-1x-aux` は `halftone_augment` と `chroma_weight` 併用により OCR CER が `0.1306 -> 0.1486`（fp）/ `0.1526`（tf）へわずかに動いた一方、`diacritic` は過去最良（`0.8291`）、`PSNR` も `26.03 dB`、H3 も `0.9897`（8 件）へ改善し、`onnx-2x-fp` は CER **`0.1307`**（過去最良 2x）、`onnx-2x-tf` は `hue_delta_deg` **`1.46 deg`**（過去最良）を達成した。

### 9.4 実スキャン（匿名化・1 頁）および合成データの目視確認結果

- **色転び完全解消**: モノクロ本文・網掛けの赤褐色〜紫の色転びが `1x-aux`・`2x` ともに完全に消え、漆黒の印刷物調になった。
- **網掛け保護（文字優先）**: 古典 2x の黒潰れが解消され、`PBI-37c 1x-aux`・`2x` とも濃網掛けと白抜き記号を原本どおり無傷で保護した（枠線や見出し・本文のみシャープ化）。
- **全頁一様モードでも擬似文字消失**: `1x-aux (全頁一様)`・`2x (全頁一様)` のいずれでも幽霊文字・色転びが完全に消え、白黒網掛けと白抜き記号の輪郭が鮮明に保たれた。
- **本文・ルビ・句点**: `PBI-37c 2x` は滑らかなくっきり文字・`。` の中抜き・極小ルビ・下線とも極めて明瞭。合成 `val-0008`（強照明ムラ）もムラ・ハローなしの均一な白紙を維持。

### 9.5 オーナー最終判定用ローカル資産（`/tmp/docres-pbi37c/`）

- 推奨 2x CLI 高速版（`tileSize=128`）: `/tmp/docres-pbi37c/models/pbi37c-2x-textfirst.onnx`
- 推奨 2x GUI 用（`tileSize=256`）: `/tmp/docres-pbi37c/models/pbi37c-2x-textfirst-t256.onnx`
- 推奨 1x GUI/CLI 用（`tileSize=256`）: `/tmp/docres-pbi37c/models/pbi37c-1x-auxmask.onnx`
- **PBI-25 判定**: 引き続き **HOLD（オーナーの比較画像最終確認・go 待ち）**。

## 10. オーナー実スキャン目視最終判定（`go`）と封印解除 `test` 評価（2026-12-24）

### 10.1 オーナー目視判定結果（匿名化記録）

ローカル実スキャン比較シート（1 頁・ファイル名および内容非記録）をオーナーが確認し、PBI-37c モデル 3 本を **`go`** 承認した。

| チェック項目 | 確認観点 | 判定 |
| --- | --- | --- |
| 輪郭のキレ・黒の締まり | 印刷物のようにくっきり濃く見えるか | **go** |
| 句点・細画・濁点・ルビ・数式 | `。` の中抜き潰れや画潰れ、誤読を誘う崩れがないか | **go** |
| 紙地・余白・照明ムラ | 頁端や見出し周囲にムラ・ハローが出ていないか | **go** |
| 写真・図版・網掛けの保護 | `text-first` で不自然な破綻や色転びがないか（`full-page` でも擬似文字なし） | **go** |
| 誤字・捏造のなさ | 原本にない線や別字への変化がないか | **go** |

### 10.2 1 回限り封印解除 `test` 評価（`--unseal-test`）要約

凍結済み PBI-37c モデルを `/tmp/docres-pbi37/dataset` の封印済み `test` 20 頁（`jpeg-rotate` 10 頁 + `second-order-full` 10 頁）で 1 回限り評価した。詳細表・A4 150 DPI ベンチは [`docs/eval/2026-12-24-v0.1.0-eval-and-bench.md`](../docs/eval/2026-12-24-v0.1.0-eval-and-bench.md) に記録。

- `jpeg-rotate`（10 頁）: 全 4 ニューラル構成で H3 正解率 `1.0000`（退行 0 件、`classical-2x` は 2 件）。`onnx-1x-aux-fp` は CER `0.0756`（`identity` `0.0767`）、`onnx-1x-aux-tf` は `diacritic` `0.9910` / `hue_delta` `1.11 deg` / `SSIM` `0.9914`。
- `second-order-full`（10 頁、極端二重劣化・`identity` CER `0.7827`）: macro CER は全ニューラル構成で `identity`（`0.4297`）より改善（`0.3935～0.4075`）、macro `counter` は `0.8250～0.8500`（`identity` `0.7000`）、macro `diacritic` は `0.5381～0.7214`（`identity` `0.5046`）。一方、極端劣化での H3 反転は `1x-aux` `63～64` 件 / `2x` `50～51` 件（修正 `48～50` 件、主な退行 `。->、`）であり、公開ドキュメントの制限事項として明示した。

### 10.3 最終ステータスと PBI-25 着手可否

- **PBI-37 判定**: **DONE（オーナー実スキャン目視 `go` 承認）**
- **PBI-25 判定**: **GO（PBI-37c の 3 モデルを v0.1.0 公式候補として公開準備完了）**
