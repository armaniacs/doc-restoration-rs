# Product Backlog (`doc-restoration-rs`)

本ディレクトリは [2026-12-23 人間目視主軸・文字優先・CLI/GUI 同梱 設計書](../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)（現行正本）、[ラウンド 1 研究開発計画](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)、および [研究ラウンド台帳](2026-12-20-00-backlog-license-clean-document-restoration-research.md) を縦切り（Vertical Slice）・BDD 受入シナリオ・Outside-In TDD 戦略つきで分解した PBI 台帳です。各 PBI は `pbi-create-bdd` 規約に従います。

ラウンド 1（PBI-21〜24、28〜30）では合成ベンチマーク・評価ハーネス・軽量 1x 試作・OCR 基準の本評価まで完了し、候補 `w24aug` は OCR 基準ゲート未達で不採用となりました。2026-12-23 より原点に戻り、**主目的を人間目視での印刷物品質へ置き直し、CLI・GUI を立ち上げたラウンド 2（PBI-34〜37）および PBI-25（`v0.1.0`〜`v0.2.0` 公開）はすべて完了** しています。`pdfukei` 側の製品統合（PBI-26）は [pdfukei リポジトリ](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-26-backlog-pdfukei-learned-restoration-integration.md) で追跡し、**`pdfukei` 0.10.0 以降**に導入します（0.9.9 には含めない）。

## ラウンド 2 アクティブバックログ（現行主シーケンス）

| 順序 | ファイル | 概要 | 種別 | 依存 | SP | 状態 |
|---|---|---|---|---|---|---|
| 1 | [2026-12-23-34-backlog-workspace-core-text-first-restoration-lib.md](2026-12-23-34-backlog-workspace-core-text-first-restoration-lib.md) | Cargo Workspace と純 Rust コアライブラリ `doc-restoration` 先行構築（1x/2x・印刷物調古典・文字優先マスク＋フェザー合成・ローカル ONNX） | backlog | なし | 5 | **完了**（[結果メモ](2026-12-23-34-backlog-workspace-core-text-first-restoration-lib-results.md)） |
| 2 | [2026-12-23-35-backlog-pure-rust-pdf-image-cli.md](2026-12-23-35-backlog-pure-rust-pdf-image-cli.md) | 純 Rust PDF/JPEG/PNG パイプラインと CLI（共有アプリ層、`restore`/`compare`/`inspect`、2x 物理寸法維持 PDF 再構成） | backlog | PBI-34 | 5 | **完了**（[結果メモ](2026-12-23-35-backlog-pure-rust-pdf-image-cli-results.md)） |
| 3 | [2026-12-23-36-backlog-tauri-visual-evaluation-gui.md](2026-12-23-36-backlog-tauri-visual-evaluation-gui.md) | Tauri v2 目視評価デスクトップ GUI（D&D・A/B 分割/並列/マスク表示・物理同期ズーム・書き出し・配布基盤） | backlog | PBI-35 | 8 | **完了**（[結果メモ](2026-12-23-36-backlog-tauri-visual-evaluation-gui-results.md)） |
| 4 | [2026-12-23-37-backlog-print-like-1x-2x-text-first-model.md](2026-12-23-37-backlog-print-like-1x-2x-text-first-model.md) | 印刷物品質・文字優先の 1x/2x モデル再設計・学習・人間目視評価（OCR/H3/保護指標は自動安全ガード併用） | backlog | PBI-34, PBI-35, PBI-36（準備は先行可） | 8 | **DONE（目視 go）**（[結果メモ](2026-12-23-37-backlog-print-like-1x-2x-text-first-model-results.md)） |
| 連携 | [2026-12-20-31-backlog-region-limited-and-vertical-text-path.md](2026-12-20-31-backlog-region-limited-and-vertical-text-path.md) | 文字優先領域検出の高度化と縦書き経路の検証（中核拡張へ格上げ） | backlog | PBI-34, PBI-37 連携 | 4 | **実施済み（full_page 維持・回転不採用）**（[結果メモ](2026-12-20-31-backlog-region-limited-and-vertical-text-path-results.md)） |
| 連携 | [2026-12-20-32-backlog-rights-clean-real-capture-eval-set.md](2026-12-20-32-backlog-rights-clean-real-capture-eval-set.md) | 権利クリーンな小規模実写目視評価セット | backlog | PBI-21, PBI-22（PBI-36 GUI と連携） | 3 | **ハーネス整備済（実写 N/A）**（[結果メモ](2026-12-20-32-backlog-rights-clean-real-capture-eval-set-results.md)） |
| 5 | [2026-12-20-25-backlog-independent-rust-restoration-library.md](2026-12-20-25-backlog-independent-rust-restoration-library.md) | 独立 Rust ライブラリ `doc-restoration` の公開仕上げ（crates.io・公式モデルマニフェスト・ベンチ・`pdfukei` 連携。先行構築は PBI-34 へ分離） | backlog | PBI-34, PBI-37 目視 go | 5 | **DONE（`v0.2.0` 公開済み）**（[結果メモ](2026-12-20-25-backlog-independent-rust-restoration-library-results.md)） |
| 6 | [2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s.md](2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s.md) | 外部ゼロショットベンチマーク整備（PubLayNet 実測・Manga109-s ローカルハーネス） | backlog | PBI-25 | 3 | **PubLayNet 実測済 / Manga109-s ハーネス整備済**（[結果メモ](2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s-results.md)） |
| 任意 | [2026-12-20-33-backlog-inference-backend-comparison-spike.md](2026-12-20-33-backlog-inference-backend-comparison-spike.md) | 推論バックエンド比較スパイク（低優先） | backlog | PBI-23, PBI-28 | 3 | 任意・低優先 |
| 任意 | [2026-12-20-27-backlog-optional-research-dissemination.md](2026-12-20-27-backlog-optional-research-dissemination.md) | 研究成果の発信（任意・学会発表／技術記事／論文ドラフト） | backlog | PBI-25 完了後・価値ある成果とオーナー希望がある場合のみ | 3 | 任意・ON HOLD（主シーケンス外） |

## 次期目標（v0.3.0 候補）

- 未昇格の `v0.2.0-rc` マルチスケール 2x 候補（[`docs/eval/2026-12-25-v0.2.0-rc-2x-multiscale-eval.md`](../docs/eval/2026-12-25-v0.2.0-rc-2x-multiscale-eval.md)）の目視判定と、保護領域 PSNR・網掛け粒状感を両立させる再学習
- `hal-utokyo/Manga109-s` 承認取得後のゼロショット外部ベンチマーク実測（PBI-38 継続）

## ラウンド 1（完了・基盤資産として維持）

| 順序 | ファイル | 概要 | 種別 | 依存 | SP | 状態 |
|---|---|---|---|---|---|---|
| 1 | [2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark.md](2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark.md) | 権利明確な合成日本語文書ベンチマーク生成器とライセンス台帳 | backlog | なし | 5 | 実装済み（[結果メモ](2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark-results.md)） |
| 2 | [2026-12-20-22-backlog-document-restoration-evaluation-harness.md](2026-12-20-22-backlog-document-restoration-evaluation-harness.md) | 文書復元の評価ハーネスと古典ベースライン計測 | backlog | PBI-21 | 5 | 実装済み・実 OCR ベースライン取得済み（enhance-text は未）（[結果メモ](2026-12-20-22-backlog-document-restoration-evaluation-harness-results.md)） |
| 3 | [2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype.md](2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype.md) | 権利クリーン軽量モデルの学習・ONNX 変換・`tract-onnx` CPU ゲート | backlog | PBI-21, PBI-22 | 8 | 実施済み・品質ゲート未達で no-go（[結果メモ](2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype-results.md)） |
| 4 | [2026-12-20-24-backlog-document-restoration-full-evaluation.md](2026-12-20-24-backlog-document-restoration-full-evaluation.md) | 本評価・アブレーション・保護/人手評価・再現成果物 | backlog | PBI-21〜23 | 5 | 完了（候補不採用、[結果メモ](2026-12-20-24-backlog-document-restoration-full-evaluation-results.md)） |
| 並行 | [2026-12-20-28-backlog-external-literature-license-survey.md](2026-12-20-28-backlog-external-literature-license-survey.md) | 外部文献・ライセンスの一次調査（deep-research 委託）。調査メモの裏取り | backlog | なし（21 と並行可） | 2 | DONE（[レポート](../docs/research/2026-12-20-external-literature-license-survey.md)） |
| 拡張 | [2026-12-20-29-backlog-second-order-degradation-sinc.md](2026-12-20-29-backlog-second-order-degradation-sinc.md) | 二次劣化と sinc フィルタによる劣化パイプライン拡張 | backlog | PBI-21, PBI-28 | 2 | 実装済み・定量化は PBI-23 以降（[結果メモ](2026-12-20-29-backlog-second-order-degradation-sinc-results.md)） |
| 拡張 | [2026-12-20-30-backlog-text-prior-stroke-loss-ablation.md](2026-12-20-30-backlog-text-prior-stroke-loss-ablation.md) | 認識事前知識・ストローク補助損失のアブレーション（学習時のみ） | backlog | PBI-23, PBI-28 | 4 | 実施済み（構造系補助損失、[結果メモ](2026-12-20-30-backlog-text-prior-stroke-loss-ablation-results.md)） |

## 参考

- [2026-12-23 設計書（人間目視主軸・文字優先・CLI/GUI 同梱）](../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)
- [ラウンド 1 研究計画書（2026-12-20）](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)
- [研究ラウンド台帳](2026-12-20-00-backlog-license-clean-document-restoration-research.md)
- [調査メモ: 日本語文字超解像とRust実装調査](../docs/research/日本語文字超解像とRust実装調査.md)
- [外部文献・ライセンス調査レポート（PBI-28）](../docs/research/2026-12-20-external-literature-license-survey.md)
