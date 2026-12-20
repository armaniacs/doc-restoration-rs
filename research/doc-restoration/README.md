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
