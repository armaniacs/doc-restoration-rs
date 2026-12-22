# doc-restoration research tools

権利クリーンな合成日本語文書データセットの生成器と、そのライセンス監査コマンドです。依存は Pillow と NumPy のみで、製品の Rust クレートとは独立しています。生成物は必ずリポジトリ外へ出力してください。

## セットアップ

```sh
uv venv --python 3.12 /path/to/venv
uv pip install --python /path/to/venv/bin/python -r research/doc-restoration/requirements.txt
```

以降のコマンドは `research/doc-restoration/` を作業ディレクトリにして `python -m docres ...` で実行します。

## フォント取得（明示コマンドのみ）

生成器はネットワークに接続しません。フォントは次のコマンドで明示的に取得します。固定 commit の URL と SHA-256 は `docres/fonts.py` の `FONT_MANIFEST` にあり、ハッシュが一致しない場合はファイルを残さず失敗します。

```sh
python -m docres fetch-fonts --fonts-dir /path/to/fonts
```

初期フォントは BIZ UDPGothic Regular（SIL OFL 1.1、未改変）だけです。フォント本体はコミットしません。生成データにはフォントのライセンス全文を `licenses/` に同梱し、フォント本体は同梱しません。

## 生成

```sh
python -m docres generate --out /path/to/dataset --fonts-dir /path/to/fonts --seed 0 --train 8 --val 4 --test 4
```

- `--size W H` と `--dpi {150,300}` でページ寸法を指定します。既定は A4 相当の 1240x1754 px、150 DPI です。
- 出力先は存在しないか空である必要があります。失敗時は部分的な出力を残しません。
- ページ数は split ごとに 0 から 9999、`--seed` は 0 から 99999 です。範囲外は明示エラーになります。

## 監査

```sh
python -m docres audit /path/to/dataset
```

manifest と各ページのメタデータを schema 検証し、全ファイルの SHA-256、フォントが固定 manifest にあること、ライセンス全文の同梱を確認します。manifest に登録されていないファイル（外部画像の混入など）は問題として報告し、問題があれば終了コード 1 を返します。終了コード 2 は入力・フォント・書き込みのエラーです。

## 評価

```sh
python -m docres evaluate /path/to/dataset --out /path/to/report --split val \
  --method identity --method unsharp \
  --ocr-command "ocr-wrapper" --ocr-engine NAME --ocr-model MODEL --ocr-version VER
```

- 評価前にデータセットを監査し、問題があれば評価しません。全ページ・全手法の採点が終わるまで `report.json` と `report.md` を書きません。どれか 1 つでも失敗すると、レポートを残さず終了コード 2 で終わります。
- OCR は外部コマンドです。`<command> <image>` として呼び出し、標準出力の `{"lines":[{"text":"..."}]}` を読みます。エンジン、モデル、版は必須で、レポートに記録します。`--ocr stub-reference` は正解テキストを返すテスト専用の代用で、報告する数値には使いません。
- `tools/pdfukei_ocr.py` は、インストール済みの `pdfukei` を公開 CLI（`--ocr --dry-run --format json`）で呼ぶアダプタです。画像を単ページ PDF に包んで渡し、行テキストを出力順に返します。`--ocr-command "python /path/to/tools/pdfukei_ocr.py"` と `--ocr-engine`、`--ocr-model`、`--ocr-version "pdfukei <版>"` を指定します。バイナリは `DOCRES_PDFUKEI`、エンジンは `DOCRES_OCR_ENGINE` で切り替えます。
- 手法は組み込みの `identity`（劣化画像そのまま）と `unsharp`、または `--method-dir NAME=DIR`（`<page_id>.png` を並べた外部出力、`pdfukei --enhance-text` や学習モデルの出力）です。外部出力は劣化画像と同じ寸法である必要があります。
- `tools/pdfukei_enhance.py` は、劣化画像を単ページ PDF に包み、`pdfukei --enhance-text` で処理して同じ寸法の PNG に戻します（`pdftoppm` が必要）。出力ディレクトリはそのまま `--method-dir` に渡せます。`--split test` は `--unseal-test` を付けたときだけ実行できます。
- `--dump-ocr DIR` を付けると、手法ごとの OCR 生テキストを `DIR/<手法>/<page_id>.txt` に保存します。`tools/regression_lines.py <dataset> DIR --candidate NAME` は、基準手法（既定は `identity`）と候補の行単位の修正・回帰を数えます。`tools/char_transitions.py <dataset> DIR --candidate NAME` は、正解文字ごとの ok / sub / del 状態遷移（悪化・回復）を集計します。
- `tools/glyph_fidelity.py <dataset> --fonts-dir DIR --json OUT.json [NAME=DIR ...]` は OCR 非依存の字形忠実度をテンプレート照合で測ります。回転ページは `clean` 以外の手法を劣化向きとみなして戻してから照合し、ファミリ別の反転率を JSON に出力します。`--split test` は `--unseal-test` が必要です。
- `tools/gate_summary.py <dataset> --report OCR=REPORT --dump OCR=DIR --glyph OCR=JSON` は、同一ページの評価レポート・OCR ダンプ・字形忠実度 JSON から、事前定義のハルシネーションゲートと補助ゲート H1 から H3、状態遷移をファミリ別・OCR 別に判定します。候補と PBI-15 ベースラインは `--candidate`、`--pbi15` で指定します。
- `tools/audit_repro.py <manifest.json> --root DIR` は再現マニフェスト（`docres.repro-manifest/1`）と成果物を監査します。データセット manifest、モデルの設定・checkpoint・ONNX・監査 JSON、評価レポート、字形忠実度、依存ファイルの SHA-256 と schema、OCR/手法/劣化ファミリの整合、ライセンス台帳を検査し、正常なら 0、問題があれば 1、入力エラーなら 2 で終了します。マニフェストは `manifests/` に置きます。
- test split は封印されており、`--unseal-test` を付けない限り評価・復元・enhance・字形照合できません。
- `cpu_ms` は組み込み手法の処理時間（プロセス CPU 時間）です。`peak_rss_kb` はハーネスプロセス全体のピーク RSS で、手法ごとの値ではありません。

## 評価指標

比較は常に同じ参照（クリーン画像）に対して行います。`rotation_deg` が 0 でない劣化では、クリーン画像、マスク、領域 bbox に同じ回転を適用して参照にします。

- **CER**: 正解と OCR 出力の両方を、事前登録した `cer_definition` で正規化し、文字単位の Levenshtein 距離を分母で割ります。既定は NFKC、空白と改行をすべて除去、分母は正解長、集計は micro（誤り総数を正解文字総数で割る）です。正解が正規化後に空の場合はエラーです。OCR 出力が空なら全文字が欠落として CER は 1 になります。
- **WER**: 日本語に分かち書きがないため、行をトークンとする行単位の編集距離を正解行数で割ったものです。
- **ハルシネーション**: CER と同じ文字アライメントの挿入数と置換数を、正解 1000 文字あたりで報告します（`insertion_per_1000`、`substitution_per_1000`）。`error_line_rate` は、正解行が OCR 出力のどの行とも完全一致しない割合です。これらはプロジェクト定義の代理指標で、字形の捏造そのものを直接測るものではありません。
- **字形トポロジー**: 既知の文字セルを大津法で二値化し、連結成分（8 近傍）と穴（4 近傍で画像端に接しない背景成分）を数えます。カウンタ保持率は、参照に穴がある `counter` 領域で出力の穴数が参照以上の割合です。ダクテン等の保持率は、`dakuten`、`handakuten`、`punctuation`、`small_kana` 領域で、連結成分数が参照以上かつインク面積が参照の 0.5 倍から 2 倍に収まる割合です。
- **保護指標**: 保護領域の bbox 内で、マスクのラベルが一致する画素だけを使い、平均輝度、色相（彩度で重み付けした円環平均、度）、平均彩度の差の絶対値を領域平均します。単位は輝度と彩度が 0 から 1、色相が度です。
- **補助**: PSNR（同一画像は 99 dB と報告）、SSIM（一様窓 7 x 7 の輝度 SSIM で、ガウス窓の標準実装とは値が異なります）。単独で優劣を判定しません。
- **集計**: 劣化ファミリ別と、ファミリの単純平均（macro）を出力します。率は合計件数から再計算し、対象領域が無い指標は `null` で、既定値で埋めません。

## 学習・ONNX 変換・tract 推論

学習系は PyTorch を使います。研究ディレクトリ内の別 requirements で隔離しており、製品クレートや `make ci` には入りません。

```sh
uv venv --python 3.12 /path/to/train-venv
uv pip install --python /path/to/train-venv/bin/python -r requirements-train.txt

# 学習（train で学習、val でモデル選択。test は読みません）
python -m docres.train --config configs/pilot-w16-aug.json --dataset /path/to/dataset --out /path/to/run

# ONNX 変換と監査（opset 17、静的形状、演算子一覧、SHA-256、ライセンスを .audit.json に記録）
python -m docres.export --checkpoint /path/to/run/ckpt_best.pt --out /path/to/model.onnx --tile 256

# tract ハーネスのビルド（tract-onnx 0.23.11 固定、独立した Cargo プロジェクト）
cargo build --release --manifest-path tract-harness/Cargo.toml

# 劣化ページの復元（NumPy のみ。出力は evaluate の --method-dir にそのまま渡せる）
python -m docres restore /path/to/dataset --onnx /path/to/model.onnx --harness /path/to/docres-tract-harness --out /path/to/restored --split val
```

- モデルは depthwise-separable U-Net です（BatchNorm、ReLU、ストライド畳み込み、PixelShuffle）。GroupNorm を使わず、全形状を静的にしてあります。BatchNorm は ONNX で畳み込みに畳み込まれ、演算子は Add、Clip、Conv、DepthToSpace、Relu だけです。出力は入力に残差を足して 0 から 1 に丸めます。
- 学習の損失は、インク画素を重み付けした L1 と SSIM です。重み付けは、紙面の大半を占める白地だけを良くする解を避けるためです。学習中は元画像を変えず、入力にだけ照明の傾きとガウスノイズを確率的に加えます（`augment`）。検証パッチには加えません。
- 推論は固定タイル（既定 256 x 256、重なり 16）に分けて tract で処理し、重なりは線形の重みで合成します。A4 相当の 150 DPI（1240 x 1754）は 48 タイルです。
- 学習済みの重みと ONNX は repo に置きません。`.gitignore` が `*.onnx`、`*.pt` を除外します。ライセンス表記（`MIT OR Apache-2.0`）、データ manifest の SHA-256、設定、seed、ログは出力先の `meta.json` と `train_log.jsonl` に残ります。
- フォント実体、PyTorch、tract ハーネスが必要なテストは `make test-train TRAIN_PYTHON=... DOCRES_FONTS_DIR=... DOCRES_TRACT_HARNESS=...` で実行します。

## テスト

```sh
python -I -m unittest discover -s tests -t .
```

フォント実体が必要なテストは、`DOCRES_FONTS_DIR` に `fetch-fonts` の出力先を指定したときだけ実行されます（未指定なら skip）。

## 出力構成

```
manifest.json            データセット manifest (docres.manifest/1)
LICENSE-DATA.txt         生成データのライセンス (Apache-2.0)
licenses/<font>-OFL.txt  フォントのライセンス全文
meta/<page_id>.json      ページ別メタデータ (docres.page/1)
clean/ degraded/ pdf/ masks/   クリーン PNG、劣化 PNG、劣化 PDF、保護領域マスク
```

schema は `docres/schema.py` が唯一の定義です。評価レポート `docres.eval-report/1` もここで固定しており、評価ハーネスはこの schema に従って出力します。

### ページメタデータの要点

- `ground_truth`: 行テキストを `reading_order` 順に改行で連結したもの。ルビは含めません。
- `lines[]`: 行 ID、テキスト、bbox、縦書きフラグ、読み順、任意の `ruby[]`（基底文字範囲、読み、bbox）。
- `topology_regions[]`: カウンタ（口、田、日など）、濁点、半濁点、句読点、小書き仮名、画数の多い漢字の 1 文字セルと所属行。
- `protection_regions[]`: 写真風、淡灰、高輝度黄色、赤文字、裏写りの bbox。`masks/` の PNG は 0 を背景とし、1 から 5 がそれぞれ photo、light_gray、bright_yellow、red_text、bleed_through です。
- `degradation`: 劣化ファミリ名と全パラメータ。パラメータの範囲は `DEGRADATION_RANGES` で、範囲外と未知キーは拒否されます。`stages` は多段劣化用の任意拡張です。
- 座標はすべてクリーン画像の画素座標です。`rotation_deg` が 0 でない劣化画像では、ページ中心まわりに同角度回転した位置が対応します。

## 分割

分割キーは seed と劣化ファミリで、split 間で重複しません（manifest 検証と監査で確認）。

| split | 劣化ファミリ |
| --- | --- |
| train | blur-lowres, motion-fade, second-order-mild |
| val | illum-noise, second-order-mid |
| test | jpeg-rotate, second-order-full |

レイアウトテンプレートは全 split で共有します。test の seed と条件は学習・閾値調整に使いません。second-order の 3 プロファイルは強度が違い、train は最も弱いものだけを見ます（held-out は強い側）。

## 二次劣化プロファイル

`second-order-*` は Real-ESRGAN の二次劣化を、段のリスト（`degradation.stages`）として記録します。各段は名前、パス（1 または 2）、パラメータを持ち、適用順どおりに並びます。`degradation.params` は中立値で、実際の値は `stages` にあります。`sinc` フィールドで sinc の有効・無効を区別します。

構成は、パス 1 が blur、resize、noise、JPEG の順で、パス 2 が blur（確率 0.2 で省略）、resize、noise、そして最終段の JPEG と sinc（確率 0.8 で sinc を入れ、順序は 50/50）です。最後に元の寸法へ双三次補間で戻す `restore-size` を置きます。超解像ではなく同一解像度の復元を扱うためです。

値は Real-ESRGAN の原典と公式コードの設定に従います（調査レポート C.1）。

| 項目 | パス 1 | パス 2 |
| --- | --- | --- |
| blur の種類 | ガウス 0.7、一般化ガウス 0.15、plateau 0.15（等方と異方の細分あり） | 同左 |
| blur sigma | 0.2 から 3 | 0.2 から 1.5 |
| カーネルサイズ | 7 から 21 の奇数 | 同左 |
| 一般化ガウス beta、plateau beta | 0.5 から 4、1 から 2 | 同左 |
| blur 内 sinc の確率 | 0.1 | 0.1 |
| resize 倍率 | 0.15 から 1.5（拡大 0.2、縮小 0.7、維持 0.1） | 0.3 から 1.2（0.3、0.4、0.3） |
| ガウスノイズ sigma | 1 から 30 | 1 から 25 |
| ポアソンノイズ scale | 0.05 から 3 | 0.05 から 2.5 |
| JPEG 品質 | 30 から 95 | 30 から 95 |

ノイズの種類はガウスとポアソンが 0.5 ずつ、グレーノイズは 0.4 です。sinc のカットオフ周波数は、カーネルサイズが 13 未満または最終段なら pi/3 から pi、13 以上なら pi/5 から pi です。

プロファイルの強度は、サンプルする範囲の上端を下端側へ縮める係数です（mild 0.35、mid 0.6、full 1.0）。文書の文字サイズで読めなくならないよう、full 以外では範囲の一部しか使いません。JPEG は品質の下限側ではなく劣化の深さを係数で縮めます。

`docres generate --no-sinc` で sinc を無効にできます。乱数の消費は有効時と同じなので、同じ seed の sinc あり・なしの 2 つのデータセットは、sinc 段とそれが置き換える blur 段だけが違います。ページ内容、正解、resize、ノイズ、JPEG の値は一致します（テストで確認）。

sinc の効果は、Real-ESRGAN 原典でも文字や線の周りの定性的な図しかなく、定量表はありません。リンギング量と OCR CER での定量化は、このデータセットで学習・評価する側（PBI-23 以降）の課題です。

## 決定論性

同一の Python、Pillow（FreeType を含む）、NumPy の組み合わせでは、PNG、PDF、JSON がバイト一致します。環境をまたいだバイト一致は保証しません。PDF の作成日時は固定し、乱数は seed から派生した NumPy `default_rng` で生成します。環境の版は manifest の `environment` に記録します。

## 制限

- 組版は 1 文字 1 セルの固定ピッチです。禁則処理、縦書き用字形の置換、可変ピッチは扱いません。縦書きの句読点も横書きと同じ字形です。
- 表は未対応です。図版キャプションだけを持ちます。
- 二次劣化は Real-ESRGAN の設定に従いますが、文書での有効性は未検証です。強度プロファイルは目視で読める範囲に収めた設計値で、OCR での閾値確認は未実施です。
- 本文は本プロジェクトで書き下ろした短文だけで、外部の文章は使いません。
- 写真風テクスチャはランダム色のぼかしで、実写の統計は再現しません。
