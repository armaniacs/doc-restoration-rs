# Product Backlog (`doc-restoration-rs`)

本ディレクトリは [2026-12-23 人間目視主軸・文字優先・CLI/GUI 同梱 設計書](../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)（現行正本）、[ラウンド 1 研究開発計画](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)、および [研究ラウンド台帳](2026-12-20-00-backlog-license-clean-document-restoration-research.md) を縦切り（Vertical Slice）・BDD 受入シナリオ・Outside-In TDD 戦略つきで分解した PBI 台帳です。各 PBI は `pbi-create-bdd` 規約に従います。

完了済み PBI と結果メモ（`-results.md`）のアーカイブ先は `pbi/archive/` です。ラウンド 1（PBI-21〜24、28〜30）およびラウンド 2（PBI-34〜37、31、32、25、38）の全 15 件は `pbi/archive/` へアーカイブ済みです。`pdfukei` 側の製品統合（PBI-26）は [pdfukei リポジトリ](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-26-backlog-pdfukei-learned-restoration-integration.md) で追跡します（`pdfukei` 0.10.0 以降）。

## 進行中・未着手バックログ（RICE 順）

| RICE | ファイル | 概要 | 種別 | 依存 | SP | 状態 |
|---:|---|---|---|---|---:|---|
| 参考 6.83 | [2026-12-20-27-backlog-optional-research-dissemination.md](2026-12-20-27-backlog-optional-research-dissemination.md) | 研究成果の発信（任意・学会発表／技術記事／論文ドラフト） | backlog | PBI-25 完了後・価値ある成果とオーナー希望がある場合のみ | 3 | 任意・ON HOLD（主シーケンス外） |
| 0.67 | [2026-12-20-33-backlog-inference-backend-comparison-spike.md](2026-12-20-33-backlog-inference-backend-comparison-spike.md) | 推論バックエンド比較スパイク（低優先） | backlog | PBI-23, PBI-28 | 3 | 任意・低優先 |

### 次ラウンド（2026-12-31 RICE 起票）

PBI-45 のなぜなぜ分析 30x3（[アーカイブ](archive/2026-12-29-45-backlog-why-why-analysis-30x3-round2.md)）で導出した候補。共通根因は (A) f32 プレーン間のメモリトラフィック（cold DRAM 律速）と (B) analysis rest 約 12ms / classical 本体約 10ms の未分解。相対 RICE（R=影響範囲 1-5, I=1-3, C=0-1, E=SP）で順序付け、PBI-46 が他候補を解禁する依存。

| RICE | ファイル | 概要 | 状態 |
|---:|---|---|---|
| 30.0 | [2026-12-31-46-backlog-permanent-stage-profiling.md](archive/2026-12-31-46-backlog-permanent-stage-profiling.md) | ステージ内訳の恒久計測（`profile` feature + `bench_a4 --stages` / `--hash`）と analysis/classical 分解 | 完了（[結果メモ](archive/2026-12-31-46-backlog-permanent-stage-profiling-results.md)） |
| 19.0 | [2026-12-31-47-backlog-identity-bilinear-fast-path.md](archive/2026-12-31-47-backlog-identity-bilinear-fast-path.md) | 1x 恒等 BilinearMap の直接参照 fast path（whiten/snap） | 完了・採用（[結果メモ](archive/2026-12-31-47-backlog-identity-bilinear-fast-path-results.md)） |
| - | [2026-12-31-48-backlog-rgb-blur-fusion.md](archive/2026-12-31-48-backlog-rgb-blur-fusion.md) | RGB 展開と box blur の融合（analysis.blurred_rgb） | **不採用**（実測 5.93→7.96ms 悪化。[結果メモ](archive/2026-12-31-48-backlog-rgb-blur-fusion-results.md)） |
| - | [2027-01-01-50-backlog-box-blur-fused-bands.md](archive/2027-01-01-50-backlog-box-blur-fused-bands.md) | box_blur の水平・垂直パス融合（band-local 水平バッファ） | **不採用**（並列 1.47→1.51〜1.62ms 悪化。[結果メモ](archive/2027-01-01-50-backlog-box-blur-fused-bands-results.md)） |
| - | [2027-01-01-52-backlog-reuse-despeckle-paper-bg.md](archive/2027-01-01-52-backlog-reuse-despeckle-paper-bg.md) | despeckle と classical の紙地背景推定の重複削減（未変更時のみ再利用） | 完了・採用（命令数 -6.7%、1x 中央値 80.05→75.45ms。[結果メモ](archive/2027-01-01-52-backlog-reuse-despeckle-paper-bg-results.md)） |
| - | [2027-01-01-51-backlog-dilate-small-vectorizable.md](archive/2027-01-01-51-backlog-dilate-small-vectorizable.md) | dilate 小半径カーネル（r=1..=3）のベクトル化可能化 | 完了・採用（1x 86.0→79.3ms、-7.8%。[結果メモ](archive/2027-01-01-51-backlog-dilate-small-vectorizable-results.md)） |

### 次ラウンド（2027-01-03 Checking Team レビュー残課題と性能候補）

[2027-01-02 レビュー結果](../plans/2027-01-02-1908-review-classical-perf-round3.md) の Low 残課題と、[性能改善技術調査](../docs/research/2027-01-02-performance-techniques-survey.md) の未解決候補から起票。相対 RICE（R=影響範囲 1-5, I=1-3, C=0-1, E=SP）順。

| RICE | ファイル | 概要 | 種別 | E |
|---:|---|---|---|---:|
| 7.2 | [2027-01-03-56-backlog-golden-parity-matrix.md](2027-01-03-56-backlog-golden-parity-matrix.md) | 複数フィクスチャの golden SHA-256 パリティ回帰テスト | backlog | 1 |
| 5.4 | [2027-01-03-57-backlog-binary-plane-invariant.md](2027-01-03-57-backlog-binary-plane-invariant.md) | 二値プレーン不変条件の実行時検証と契約明文化 | backlog | 1 |
| 2.4 | [2027-01-03-58-backlog-fullres-bilinear-hoist.md](2027-01-03-58-backlog-fullres-bilinear-hoist.md) | `analysis.fullres.pass` の BilinearMap サンプリング最適化 | backlog | 1 |
| 2.1 | [2027-01-03-59-backlog-whiten-snap-pointwise.md](2027-01-03-59-backlog-whiten-snap-pointwise.md) | `whiten` / `snap` 点演算パスの個別最適化 | backlog | 2 |
| 2.0 | [2027-01-03-60-backlog-box-blur-horizontal-simd-spike.md](2027-01-03-60-backlog-box-blur-horizontal-simd-spike.md) | 水平 box blur の 8 行 ILP / 明示 SIMD 比較スパイク | backlog | 2 |
| 1.8 | [2027-01-03-61-backlog-ilp-combinator-dedup.md](2027-01-03-61-backlog-ilp-combinator-dedup.md) | 4 行 ILP と並列コンビネータの定型重複整理 | backlog | 1 |
| 1.2 | [2027-01-03-62-backlog-scratch-plane-pool-spike.md](2027-01-03-62-backlog-scratch-plane-pool-spike.md) | scratch プレーン再利用（プール）の安全な設計評価 | backlog | 2 |

なお、GUI 実機での体感確認（実スキャン 150dpi / 300dpi、PBI-44 の Gate 1 代替の宿題）が未実施。e2e-gui smoke タイムアウトの切り分けは 2026-12-30 に完了（[PBI-44 結果メモの追記](archive/2026-12-29-44-backlog-dilate-vertical-pass-allocation-results.md)）: 負荷下で WKWebView のメッセージ配送が非決定的に停滞する環境起因で、watchdog 300 秒化と e2e スクリプトの高負荷スキップ / 失敗時リトライで緩和済み。

## 次期目標（次期モデル候補）

- 未昇格の `v0.2.0-rc` マルチスケール 2x 候補（[`docs/eval/2026-12-25-v0.2.0-rc-2x-multiscale-eval.md`](../docs/eval/2026-12-25-v0.2.0-rc-2x-multiscale-eval.md)）の目視判定と、保護領域 PSNR・網掛け粒状感を両立させる再学習
- `hal-utokyo/Manga109-s` 承認取得後のゼロショット外部ベンチマーク実測（PBI-38 継続）

## アーカイブ履歴（`pbi/archive/`）

### 性能改善ラウンド 3（2027-01-02）

技術調査: [性能改善技術調査](../docs/research/2027-01-02-performance-techniques-survey.md)、実測記録: [2027-01-02 性能改善ラウンド 3](../docs/eval/2027-01-02-classical-perf-round3.md)。1x 交互 A/B 中央値（4 ラウンド、除外なし、全ラウンド改善）73.76ms -> 59.70ms（約 -19.1%）、2x 52.46ms -> 47.16ms（約 -10.1%）、1x 命令数 -14.3%、peak RSS 約 -16.6%。出力 SHA-256 は 1x/2x/800x600・threads=0/1 とも完全一致。

| 順序 | PBI | 概要 | 結果メモ / 状態 |
|---|---|---|---|
| 1 | [PBI-53](archive/2027-01-02-53-backlog-binary-morphology-and-run-labeling.md) | 二値モルフォロジーの 64 bit ビットセット化（並列ゲート修正含む）とラン直接ラベリング | 完了・採用（[結果メモ](archive/2027-01-02-53-backlog-binary-morphology-and-run-labeling-results.md)） |
| 2 | [PBI-54](archive/2027-01-02-54-backlog-horizontal-ilp-and-divmod-removal.md) | box blur / VHG 水平パスの 4 行 ILP、画素ループの除算・剰余除去、1x clone 削減 | 完了・採用（[結果メモ](archive/2027-01-02-54-backlog-horizontal-ilp-and-divmod-removal-results.md)） |
| 3 | [PBI-55](archive/2027-01-02-55-backlog-fused-rgb-blur-chroma.md) | RGB blur 垂直パスと chroma 点演算の融合、ht_core f32 プレーン廃止 | 完了・採用（[結果メモ](archive/2027-01-02-55-backlog-fused-rgb-blur-chroma-results.md)） |

- 不採用: whiten + blend + snap の 1 パス融合（wall 並列 +2.6% / 逐次 +7%）、classical fine_blur 垂直 + sharpen_out 融合（wall +1.8%）、小半径 dilate のリングバッファ化（有意差なし）。詳細は [PBI-55 結果メモ](archive/2027-01-02-55-backlog-fused-rgb-blur-chroma-results.md)。
- `profile` ステージ名変更: `analysis.blurred_rgb` + `analysis.chroma_pointwise` -> `analysis.blurred_rgb_chroma`（内側に `analysis.blurred_rgb_vertical`）、`analysis.ht_core_f32` は削除（CHANGELOG Notes に記載）。

### 機能追加（2027-01-01）

| 順序 | PBI | 概要 | 結果メモ / 状態 |
|---|---|---|---|
| 1 | [PBI-49](archive/2027-01-01-49-backlog-webp-format-support.md) | WebP フォーマット対応（CLI/GUI 入出力、純 Rust `webp-lossy` で lossy 必須、`--webp-quality` 既定 90） | 完了（[結果メモ](archive/2027-01-01-49-backlog-webp-format-support-results.md)） |

### 性能改善ラウンド（2026-12-31）

| 順序 | PBI | 概要 | 結果メモ / 状態 |
|---|---|---|---|
| 1 | [PBI-46](archive/2026-12-31-46-backlog-permanent-stage-profiling.md) | ステージ内訳の恒久計測（`profile` feature + `bench_a4 --stages` / `--hash`）と analysis/classical 分解（1x 90.9ms の内訳を取得、dilate+blur で ~50%） | 完了（[結果メモ](archive/2026-12-31-46-backlog-permanent-stage-profiling-results.md)） |
| 2 | [PBI-47](archive/2026-12-31-47-backlog-identity-bilinear-fast-path.md) | 1x 恒等 BilinearMap の直接参照 fast path（whiten/snap。命令数 -6.1%、出力 SHA-256 完全一致） | 完了・採用（[結果メモ](archive/2026-12-31-47-backlog-identity-bilinear-fast-path-results.md)） |
| 3 | [PBI-48](archive/2026-12-31-48-backlog-rgb-blur-fusion.md) | RGB 展開と box blur の融合（analysis.blurred_rgb の unpack 除去） | **不採用**（実測 5.93→7.96ms 悪化。[結果メモ](archive/2026-12-31-48-backlog-rgb-blur-fusion-results.md)） |

### 性能改善ラウンド（2026-12-29）

| 順序 | PBI | 概要 | 結果メモ / 状態 |
|---|---|---|---|
| 1 | [PBI-44](archive/2026-12-29-44-backlog-dilate-vertical-pass-allocation.md) | dilate 縦方向パスの削減と古典パイプライン高速化（VHG dilate / union-find / 2x 並列リサイズ。1x -23.0% / 2x -54.7%、v0.4.0 で採用） | 完了（[結果メモ](archive/2026-12-29-44-backlog-dilate-vertical-pass-allocation-results.md)） |
| 2 | [PBI-45](archive/2026-12-29-45-backlog-why-why-analysis-30x3-round2.md) | なぜなぜ分析 30x3 ラウンド 2（残存ボトルネックの根因分解と次ラウンド候補） | 分析完了・次ラウンド候補は台帳に反映 |

### コードレビュー改善（2026-12-26）

| 順序 | PBI | 概要 | 結果メモ / 状態 |
|---|---|---|---|
| 1 | [PBI-39](archive/2026-12-26-39-fix-text-mask-single-path.md) | 文字マスク推定の単一経路化と実使用マスクの再利用 | 完了（[結果メモ](archive/2026-12-26-39-fix-text-mask-single-path-results.md)） |
| 2 | [PBI-41](archive/2026-12-26-41-fix-gui-preview-payload-and-cache-budget.md) | GUI プレビューの画像データ境界整理とバイト予算キャッシュ | 完了（[結果メモ](archive/2026-12-26-41-fix-gui-preview-payload-and-cache-budget-results.md)） |
| 3 | [PBI-42](archive/2026-12-26-42-fix-pdf-document-session-page-loading.md) | PDF 文書セッションによる 1 回パース・ページ読込境界 | 完了（[結果メモ](archive/2026-12-26-42-fix-pdf-document-session-page-loading-results.md)） |
| 4 | [PBI-40](archive/2026-12-26-40-fix-config-conversion-and-invariants-dedup.md) | 設定変換・タイル不変条件・画像プリミティブの単一化 | 完了（[結果メモ](archive/2026-12-26-40-fix-config-conversion-and-invariants-dedup-results.md)） |
| 5 | [PBI-43](archive/2026-12-26-43-fix-onnx-model-verify-and-plan-cache-lifecycle.md) | ONNX モデル検証とプランキャッシュのライフサイクル分離 | 完了（[結果メモ](archive/2026-12-26-43-fix-onnx-model-verify-and-plan-cache-lifecycle-results.md)） |

### ラウンド 2（8 件・完了）

| 順序 | PBI | 概要 | 結果メモ / 状態 |
|---|---|---|---|
| 1 | [PBI-34](archive/2026-12-23-34-backlog-workspace-core-text-first-restoration-lib.md) | Cargo Workspace と純 Rust コアライブラリ `doc-restoration` 先行構築 | 完了（[結果メモ](archive/2026-12-23-34-backlog-workspace-core-text-first-restoration-lib-results.md)） |
| 2 | [PBI-35](archive/2026-12-23-35-backlog-pure-rust-pdf-image-cli.md) | 純 Rust PDF/JPEG/PNG パイプラインと CLI | 完了（[結果メモ](archive/2026-12-23-35-backlog-pure-rust-pdf-image-cli-results.md)） |
| 3 | [PBI-36](archive/2026-12-23-36-backlog-tauri-visual-evaluation-gui.md) | Tauri v2 目視評価デスクトップ GUI | 完了（[結果メモ](archive/2026-12-23-36-backlog-tauri-visual-evaluation-gui-results.md)） |
| 4 | [PBI-37](archive/2026-12-23-37-backlog-print-like-1x-2x-text-first-model.md) | 印刷物品質・文字優先の 1x/2x モデル再設計・学習・人間目視評価 | DONE・目視 go（[結果メモ](archive/2026-12-23-37-backlog-print-like-1x-2x-text-first-model-results.md)） |
| 連携 | [PBI-31](archive/2026-12-20-31-backlog-region-limited-and-vertical-text-path.md) | 文字優先領域検出の高度化と縦書き経路の検証 | 実施済み・full_page 維持／回転不採用（[結果メモ](archive/2026-12-20-31-backlog-region-limited-and-vertical-text-path-results.md)） |
| 連携 | [PBI-32](archive/2026-12-20-32-backlog-rights-clean-real-capture-eval-set.md) | 権利クリーンな小規模実写目視評価セット | ハーネス整備済・実写 N/A（[結果メモ](archive/2026-12-20-32-backlog-rights-clean-real-capture-eval-set-results.md)） |
| 5 | [PBI-25](archive/2026-12-20-25-backlog-independent-rust-restoration-library.md) | 独立 Rust ライブラリ `doc-restoration` 公開仕上げ | DONE・`v0.2.0` 公開済み（[結果メモ](archive/2026-12-20-25-backlog-independent-rust-restoration-library-results.md)） |
| 6 | [PBI-38](archive/2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s.md) | 外部ゼロショットベンチマーク整備（PubLayNet 実測・Manga109-s ハーネス） | PubLayNet 実測済／Manga109-s ハーネス整備済（[結果メモ](archive/2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s-results.md)） |

### ラウンド 1（7 件・完了／基盤資産）

| 順序 | PBI | 概要 | 結果メモ / 状態 |
|---|---|---|---|
| 1 | [PBI-21](archive/2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark.md) | 権利明確な合成日本語文書ベンチマーク生成器とライセンス台帳 | 実装済み（[結果メモ](archive/2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark-results.md)） |
| 2 | [PBI-22](archive/2026-12-20-22-backlog-document-restoration-evaluation-harness.md) | 文書復元の評価ハーネスと古典ベースライン計測 | 実装済み・enhance-text 未実施（[結果メモ](archive/2026-12-20-22-backlog-document-restoration-evaluation-harness-results.md)） |
| 3 | [PBI-23](archive/2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype.md) | 権利クリーン軽量モデルの学習・ONNX 変換・`tract-onnx` CPU ゲート | 実施済み・品質ゲート未達 no-go（[結果メモ](archive/2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype-results.md)） |
| 4 | [PBI-24](archive/2026-12-20-24-backlog-document-restoration-full-evaluation.md) | 本評価・アブレーション・保護/人手評価・再現成果物 | 完了・候補不採用（[結果メモ](archive/2026-12-20-24-backlog-document-restoration-full-evaluation-results.md)） |
| 並行 | [PBI-28](archive/2026-12-20-28-backlog-external-literature-license-survey.md) | 外部文献・ライセンスの一次調査 | DONE（[調査レポート](../docs/research/2026-12-20-external-literature-license-survey.md)） |
| 拡張 | [PBI-29](archive/2026-12-20-29-backlog-second-order-degradation-sinc.md) | 二次劣化と sinc フィルタによる劣化パイプライン拡張 | 実装済み（[結果メモ](archive/2026-12-20-29-backlog-second-order-degradation-sinc-results.md)） |
| 拡張 | [PBI-30](archive/2026-12-20-30-backlog-text-prior-stroke-loss-ablation.md) | 認識事前知識・ストローク補助損失のアブレーション | 実施済み（[結果メモ](archive/2026-12-20-30-backlog-text-prior-stroke-loss-ablation-results.md)） |

## 参考

- [2026-12-23 設計書（人間目視主軸・文字優先・CLI/GUI 同梱）](../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)
- [ラウンド 1 研究計画書（2026-12-20）](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)
- [研究ラウンド台帳](2026-12-20-00-backlog-license-clean-document-restoration-research.md)
- [調査メモ: 日本語文字超解像とRust実装調査](../docs/research/日本語文字超解像とRust実装調査.md)
- [外部文献・ライセンス調査レポート（PBI-28）](../docs/research/2026-12-20-external-literature-license-survey.md)
