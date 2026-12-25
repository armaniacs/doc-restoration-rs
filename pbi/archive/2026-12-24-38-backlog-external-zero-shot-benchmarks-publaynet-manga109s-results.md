# PBI-38 結果メモ: 外部ゼロショットベンチマーク（PubLayNet + Manga109-s）

日付: 2026-12-24

## 実施内容

1. 設計書・PBI 作成:
   - [2026-12-24-external-benchmark-publaynet-manga109s-design.md](../../docs/superpowers/specs/2026-12-24-external-benchmark-publaynet-manga109s-design.md)
   - [2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s.md](2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s.md)
2. 外部ゼロショット評価ハーネス実装（stdlib + `numpy` + `pillow` のみ、`python -W error` 警告ゼロ）:
   - `research/doc-restoration/docres/external_bench.py`: `ensure_external_dir`、`fetch_publaynet_validation`、`load_publaynet_samples`、`load_manga109s_samples`（`--ack-manga109s-license` 必須・巻あたり 20% 未満上限）、`degrade_for_zero_shot`（偶数クロップ + 決定論的劣化 + `Image.BOX` 2x2 平均）、`score_page`（`text` / `protected` 分離・`<frame>` から `<text>` 除外・`invented_chroma_mae`）、`cli_restorer`、`evaluate_external_benchmark`
   - `research/doc-restoration/docres/cli.py`: `docres external-bench`（`fetch-publaynet`, `eval-publaynet`, `eval-manga109s`）追加
   - `research/doc-restoration/tests/test_external_bench.py`: オフライン単体・統合テスト 7 件追加（`make ci` 計 236 テスト OK）
3. PubLayNet `validation` 20 頁のゼロショット実測（リポジトリ外 `/tmp/docres-external-bench/`）:
   - 詳細レポート: [docs/eval/2026-12-24-external-zero-shot-publaynet-v0.1.0.md](../../docs/eval/2026-12-24-external-zero-shot-publaynet-v0.1.0.md)
   - `onnx-1x-aux-fp`: SSIM **0.8139**、文字背景 MAE **10.68**、保護 PSNR **20.87 dB**、保護輝度差 **0.0152**、人工彩色 MAE **0.01**（全 7 方式中、背景・保護・SSIM 最良）。
   - `onnx-2x-fp/tf`: `306x396` 相当の極小英字 LR で PSNR `15.09 / 15.07 dB`・文字インク MAE `73.33` と明確なドメインギャップを確認（人工彩色 MAE は `0.00 / 0.02` で色転びなし）。
4. GitHub Pages 反映:
   - `site/eval.html` 第 5 節へ実測表・正直なドメインギャップ解説・Manga109-s 1 コマンド手順を掲載。
   - `site/index.html` ロードマップ項目 6 を更新。

## 残課題

- Manga109-s の実データ評価は、オーナーによる Hugging Face `hal-utokyo/Manga109-s` 承認・ローカル展開後に上記 1 コマンドで実施する（リポジトリには画像・重みを一切同梱しない）。
