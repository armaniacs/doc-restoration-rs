# Product Backlog (`doc-restoration-rs`)

本ディレクトリは [研究開発計画](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md) と [研究ラウンド台帳](2026-12-20-00-backlog-license-clean-document-restoration-research.md) を縦切り（Vertical Slice）・BDD 受入シナリオ・Outside-In TDD 戦略つきで分解した PBI 台帳です。各 PBI は `pbi-create-bdd` 規約に従います。

現在は初期計画段階で、実装は未着手です。PBI-28（外部文献・ライセンスの一次調査）と PBI-24（test split 本評価・再現マニフェスト）は完了しました。PBI-24 の本評価では候補 `w24aug` が不採用となり、PBI-25（独立 Rust ライブラリ公開）と PBI-26（`pdfukei` 統合）はオーナー判断まで着手しません。`pdfukei` 側の製品統合（PBI-26）は [pdfukei リポジトリ](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-26-backlog-pdfukei-learned-restoration-integration.md) で追跡し、**`pdfukei` 0.10.0 以降**に導入します（0.9.9 には含めない）。

## アクティブバックログ

| 順序 | ファイル | 概要 | 種別 | 依存 | SP | 状態 |
|---|---|---|---|---|---|---|
| 1 | [2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark.md](2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark.md) | 権利明確な合成日本語文書ベンチマーク生成器とライセンス台帳 | backlog | なし | 5 | 実装済み（[結果メモ](2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark-results.md)） |
| 2 | [2026-12-20-22-backlog-document-restoration-evaluation-harness.md](2026-12-20-22-backlog-document-restoration-evaluation-harness.md) | 文書復元の評価ハーネスと古典ベースライン計測 | backlog | PBI-21 | 5 | 実装済み・実 OCR ベースライン取得済み（enhance-text は未）（[結果メモ](2026-12-20-22-backlog-document-restoration-evaluation-harness-results.md)） |
| 3 | [2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype.md](2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype.md) | 権利クリーン軽量モデルの学習・ONNX 変換・`tract-onnx` CPU ゲート | backlog | PBI-21, PBI-22 | 8 | 実施済み・品質ゲート未達で no-go（[結果メモ](2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype-results.md)） |
| 4 | [2026-12-20-24-backlog-document-restoration-full-evaluation.md](2026-12-20-24-backlog-document-restoration-full-evaluation.md) | 本評価・アブレーション・保護/人手評価・再現成果物 | backlog | PBI-21〜23 | 5 | 完了（候補不採用、[結果メモ](2026-12-20-24-backlog-document-restoration-full-evaluation-results.md)） |
| 5 | [2026-12-20-25-backlog-independent-rust-restoration-library.md](2026-12-20-25-backlog-independent-rust-restoration-library.md) | 独立 Rust ライブラリ `doc-restoration` の公開 | backlog | PBI-23・24 go | 5 | HOLD（PBI-24 不採用・オーナー判断待ち） |
| 並行 | [2026-12-20-28-backlog-external-literature-license-survey.md](2026-12-20-28-backlog-external-literature-license-survey.md) | 外部文献・ライセンスの一次調査（deep-research 委託）。調査メモの裏取り | backlog | なし（21 と並行可） | 2 | DONE（[レポート](../docs/research/2026-12-20-external-literature-license-survey.md)） |
| 拡張 | [2026-12-20-29-backlog-second-order-degradation-sinc.md](2026-12-20-29-backlog-second-order-degradation-sinc.md) | 二次劣化と sinc フィルタによる劣化パイプライン拡張 | backlog | PBI-21, PBI-28 | 2 | 実装済み・定量化は PBI-23 以降（[結果メモ](2026-12-20-29-backlog-second-order-degradation-sinc-results.md)） |
| 拡張 | [2026-12-20-30-backlog-text-prior-stroke-loss-ablation.md](2026-12-20-30-backlog-text-prior-stroke-loss-ablation.md) | 認識事前知識・ストローク補助損失のアブレーション（学習時のみ） | backlog | PBI-23, PBI-28 | 4 | READY（23 後） |
| 拡張 | [2026-12-20-31-backlog-region-limited-and-vertical-text-path.md](2026-12-20-31-backlog-region-limited-and-vertical-text-path.md) | 領域限定適用と縦書き経路の検証 | backlog | PBI-22, PBI-23, PBI-28 | 4 | READY（23 後） |
| 拡張 | [2026-12-20-32-backlog-rights-clean-real-capture-eval-set.md](2026-12-20-32-backlog-rights-clean-real-capture-eval-set.md) | 権利クリーンな小規模実写評価セット | backlog | PBI-21, PBI-22 | 3 | READY（22 後） |
| 任意 | [2026-12-20-33-backlog-inference-backend-comparison-spike.md](2026-12-20-33-backlog-inference-backend-comparison-spike.md) | 推論バックエンド比較スパイク（低優先） | backlog | PBI-23, PBI-28 | 3 | 任意・低優先 |
| 任意 | [2026-12-20-27-backlog-optional-research-dissemination.md](2026-12-20-27-backlog-optional-research-dissemination.md) | 研究成果の発信（任意・学会発表／技術記事／論文ドラフト） | backlog | PBI-25 完了後・価値ある成果とオーナー希望がある場合のみ | 3 | 任意・ON HOLD（主シーケンス外） |

## 参考

- [研究計画書](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)
- [研究ラウンド台帳](2026-12-20-00-backlog-license-clean-document-restoration-research.md)
- [調査メモ: 日本語文字超解像とRust実装調査](../docs/research/日本語文字超解像とRust実装調査.md)
- [外部文献・ライセンス調査レポート（PBI-28）](../docs/research/2026-12-20-external-literature-license-survey.md)
