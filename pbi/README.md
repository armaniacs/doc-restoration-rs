# Product Backlog (`doc-restoration-rs`)

本ディレクトリは [研究開発計画](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md) と [研究ラウンド台帳](2026-12-20-00-backlog-license-clean-document-restoration-research.md) を縦切り（Vertical Slice）・BDD 受入シナリオ・Outside-In TDD 戦略つきで分解した PBI 台帳です。各 PBI は `pbi-create-bdd` 規約に従います。

現在は初期計画段階で、実装は未着手です。`pdfukei` 側の製品統合（PBI-26）は [pdfukei リポジトリ](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-26-backlog-pdfukei-learned-restoration-integration.md) で追跡します。

## アクティブバックログ

| 順序 | ファイル | 概要 | 種別 | 依存 | SP | 状態 |
|---|---|---|---|---|---|---|
| 1 | [2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark.md](2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark.md) | 権利明確な合成日本語文書ベンチマーク生成器とライセンス台帳 | backlog | なし | 5 | READY |
| 2 | [2026-12-20-22-backlog-document-restoration-evaluation-harness.md](2026-12-20-22-backlog-document-restoration-evaluation-harness.md) | 文書復元の評価ハーネスと古典ベースライン計測 | backlog | PBI-21 | 5 | READY（21 後） |
| 3 | [2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype.md](2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype.md) | 権利クリーン軽量モデルの学習・ONNX 変換・`tract-onnx` CPU ゲート | backlog | PBI-21, PBI-22 | 8 | READY（21・22 後） |
| 4 | [2026-12-20-24-backlog-document-restoration-full-evaluation.md](2026-12-20-24-backlog-document-restoration-full-evaluation.md) | 本評価・アブレーション・保護/人手評価・再現成果物 | backlog | PBI-21〜23 | 5 | READY（21〜23 後） |
| 5 | [2026-12-20-25-backlog-independent-rust-restoration-library.md](2026-12-20-25-backlog-independent-rust-restoration-library.md) | 独立 Rust ライブラリ `doc-restoration` の公開 | backlog | PBI-23・24 go | 5 | READY（24 の go 判定後） |
| 任意 | [2026-12-20-27-backlog-optional-research-dissemination.md](2026-12-20-27-backlog-optional-research-dissemination.md) | 研究成果の発信（任意・学会発表／技術記事／論文ドラフト） | backlog | PBI-25 完了後・価値ある成果とオーナー希望がある場合のみ | 3 | 任意・ON HOLD（主シーケンス外） |

## 参考

- [研究計画書](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)
- [研究ラウンド台帳](2026-12-20-00-backlog-license-clean-document-restoration-research.md)
- [調査メモ: 日本語文字超解像とRust実装調査](../docs/research/日本語文字超解像とRust実装調査.md)
