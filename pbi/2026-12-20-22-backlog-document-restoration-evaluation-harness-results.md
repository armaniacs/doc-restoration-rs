# PBI-22 結果メモ: 評価ハーネス

## 実装状況
- 実装: `research/doc-restoration/docres/metrics.py`、`evaluate.py`、`docres evaluate` コマンド。定義は README の「評価指標」に固定した。
- 検証: 研究用テスト 112 件が全件パス（指標の既知サンプル、集計、ハーネス、失敗系）。失敗時にレポートが残らないこと、test split の封印、回転した劣化の参照補正を含む。

## 初期ベースライン（OCR 未接続）
OCR は `stub-reference`（正解を返すテスト専用の代用）なので、CER、WER、ハルシネーションの値は意味を持たない。以下は画像・字形・保護の指標のみ。

- データ: `docres generate --seed 0 --train 8 --val 8 --test 4 --size 620 877`、評価は val（劣化ファミリ illum-noise、8 ページ）。
- 環境: Python 3.12.11、Pillow 11.3.0、NumPy 2.3.1。

| 手法 | カウンタ保持率 | ダクテン等保持率 | 輝度差 | PSNR | SSIM |
| --- | --- | --- | --- | --- | --- |
| identity | 1 | 0.9913 | 0.0850 | 18.75 | 0.5582 |
| unsharp | 1 | 0.9913 | 0.0908 | 16.71 | 0.3309 |

val は照明ムラとノイズのみで、字形が潰れる劣化を含まない。そのため字形指標はほぼ飽和しており、手法間の差を判別できない。学習モデルの比較には、ぼけと低解像度を含むファミリ（train にある blur-lowres など）を val に含める設計の見直しが必要になる。

## 未実施（DoD の残り）
- 実 OCR（`orono-tiny` など）での CER、WER、ハルシネーションの実測。OCR ラッパーの用意と、ビルド済み `pdfukei` が必要。
- PBI-15 `--enhance-text`（複数 strength）の古典ベースライン。`pdfukei` の出力を `--method-dir` で評価できる。
- `--release` 計測としての CPU 時間と RSS の本計測。現状の `peak_rss_kb` はハーネスプロセス全体の値。
- 既存 `compute_cer` との整合確認（本リポジトリに無いため、定義を README に明文化した）。

## 次の着手可否
PBI-29（二次劣化と sinc）に着手可能。PBI-23 は上記の実 OCR ベースラインと val の設計見直し後。
