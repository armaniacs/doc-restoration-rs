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
- 手法は組み込みの `identity`（劣化画像そのまま）と `unsharp`、または `--method-dir NAME=DIR`（`<page_id>.png` を並べた外部出力、`pdfukei --enhance-text` や学習モデルの出力）です。外部出力は劣化画像と同じ寸法である必要があります。
- test split は封印されており、`--unseal-test` を付けない限り評価できません。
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
| train | blur-lowres, motion-fade |
| val | illum-noise |
| test | jpeg-rotate |

レイアウトテンプレートは全 split で共有します。test の seed と条件は学習・閾値調整に使いません。

## 決定論性

同一の Python、Pillow（FreeType を含む）、NumPy の組み合わせでは、PNG、PDF、JSON がバイト一致します。環境をまたいだバイト一致は保証しません。PDF の作成日時は固定し、乱数は seed から派生した NumPy `default_rng` で生成します。環境の版は manifest の `environment` に記録します。

## 制限

- 組版は 1 文字 1 セルの固定ピッチです。禁則処理、縦書き用字形の置換、可変ピッチは扱いません。縦書きの句読点も横書きと同じ字形です。
- 表は未対応です。図版キャプションだけを持ちます。
- 劣化は単段です。二次劣化と sinc フィルタは別途追加します。
- 本文は本プロジェクトで書き下ろした短文だけで、外部の文章は使いません。
- 写真風テクスチャはランダム色のぼかしで、実写の統計は再現しません。
