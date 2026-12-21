# PBI-22 結果メモ: 評価ハーネス

## 実装状況
- 実装: `research/doc-restoration/docres/metrics.py`、`evaluate.py`、`docres evaluate` コマンド。定義は README の「評価指標」に固定した。
- 検証: 研究用テスト 112 件が全件パス（指標の既知サンプル、集計、ハーネス、失敗系）。失敗時にレポートが残らないこと、test split の封印、回転した劣化の参照補正を含む。

## 初期ベースライン（OCR 未接続）
OCR は `stub-reference`（正解を返すテスト専用の代用）なので、CER、WER、ハルシネーションの値は意味を持たない。以下は画像・字形・保護の指標のみ。

- データ: `docres generate --seed 0 --train 8 --val 8 --test 4 --size 620 877`、評価は val（劣化ファミリ illum-noise と second-order-mid、各 4 ページ）。
- 環境: Python 3.12.11、Pillow 11.3.0、NumPy 2.3.1。

| 手法 | カウンタ保持率 | ダクテン等保持率 | 輝度差 | PSNR | SSIM |
| --- | --- | --- | --- | --- | --- |
| identity | 1 | 0.628 | 0.0411 | 20.88 | 0.6415 |
| unsharp | 0.958 | 0.692 | 0.0446 | 20.17 | 0.4613 |

val に二次劣化（ぼけを含む）を入れたことで、字形指標が飽和せず手法間の差が出る。unsharp はダクテン等の保持率を上げる一方、カウンタ保持率を下げ、SSIM も下げた。単一の指標では優劣を断定できない例になっている。ページ数が少ないため、差の有意性は未検証。

## 未実施（DoD の残り）
- 実 OCR（`orono-tiny` など）での CER、WER、ハルシネーションの実測。OCR ラッパーの用意と、ビルド済み `pdfukei` が必要。
- PBI-15 `--enhance-text`（複数 strength）の古典ベースライン。`pdfukei` の出力を `--method-dir` で評価できる。
- `--release` 計測としての CPU 時間と RSS の本計測。現状の `peak_rss_kb` はハーネスプロセス全体の値。
- 既存 `compute_cer` との整合確認（本リポジトリに無いため、定義を README に明文化した）。

## 次の着手可否
PBI-23 は上記の実 OCR ベースライン後に着手する。
