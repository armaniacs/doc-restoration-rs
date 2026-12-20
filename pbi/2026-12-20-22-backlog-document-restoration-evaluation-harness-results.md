# PBI-22 結果メモ: 評価ハーネス

## 実装状況
- 実装: `research/doc-restoration/docres/metrics.py`、`evaluate.py`、`docres evaluate` コマンド。定義は README の「評価指標」に固定した。
- 検証: 研究用テスト 112 件が全件パス（指標の既知サンプル、集計、ハーネス、失敗系）。失敗時にレポートが残らないこと、test split の封印、回転した劣化の参照補正を含む。

## 初期ベースライン

### 実 OCR（pdfukei 0.9.7、orono-tiny、`tools/pdfukei_ocr.py` 経由）
- 条件: 下記と同じデータセットの val。CER は NFKC、空白除去、分母は正解長、micro 集計。OCR は `--ocr-min-score` 既定（0.5）。
- 再現: `docres generate --seed 0 --train 8 --val 8 --test 4 --size 620 877` の後に `docres evaluate <dataset> --out <dir> --split val --method identity --method unsharp --ocr-command "python tools/pdfukei_ocr.py" --ocr-engine pdfukei-orono-tiny --ocr-model tiny --ocr-version "pdfukei 0.9.7"`。データセット manifest の SHA-256 は d59750d62092496b69ec527a76d3b5bb487515b1a632e95700a0a0b4871b2583。

| 手法 | CER（macro） | WER（行） | 挿入/1000 | 置換/1000 | illum-noise の CER | second-order-mid の CER |
| --- | --- | --- | --- | --- | --- | --- |
| identity | 0.0613 | 0.433 | 13.5 | 20.9 | 0.0179 | 0.1048 |
| unsharp | 0.0657 | 0.472 | 17.9 | 32.9 | 0.0417 | 0.0898 |

unsharp は second-order-mid で CER を下げ、illum-noise では上げた。劣化の種類で効き方が逆になるため、ファミリ別の報告が必要。各ファミリ 4 ページで、差の有意性は未検証。

### 画像・字形・保護の指標
- データ: `docres generate --seed 0 --train 8 --val 8 --test 4 --size 620 877`、評価は val（劣化ファミリ illum-noise と second-order-mid、各 4 ページ）。
- 環境: Python 3.12.11、Pillow 11.3.0、NumPy 2.3.1。

| 手法 | カウンタ保持率 | ダクテン等保持率 | 輝度差 | PSNR | SSIM |
| --- | --- | --- | --- | --- | --- |
| identity | 1 | 0.628 | 0.0411 | 20.88 | 0.6415 |
| unsharp | 0.958 | 0.692 | 0.0446 | 20.17 | 0.4613 |

val に二次劣化（ぼけを含む）を入れたことで、字形指標が飽和せず手法間の差が出る。unsharp はダクテン等の保持率を上げる一方、カウンタ保持率を下げ、SSIM も下げた。単一の指標では優劣を断定できない例になっている。ページ数が少ないため、差の有意性は未検証。

## 未実施（DoD の残り）
- PBI-15 `--enhance-text`（複数 strength）の古典ベースライン。インストール済みの pdfukei 0.9.7 にはこのオプションが無い。対応版のバイナリが用意でき、出力 PDF を画像へ戻す手段（PDF の画像化）が決まれば、`--method-dir` で評価できる。
- `orono-tiny` 以外の OCR（NDLOCR-Lite、PaddleOCR、Tesseract）の併記。
- `--release` 計測としての CPU 時間と RSS の本計測。現状の `peak_rss_kb` はハーネスプロセス全体の値。
- 既存 `compute_cer` との整合確認（本リポジトリに無いため、定義を README に明文化した）。

## 次の着手可否
PBI-23 に着手可能。`--enhance-text` のベースラインは、対応版の pdfukei が用意でき次第この結果メモに追記する。
