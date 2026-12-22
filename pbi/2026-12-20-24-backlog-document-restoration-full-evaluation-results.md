# PBI-24 結果メモ: test split 本評価（封印解除）

## 結論

製品候補 `w24aug`（`configs/cap-w24-aug.json`、幅 24、勾配損失なし、seed 0）は **不採用** とする。固定済みの評価条件どおり、test の 2 ファミリ（jpeg-rotate、second-order-full）と 2 OCR（orono-tiny、pp-ocrv6 medium）で判定した結果、以下が未達だった。

- CER の改善: orono-tiny の macro CER は PBI-15 の `enhance-0.8` より改善した（0.2851 対 0.3447、対差 95% 区間 -0.0847 から -0.0364）が、jpeg-rotate では悪化した（0.0747 対 0.0719）。pp-ocrv6 では macro CER の改善が有意でなく（0.2940 対 0.2958、区間 -0.0153 から +0.0111）、second-order-full は悪化した（0.5070 対 0.4914）。2 OCR 両方・2 ファミリ両方での CER 改善は満たさない。
- 事前定義ゲート（ハルシネーション率が PBI-15 比で非劣化）: 2 OCR x 2 ファミリの 4 条件中、通過は pp-ocrv6 の jpeg-rotate のみ（51.9 対 70.1 per 1000）。残り 3 条件は未達。orono-tiny の second-order-full は 128.6 対 44.5、pp-ocrv6 の second-order-full は 100.5 対 99.6、orono-tiny の jpeg-rotate は 51.3 対 50.4。
- 補助ゲート H1 から H3: H3 の字形反転率が second-order-full で 29.66 per 1000（上限 5）と未達。pp-ocrv6 の second-order-full では H1（悪化率 49.9 対 上限 26.4）と H2（回復 37.3 対 悪化 49.9）も未達。jpeg-rotate は H1 から H3 を両 OCR で満たした（H3 は劣化画像のテンプレート精度が 1.0 で反転を検出できない側面がある）。
- 速度: 満たす。test 解像度 620x877 でのモデル推論は平均 0.615 秒/頁（3 seed とも 0.615 秒前後）。A4 150 DPI の同構成の実測 2.47 秒/頁（PBI-30）も 3 秒以内。
- 保護指標: 参考として、macro の色相差は w24aug 5.12 度で identity 2.71 度より悪化し、ダクテン等保持率は jpeg-rotate で 0.8001 対 identity 0.9550 と悪化した。輝度差と彩度差は identity とほぼ同等、カウンタ保持率は second-order-full で改善した。

seed 1 と seed 2 も同じ傾向で、3 seed とも second-order-full の H3 未達と pp-ocrv6 の H1/H2 未達だった。単一 seed の偶然ではなく、この候補と評価条件の組み合わせで再現する失敗である。事前定義ゲート未達のまま補助ゲートで採用する条件にも当たらないため、採用の判断は行わない。

## 環境

- マシン: Apple Silicon、macOS 27.2.1 arm64。メモリ 16 GB。評価中の他プロセスによる負荷はあったが、実測速度は想定内だった。
- データ生成・評価: Python 3.12.11、NumPy 2.3.1、Pillow 11.3.0、FreeType 2.13.3（`uv run --no-project --python 3.12 --with pillow --with numpy`）。
- 学習・ONNX 変換: `/tmp/docres-train-venv/bin/python`、torch 2.15.0、onnx 1.23.2、NumPy 2.5.5（export のみ。生成・評価の NumPy とは別環境）。
- 推論: `tract-onnx 0.23.11` の独立ハーネス `/tmp/docres-target/release/docres-tract-harness`。
- 評価 OCR: `pdfukei 0.9.9`。orono-tiny は model `tiny`（pdfukei 既定）、pp-ocrv6 は engine `pp-ocrv6`、model `medium`、`DOCRES_OCR_ENGINE=pp-ocrv6`、`DOCRES_OCR_MODEL_DIR=/tmp/docres-ppocr-medium`（`~/Library/Caches/pdfukei/ocr-models/PP-OCRv6_medium_{det,rec}_onnx` へのシンボリックリンク）。どちらも追加ダウンロードは行っていない。
- フォント: `/tmp/docres-fonts` の BIZ UDPGothic Regular（`fetch-fonts` の固定 manifest、SHA-256 `258d7156c165f2ff774b6efee637c22c3b950de0d8a10e501137061bc8085d01`）。
- 評価データ: `/tmp/docres-ds-test`。`docres generate` の generator version 0.1.0、`--seed 2 --train 2 --val 160 --test 160 --size 620 877`（dpi 150、sinc 有効）。manifest SHA-256 は `022467b443d1626cda4d3b7b6a133815c0b6a55fa944b99293f6b776fac111aa`。test は jpeg-rotate 80 ページと second-order-full 80 ページ。評価ハーネスの監査と `docres audit /tmp/docres-ds-test` は終了コード 0 で、外部データの混入は検出されなかった。
- 凍結モデル（設定は committed の JSON と一致することを検査した）:
  - `w24aug`（`cap-w24-aug.json`、seed 0、最良 step 10500）: checkpoint `/tmp/docres-run-w24aug/ckpt_best.pt` の SHA-256 `5a37e33362dac4174025c96f35673235a64e9c3d24df9ea1823804b5d1dfaf4e`、ONNX SHA-256 `8a7bd78f4844c6350df854f891511190c322a66842148e4482e33975c79f67b3`。
  - `w24-seed1-base`（`w24-seed1-base.json`、seed 1、step 12000）: checkpoint SHA-256 `0942e294164451c2ad24111d3bd6405a9a9139223324e6d043b6abc0801dd197`、ONNX SHA-256 `790049cd3f37a6bf060590b81d4a9303fdf85bd560b8254830ceae39a1fe0dfb`。
  - `w24-seed2-base`（`w24-seed2-base.json`、seed 2、step 11500）: checkpoint SHA-256 `10d213e97196a742097fcfe6bdac8da61364107055cc24b919d011ec7d2ab3d5`、ONNX SHA-256 `74ddbb4d91dc1c919ef84df98792d64556af6fb6b275bf0aae0420e5525f5f04`。
  - ONNX はいずれも opset 17、入力 `[1,3,256,256]`、演算子 Add、Clip、Conv、DepthToSpace、Relu、178,443 パラメータ。ライセンス `MIT OR Apache-2.0`。

## 評価条件と逸脱の有無

`pbi/2026-12-20-30-backlog-text-prior-stroke-loss-ablation-results.md` の「PBI-24 の本評価で用いる評価条件」（コミット `ca19c67`）を変更していない。逸脱はない。

- 事前定義ゲートは計画書の定義どおり、候補の挿入+置換 per 1000 が PBI-15 の `enhance-0.8` 比で非劣化（以下）かで判定した。
- H1 は ok から非 ok への悪化率（identity 基準、1000 字あたり）が `max(2 x PBI-15 率, PBI-15 率 + 5)` 以下、H2 は回復率が悪化率を上回る、H3 はテンプレート照合の字形反転率が 5 per 1000 以下とした。
- `oracle-clean` は test の clean PNG をそのまま複製した。回転ページでは evaluate の参照が回転済み clean になる一方、oracle-clean の画像は非回転の clean である。この定義は PBI-23 の「劣化前の画像そのもの」に合わせた。
- データ寸法は、`/tmp/docres-ds-big` の val 160 ページとバイト一致させるため 620x877 とした。新規データセットの val 160 ページ x 5 種（clean、degraded、pdf、masks、meta）の 800 ファイルが既存とバイト一致することを確認した。A4 1240x1754 での速度は PBI-30 の実測値を引用し、本評価の速度は 620x877 で測った値を記録した。
- 条件を変えた項目はない。評価条件を変更した場合に必要な再評価もない。

## 再現コマンド

作業ディレクトリと成果物は `/tmp` に置き、リポジトリには入れない。`R=/Users/yaar/Playground/doc-restoration-rs/research/doc-restoration`、`OUT=/tmp/docres-pbi24`、`DS=/tmp/docres-ds-test` とする。

```sh
# 1. データ生成と byte 一致確認（val 比較は別途 sha256 比較）
uv run --no-project --python 3.12 --with pillow --with numpy python -I -c \
  "import sys; sys.path.insert(0,'$R'); from docres.cli import main; raise SystemExit(main(sys.argv[1:]))" \
  generate --out $DS --fonts-dir /tmp/docres-fonts --seed 2 --train 2 --val 160 --test 160 --size 620 877

# 2. ONNX export と test restore（3 モデル。設定一致を確認後に実行）
/tmp/docres-train-venv/bin/python -I -c \
  "import sys; sys.path.insert(0,'$R'); from docres.export import main; raise SystemExit(main(sys.argv[1:]))" \
  --checkpoint <run>/ckpt_best.pt --out $OUT/models/<name>/model.onnx --tile 256
uv run --no-project --python 3.12 --with pillow --with numpy python -I -c \
  "import sys; sys.path.insert(0,'$R'); from docres.cli import main; raise SystemExit(main(sys.argv[1:]))" \
  restore $DS --onnx $OUT/models/<name>/model.onnx --harness /tmp/docres-target/release/docres-tract-harness \
  --out $OUT/restored/<name> --split test --unseal-test
# <name>/<run> は w24aug=/tmp/docres-run-w24aug、w24-seed1-base=/tmp/docres-run-w24-seed1-base、
# w24-seed2-base=/tmp/docres-run-w24-seed2-base。

# 3. 古典ベースラインと oracle-clean
mkdir -p $OUT/oracle-clean && cp $DS/clean/test-*.png $OUT/oracle-clean/
DOCRES_PDFUKEI=$(command -v pdfukei) uv run --no-project --python 3.12 --with pillow python \
  $R/tools/pdfukei_enhance.py $DS $OUT/enhance-0.8 --split test --unseal-test --strength 0.8

# 4. 評価（OCR ごとに 1 回。pp-ocrv6 は環境変数を付ける）
COMMON="--split test --unseal-test --method identity \
  --method-dir enhance-0.8=$OUT/enhance-0.8 --method-dir oracle-clean=$OUT/oracle-clean \
  --method-dir w24aug=$OUT/restored/w24aug \
  --method-dir w24-seed1-base=$OUT/restored/w24-seed1-base \
  --method-dir w24-seed2-base=$OUT/restored/w24-seed2-base"
uv run --no-project --python 3.12 --with pillow --with numpy python -I -c \
  "import sys; sys.path.insert(0,'$R'); from docres.cli import main; raise SystemExit(main(sys.argv[1:]))" \
  evaluate $DS --out $OUT/report-orono $COMMON --dump-ocr $OUT/ocr-orono \
  --ocr-command "uv run --no-project --python 3.12 --with pillow python $R/tools/pdfukei_ocr.py" \
  --ocr-engine pdfukei-orono-tiny --ocr-model tiny --ocr-version "pdfukei 0.9.9"
DOCRES_OCR_ENGINE=pp-ocrv6 DOCRES_OCR_MODEL_DIR=/tmp/docres-ppocr-medium \
uv run --no-project --python 3.12 --with pillow --with numpy python -I -c \
  "import sys; sys.path.insert(0,'$R'); from docres.cli import main; raise SystemExit(main(sys.argv[1:]))" \
  evaluate $DS --out $OUT/report-ppocr $COMMON --dump-ocr $OUT/ocr-ppocr \
  --ocr-command "uv run --no-project --python 3.12 --with pillow python $R/tools/pdfukei_ocr.py" \
  --ocr-engine pdfukei-pp-ocrv6 --ocr-model medium --ocr-version "pdfukei 0.9.9"

# 5. 集計
for ocr in orono ppocr; do
  for base in identity enhance-0.8; do
    uv run --no-project --python 3.12 --with pillow --with numpy python -I \
      $R/tools/bootstrap_ci.py $OUT/report-$ocr/report.json --baseline $base
  done
done
uv run --no-project --python 3.12 --with pillow --with numpy python -I \
  $R/tools/glyph_fidelity.py $DS --fonts-dir /tmp/docres-fonts --split test --unseal-test \
  --json $OUT/glyph-fidelity.json \
  w24aug=$OUT/restored/w24aug w24-seed1-base=$OUT/restored/w24-seed1-base \
  w24-seed2-base=$OUT/restored/w24-seed2-base enhance-0.8=$OUT/enhance-0.8
for cand in w24aug w24-seed1-base w24-seed2-base; do
  uv run --no-project --python 3.12 --with pillow --with numpy python -I $R/tools/gate_summary.py $DS \
    --candidate $cand --pbi15 enhance-0.8 --split test \
    --report orono=$OUT/report-orono/report.json --report ppocr=$OUT/report-ppocr/report.json \
    --dump orono=$OUT/ocr-orono --dump ppocr=$OUT/ocr-ppocr \
    --glyph orono=$OUT/glyph-fidelity.json --glyph ppocr=$OUT/glyph-fidelity.json \
    --json $OUT/gates-$cand.json
done
```

## 評価時間

- データセット生成（test 160 を含む 322 ページ）: 数分以内で完了し、val 800 ファイルのバイト一致を確認した。
- ONNX export: 各モデル数秒。test restore 160 ページ: 各モデル約 3 分 40 秒（開始 23:21:48、23:25:33、23:29:17 から各 3 分 42 秒、3 分 41 秒、3 分 42 秒）。モデル推論の平均は 0.615、0.615、0.617 秒/頁、ピーク RSS は約 105 から 108 MB、12 タイル（256x256、重なり 16）。
- enhance 0.8（160 ページ）: 84 秒（0.525 秒/頁、pdfukei 起動と pdftoppm を含む）。
- 評価ハーネス: orono-tiny は 960 件（160 ページ x 6 手法）を 23:36:58 から 23:57:37 に処理（約 20.6 分）、pp-ocrv6 は 23:57:37 から 00:28:09（約 30.5 分）。OCR 呼び出し込みの平均は約 1.3 秒/件と約 1.9 秒/件。
- glyph fidelity（test 160 ページ、6 手法）: 17 秒。
- 再現マニフェスト: `research/doc-restoration/manifests/pbi24-test-eval.json`。データセット manifest、3 モデルの設定・checkpoint・ONNX・監査 JSON、評価レポート 2 本、字形忠実度 JSON、依存ファイルの SHA-256、環境、ライセンス、再現コマンドを記録する。成果物ルート `/tmp/docres-pbi24` に対して `tools/audit_repro.py research/doc-restoration/manifests/pbi24-test-eval.json --root /tmp/docres-pbi24` を実行し、終了コード 0 を確認した。ルートには dataset、configs、checkpoints、requirements、Cargo.lock をシンボリックリンクで配置して監査した。
- 検証: `make -C /Users/yaar/Playground/doc-restoration-rs ci` は終了コード 0（215 テスト、skip 61、docs の CP932 検査を含む）。`make test-train` も終了コード 0。製品コード（`src/`、`gui/`、`Cargo.toml`、`tests/`）は変更していない。

## 結果

数値はすべて test 160 ページ（各ファミリ 80 ページ）の結果である。CER は NFKC、空白除去、分母は正解長、micro 集計。PBI-15 は enhance 0.8 を指す。CER の絶対値は OCR エンジン・版をまたいで比較しない。

### macro 指標（全手法）

orono-tiny（pdfukei 0.9.9、engine `pdfukei-orono-tiny`、model `tiny`）:

| 手法 | CER | WER | ins+sub/1000 | counter | diacritic | lum 差 | hue 差(度) | sat 差 | PSNR | SSIM |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| identity | 0.3484 | 0.5632 | 47.6 | 0.7929 | 0.5651 | 0.0079 | 2.71 | 0.0204 | 28.41 | 0.8309 |
| enhance-0.8 | 0.3447 | 0.5514 | 47.5 | 0.7750 | 0.4984 | 0.0098 | 6.27 | 0.0315 | 21.22 | 0.8130 |
| oracle-clean | 0.0544 | 0.2295 | 35.2 | 0.7904 | 0.9421 | 0.0029 | 0.81 | 0.0038 | 58.82 | 0.9388 |
| w24aug | 0.2851 | 0.5338 | 89.9 | 0.8107 | 0.6739 | 0.0077 | 5.12 | 0.0201 | 26.62 | 0.9251 |
| w24-seed1-base | 0.2884 | 0.5476 | 92.1 | 0.8607 | 0.6679 | 0.0223 | 6.68 | 0.0194 | 25.18 | 0.9213 |
| w24-seed2-base | 0.2853 | 0.5391 | 90.3 | 0.8286 | 0.6966 | 0.0104 | 4.32 | 0.0164 | 26.81 | 0.9277 |

pp-ocrv6 medium（pdfukei 0.9.9、engine `pdfukei-pp-ocrv6`、model `medium`）:

| 手法 | CER | WER | ins+sub/1000 | counter | diacritic | lum 差 | hue 差(度) | sat 差 | PSNR | SSIM |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| identity | 0.2919 | 0.6855 | 77.5 | 0.7929 | 0.5651 | 0.0079 | 2.71 | 0.0204 | 28.41 | 0.8309 |
| enhance-0.8 | 0.2958 | 0.6871 | 84.9 | 0.7750 | 0.4984 | 0.0098 | 6.27 | 0.0315 | 21.22 | 0.8130 |
| oracle-clean | 0.1705 | 0.5905 | 133.2 | 0.7904 | 0.9421 | 0.0029 | 0.81 | 0.0038 | 58.82 | 0.9388 |
| w24aug | 0.2940 | 0.7455 | 76.2 | 0.8107 | 0.6739 | 0.0077 | 5.12 | 0.0201 | 26.62 | 0.9251 |
| w24-seed1-base | 0.2944 | 0.7597 | 80.3 | 0.8607 | 0.6679 | 0.0223 | 6.68 | 0.0194 | 25.18 | 0.9213 |
| w24-seed2-base | 0.2914 | 0.7387 | 70.5 | 0.8286 | 0.6966 | 0.0104 | 4.32 | 0.0164 | 26.81 | 0.9277 |

画像指標（counter、diacritic、lum、hue、sat、PSNR、SSIM）は画像のみで決まるため OCR 間で同じ値になる。w24aug の保護指標は hue 差が identity より大きく（macro 5.12 対 2.71 度、second-order-full 6.01 対 4.00 度、jpeg-rotate 4.23 対 1.42 度）、lum 差と sat 差はほぼ同等、counter は second-order-full で改善（0.6214 対 0.5857）した。

### ファミリ別 CER と ins+sub（3 seed の値は seed 0 / 1 / 2）

| OCR | 手法 | jpeg-rotate CER | second-order-full CER | jpeg-rotate ins+sub/1000 | second-order-full ins+sub/1000 |
| --- | --- | --- | --- | --- | --- |
| orono | identity | 0.0740 | 0.6228 | 52.2 | 43.1 |
| orono | enhance-0.8 | 0.0719 | 0.6174 | 50.4 | 44.5 |
| orono | oracle-clean | 0.0561 | 0.0527 | 36.5 | 33.8 |
| orono | w24aug (seed 0) | 0.0747 | 0.4955 | 51.3 | 128.6 |
| orono | w24-seed1-base | 0.0737 | 0.5031 | 52.2 | 132.0 |
| orono | w24-seed2-base | 0.0735 | 0.4972 | 52.1 | 128.6 |
| ppocr | identity | 0.0942 | 0.4896 | 63.5 | 91.4 |
| ppocr | enhance-0.8 | 0.1003 | 0.4914 | 70.1 | 99.6 |
| ppocr | oracle-clean | 0.1738 | 0.1672 | 138.0 | 128.4 |
| ppocr | w24aug (seed 0) | 0.0811 | 0.5070 | 51.9 | 100.5 |
| ppocr | w24-seed1-base | 0.0751 | 0.5137 | 47.0 | 113.6 |
| ppocr | w24-seed2-base | 0.0742 | 0.5086 | 45.7 | 95.3 |

ファミリ別の保護・トポロジーは `OUT/report-*/report.json` に全数値を保持している。要点は以下。

- jpeg-rotate の diacritic 保持率は w24aug 0.8001 で identity 0.9550 より低い。second-order-full は w24aug 0.5477 で identity 0.1752 より高い。
- second-order-full の counter 保持率は w24aug 0.6214（seed 1 0.7214、seed 2 0.6571）で identity 0.5857。jpeg-rotate は全手法 1.0。
- second-order-full の WER は orono で w24aug 0.8193（identity 0.8570）、pp-ocrv6 では w24aug 0.8896（identity 0.7811）で OCR により逆方向。

### ブートストラップ 95% 区間と対差

`tools/bootstrap_ci.py` のファミリ内ページ再標本化 2000 回、seed 0。対差は同じブートストラップ標本で対応を取る。

orono-tiny、macro CER と ins+sub/1000（95% 区間）:

| 手法 | CER | CER 95% | ins+sub/1000 | ins+sub 95% |
| --- | --- | --- | --- | --- |
| identity | 0.3484 | 0.3010 - 0.3977 | 47.6 | 34.6 - 61.5 |
| enhance-0.8 | 0.3447 | 0.2961 - 0.3955 | 47.5 | 34.7 - 61.7 |
| oracle-clean | 0.0544 | 0.0422 - 0.0681 | 35.2 | 28.5 - 42.5 |
| w24aug | 0.2851 | 0.2394 - 0.3335 | 89.9 | 72.3 - 109.6 |
| w24-seed1-base | 0.2884 | 0.2411 - 0.3370 | 92.1 | 73.0 - 112.7 |
| w24-seed2-base | 0.2853 | 0.2379 - 0.3346 | 90.3 | 71.4 - 109.5 |

orono-tiny、対差（CER は負が改善、ins+sub は負が改善）:

| 比較 | 手法 | dCER (95%) | dins+sub/1000 (95%) |
| --- | --- | --- | --- |
| identity 比 | enhance-0.8 | -0.0037 (-0.0081 から +0.0004) | -0.1 (-2.3 から +2.0) |
| identity 比 | w24aug | -0.0632 (-0.0899 から -0.0397) | +42.3 (+28.5 から +57.9) |
| identity 比 | w24-seed1-base | -0.0600 (-0.0860 から -0.0369) | +44.5 (+29.7 から +60.9) |
| identity 比 | w24-seed2-base | -0.0630 (-0.0893 から -0.0401) | +42.7 (+29.0 から +58.3) |
| enhance-0.8 比 | identity | +0.0037 (-0.0004 から +0.0081) | +0.1 (-2.0 から +2.3) |
| enhance-0.8 比 | w24aug | -0.0595 (-0.0847 から -0.0364) | +42.5 (+28.8 から +57.7) |
| enhance-0.8 比 | w24-seed1-base | -0.0563 (-0.0815 から -0.0331) | +44.6 (+30.6 から +60.7) |
| enhance-0.8 比 | w24-seed2-base | -0.0593 (-0.0850 から -0.0364) | +42.8 (+29.7 から +58.6) |

pp-ocrv6 medium、macro CER と ins+sub/1000（95% 区間）:

| 手法 | CER | CER 95% | ins+sub/1000 | ins+sub 95% |
| --- | --- | --- | --- | --- |
| identity | 0.2919 | 0.2432 - 0.3449 | 77.5 | 60.1 - 96.7 |
| enhance-0.8 | 0.2958 | 0.2486 - 0.3477 | 84.9 | 66.5 - 105.1 |
| oracle-clean | 0.1705 | 0.1359 - 0.2055 | 133.2 | 104.1 - 162.0 |
| w24aug | 0.2940 | 0.2464 - 0.3444 | 76.2 | 58.8 - 96.9 |
| w24-seed1-base | 0.2944 | 0.2472 - 0.3436 | 80.3 | 63.6 - 99.6 |
| w24-seed2-base | 0.2914 | 0.2452 - 0.3402 | 70.5 | 55.2 - 88.0 |

pp-ocrv6 medium、対差:

| 比較 | 手法 | dCER (95%) | dins+sub/1000 (95%) |
| --- | --- | --- | --- |
| identity 比 | enhance-0.8 | +0.0039 (-0.0050 から +0.0126) | +7.4 (+0.0 から +15.4) |
| identity 比 | w24aug | +0.0021 (-0.0107 から +0.0130) | -1.2 (-14.9 から +13.1) |
| identity 比 | w24-seed1-base | +0.0025 (-0.0126 から +0.0159) | +2.9 (-11.6 から +17.5) |
| identity 比 | w24-seed2-base | -0.0005 (-0.0149 から +0.0118) | -6.9 (-20.7 から +6.5) |
| enhance-0.8 比 | identity | -0.0039 (-0.0126 から +0.0051) | -7.4 (-15.4 から -0.0) |
| enhance-0.8 比 | w24aug | -0.0018 (-0.0153 から +0.0111) | -8.7 (-25.0 から +7.4) |
| enhance-0.8 比 | w24-seed1-base | -0.0014 (-0.0166 から +0.0133) | -4.6 (-21.7 から +12.0) |
| enhance-0.8 比 | w24-seed2-base | -0.0044 (-0.0187 から +0.0096) | -14.4 (-30.0 から +0.4) |

### 3 seed の平均と範囲

各ファミリ 80 ページ、seed 0 / 1 / 2 の順に並べる。範囲は最小から最大。

| OCR | 範囲 | CER 平均 (範囲) | ins+sub/1000 平均 (範囲) |
| --- | --- | --- | --- |
| orono | macro | 0.2863 (0.2851 - 0.2884) | 90.78 (89.94 - 92.09) |
| orono | jpeg-rotate | 0.0740 (0.0735 - 0.0747) | 51.87 (51.32 - 52.21) |
| orono | second-order-full | 0.4986 (0.4955 - 0.5031) | 129.70 (128.56 - 131.98) |
| ppocr | macro | 0.2933 (0.2914 - 0.2944) | 75.67 (70.51 - 80.30) |
| ppocr | jpeg-rotate | 0.0768 (0.0742 - 0.0811) | 48.22 (45.70 - 51.92) |
| ppocr | second-order-full | 0.5097 (0.5070 - 0.5137) | 103.13 (95.31 - 113.57) |

### 状態遷移（identity 基準、seed 0 の w24aug と PBI-15）

| OCR | ファミリ | w24aug 悪化 (per 1000) | w24aug 回復 (per 1000) | del -> sub | PBI-15 悪化 (per 1000) | PBI-15 回復 (per 1000) |
| --- | --- | --- | --- | --- | --- | --- |
| orono | jpeg-rotate | 33 / 6761 (4.88) | 37 / 6761 (5.47) | 15 | 33 / 6761 (4.88) | 42 / 6761 (6.21) |
| orono | second-order-full | 135 / 6736 (20.04) | 999 / 6736 (148.31) | 951 | 83 / 6736 (12.32) | 121 / 6736 (17.96) |
| ppocr | jpeg-rotate | 39 / 6761 (5.77) | 74 / 6761 (10.95) | 19 | 73 / 6761 (10.80) | 49 / 6761 (7.25) |
| ppocr | second-order-full | 336 / 6736 (49.88) | 251 / 6736 (37.26) | 274 | 89 / 6736 (13.21) | 98 / 6736 (14.55) |

seed 1 と seed 2 の w24aug 悪化率（per 1000）は、orono の second-order-full が 23.3 と 20.2、ppocr の second-order-full が 56.7 と 52.7 で、3 seed とも ppocr の H1/H2 は未達だった。

### 字形反転率（H3、OCR 非依存）

`tools/glyph_fidelity.py` のテンプレート照合。clean の精度は 1.0 で妥当性を確認した。jpeg-rotate は劣化画像のテンプレート精度が 1.0 で、復元による反転を検出しない（0 per 1000）。second-order-full の全 6272 セルが判定対象。

| 手法 | 全体精度 | degraded からの修正 | degraded からの反転 | second-order-full の反転 per 1000 |
| --- | --- | --- | --- | --- |
| degraded | 0.8517 | 0 | 0 | 0 |
| w24aug | 0.8598 | 288 | 186 | 29.66 |
| w24-seed1-base | 0.8581 | 275 | 194 | 30.93 |
| w24-seed2-base | 0.8564 | 272 | 213 | 33.96 |
| enhance-0.8 | 0.7575 | 44 | 1228 | 62.98（jpeg-rotate は 132.29） |

w24aug の上位反転は `。` から `、` が 18 字、`の` から `こ` が 5 字、`薄` から `章` が 4 字、`1` から `「` が 3 字、`2` から `。` が 3 字など。句読点の取り違えと似た字形の置換が中心で、PBI-30 の val second-order-mid の約 2 per 1000 より大きく増えた。

### ゲート判定表（seed 0、w24aug 対 enhance-0.8）

| OCR | ファミリ | 候補 CER | PBI-15 CER | dCER | 候補 ins+sub | PBI-15 ins+sub | 事前定義 | 悪化/1000 | PBI-15 悪化/1000 | H1 上限 | H1 | 回復/悪化/1000 | H2 | H3 反転/1000 | H3 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| orono | jpeg-rotate | 0.0747 | 0.0719 | +0.0028 | 51.3 | 50.4 | fail | 4.9 | 4.9 | 9.9 | pass | 5.5/4.9 | pass | 0.00 | pass |
| orono | second-order-full | 0.4955 | 0.6174 | -0.1219 | 128.6 | 44.5 | fail | 20.0 | 12.3 | 24.6 | pass | 148.3/20.0 | pass | 29.66 | fail |
| ppocr | jpeg-rotate | 0.0811 | 0.1003 | -0.0192 | 51.9 | 70.1 | pass | 5.8 | 10.8 | 21.6 | pass | 10.9/5.8 | pass | 0.00 | pass |
| ppocr | second-order-full | 0.5070 | 0.4914 | +0.0156 | 100.5 | 99.6 | fail | 49.9 | 13.2 | 26.4 | fail | 37.3/49.9 | fail | 29.66 | fail |

3 seed のゲート判定も同じ失敗パターンだった。seed 1 は second-order-full の H3 30.93 と ppocr の H1/H2/事前定義が未達。seed 2 は H3 33.96 と ppocr の H1/H2 が未達（ppocr の事前定義は seed 2 のみ通過）。全 seed で補助ゲート H1 から H3 を両 OCR で満たさない。

## 失敗の知見

1. **深刻な second-order-full で CER は改善するが、挿入+置換と字形反転が増える。** orono-tiny では macro CER が -0.0595 改善し、second-order-full の回復は 148.3 per 1000 と悪化 20.0 を大きく上回る。一方で削除だった字の多くが置換として読まれるようになり（del -> sub 951 字）、ins+sub は +42.5 per 1000 増える。テンプレート照合でも 29.7 per 1000 の字形反転が確認され、CER 改善だけでは保護/忠実性を保証しない。
2. **pp-ocrv6 は劣化の軽い側でモデルの過剰な読み替えに敏感。** second-order-full で w24aug は CER を +0.0156 悪化させ、悪化 49.9 が回復 37.3 を上回る。jpeg-rotate では CER を -0.0192 改善するが、線の欠落や図版キャプションの欠落が回帰例に現れる。OCR を替えると復元の得失が反転するため、1 OCR の数値で採否を決めないことが重要。
3. **H3 は厳しい劣化で失敗を検出するが、軽い劣化では天井に当たる。** jpeg-rotate は degraded のテンプレート精度が 1.0 で、H3 は 0 反転となる。したがって H3 の通過は second-order-full の失敗を覆い隠さないよう、ファミリ別に必ず読む必要がある。
4. **代表的な失敗例。** orono-tiny の w24aug 回帰行は `縦書きの列は右から左へ読み進める。` から `縦妻きの列は右から左へ読み進める。`（test-0011）、`復元は元の字形を作り変えてはならな` から `復江は元の字的を作り賓えてはならな`（test-0013）、`薄い灰色の図版と黄色の背景を区別する。` から `薄い灰色の図版と黄色の背予を区別する。`（test-0025）、`句読点、中黒、括弧の位置を保つ。` から `句読点、中黒、括孤の位置を保つ。`（test-0010）。pp-ocrv6 では `図1写真風の模様` から `写真風の模様`（test-0012、test-0015）や `合成文書の評価` から `感定畫力`（test-0021）がある。
5. **oracle-clean は pp-ocrv6 で一様な下限にならない。** clean PNG をそのまま OCR すると、pp-ocrv6 の oracle-clean CER は macro 0.1705 だが、jpeg-rotate では 0.1738 と identity 0.0942 より悪い。mixed-ruby ページ（例: test-0128）で ruby や小書き仮名の読み違い・余分な行が出るためで、clean のルビが正解テキストに含まれないことと縦混在の読み順が影響しているとみられる。orono-tiny は oracle-clean 0.0544 で安定している。oracle-clean を単純な性能上限として扱わない。
6. **3 seed のばらつきより失敗の構造は安定。** orono の macro CER は 0.2851 から 0.2884、ppocr は 0.2914 から 0.2944 で seed 差は小さい。3 seed すべてで second-order-full の H3 が約 30 から 34 per 1000、ppocr の悪化が回復を上回った。

## 限界と未実施

- PBI-31 の領域限定適用と縦書き回転正規化の比較は未実装のため未実施（N/A）。
- PBI-32 の実写評価セットは作成しておらず、合成 test のみ。実写への汎化は未検証（N/A）。
- PBI-33 の他バックエンド比較は任意・低優先で未実施。
- 補助損失の追加学習は行っていない。勾配損失とストローク損失の事前結果は PBI-30 の結果メモに記録済みで、本評価は固定候補 3 seed の test 評価に限定した。
- 人手評価は実施していない（N/A）。参加者情報や自由記述は扱っていない。
- 評価 OCR は固定条件の 2 種のみ。NDLOCR-Lite と YomiToku はライセンス・利用条件のため使っていない。
- 評価寸法は 620x877（val と同一）。A4 1240x1754 での速度は PBI-30 の実測 2.47 秒/頁を引用し、本評価の test では 0.615 秒/頁（モデル推論部）だった。OCR 呼び出しとハーネスを含む全体の時間は 2 OCR x 6 手法で約 51 分。
- 保護指標の色相差とダクテン等保持率は候補で悪化したが、本評価の固定条件には保護指標の採否ゲートが含まれていなかったため、判定には使わず報告のみとした。PBI-25 の採用判断では別途扱う必要がある。

## 結果ファイルと再現コマンドの対応

大きな JSON、画像、モデルはリポジトリ外の `/tmp/docres-pbi24` と `/tmp/docres-ds-test` に置き、コミットしていない。対応は以下。

| 数値 | 結果ファイル | 生成コマンド |
| --- | --- | --- |
| CER、WER、挿入+置換、保護、トポロジー、PSNR/SSIM（orono） | `/tmp/docres-pbi24/report-orono/report.json` と `report.md` | 上記 evaluate（orono-tiny） |
| 同（pp-ocrv6） | `/tmp/docres-pbi24/report-ppocr/report.json` と `report.md` | 上記 evaluate（pp-ocrv6） |
| 95% 区間と対差 | `/tmp/docres-pbi24/ci-orono-identity.md`、`ci-orono-enhance_0_8.md`、`ci-ppocr-identity.md`、`ci-ppocr-enhance_0_8.md` | 上記 bootstrap_ci |
| 字形忠実度と H3 | `/tmp/docres-pbi24/glyph-fidelity.json` | 上記 glyph_fidelity |
| 状態遷移、H1 から H3、事前定義ゲート | `/tmp/docres-pbi24/gates-w24aug.json`、`gates-w24-seed1-base.json`、`gates-w24-seed2-base.json` と各 `.md` | 上記 gate_summary |
| seed 可変性と macro 詳細 | `/tmp/docres-pbi24/metrics-summary.md` と各 `report.json` | 各 report.json から集計 |
| モデル速度と RSS | `/tmp/docres-pbi24/restored/<name>/timing.json` | restore 実行時に出力 |
| OCR 生テキストと回帰例 | `/tmp/docres-pbi24/ocr-orono/`、`ocr-ppocr/`、`regression-lines-*.md`、`transitions-*.md` | evaluate --dump-ocr、regression_lines、char_transitions |
| データセット正本と manifest SHA-256 | `/tmp/docres-ds-test/manifest.json` | docres generate |
| ONNX とハッシュ | `/tmp/docres-pbi24/models/<name>/model.audit.json` | docres.export |
| 再現マニフェストと成果物監査 | `research/doc-restoration/manifests/pbi24-test-eval.json` | `tools/audit_repro.py <manifest> --root /tmp/docres-pbi24` |

## 次の判断

PBI-24 の本評価は完了したが、候補 `w24aug` は不採用のため、PBI-25 の独立 Rust ライブラリ公開と PBI-26 の pdfukei 統合は着手せず、オーナー判断待ちとする。任意発信 PBI-27 は ON HOLD のままとする。次に試すなら、second-order-full の字形忠実度を上げる損失・前処理、pp-ocrv6 の過剰読み替えを抑える選択的適用、保護領域の色保持の改善が候補になる。いずれも新しい事前固定の評価条件で行う。
