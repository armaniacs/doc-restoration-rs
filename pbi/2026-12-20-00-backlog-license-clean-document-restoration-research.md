# バックログ台帳: 権利クリーンな日本語文書復元・超解像 研究ラウンド（2026-12-20）

出所: PBI-16 の Phase 1 早期棄却ゲート結果（既存オープンウェイト候補のライセンス・学習データ権利・CPU 速度で no-go）を受け、製品実装ではなく、**独立 Rust ライブラリとしての実装公開と `pdfukei` 統合を主成果とする研究開発トラック** として設計したラウンド台帳。学会発表・論文は成果が得られた場合の任意活動に留める。詳細は [研究計画書](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md) を参照。

関連:
- **現行正本（2026-12-23 改定）**: [人間目視主軸・文字優先・CLI/GUI 同梱 設計書](../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)
- ラウンド 1 研究計画（履歴）: [2026-12-20-license-clean-document-restoration-research-plan.md](../docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)
- 参考調査メモ: [日本語文字超解像とRust実装調査.md](../docs/research/日本語文字超解像とRust実装調査.md)
- [PBI-16 Phase 1 ゲート結果メモ](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-16-learned-document-restoration-phase1-gate-results.md)
- [PBI-17/20 の OCR 可読化結果](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-17-ocr-document-readability-spike-results.md)
- [ぼやけた文字中心スキャン可読化ラウンド台帳](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-00-backlog-blurry-scan-readability.md)

## 研究の目的と制約

- **目的**: 権利明確な合成日本語文書データのみを使い、軽量・CPU 実用（`tract-onnx 0.23.11`、ネイティブランタイム禁止、150 DPI 片面 2〜3 秒/頁を目安）な文書復元モデルが、PBI-15 の古典ベースラインを OCR CER/WER・字形トポロジーで改善しつつ、CJK 字形ハルシネーションと図版・色・裏写り等の保護指標を悪化させないかを検証する。結果がネガティブでも、権利クリーンなベンチマーク・評価基盤・失敗知見を利用可能な成果物としてまとめる。
- **公開の優先順位**: 主成果は、独立 Rust ライブラリ `doc-restoration` の公開（PBI-25）と `pdfukei` からの利用（PBI-26）、および再現可能なデータ生成器・評価ハーネス・結果・ドキュメントの公開。学会発表・論文・技術記事は主目的ではなく、学術的に発信する価値のある成果が得られオーナーが希望した場合に限り任意で行う（PBI-27 は ON HOLD）。
- **実装結果の公開形態（独立 Rust ライブラリ + `pdfukei` 依存）**: 研究で得られた学習済みモデルと推論実装は、**`orono-tiny-rs` と同型の独立した Rust 向けライブラリ**（仮称: リポジトリ `armaniacs/doc-restoration-rs` / クレート `doc-restoration`、`MIT OR Apache-2.0`、既定 feature `tract` の純 Rust 推論）として公開する。`pdfukei` は公開されたクレートを exact pin（例: `doc-restoration = "=x.y.z"`）で依存に追加し、モデルストア・薄い共有コアアダプタ・opt-in CLI/GUI のみを持つ（`orono-tiny-rs` / `orono-tiny = "=0.2.6"` の構成に合わせる）。モデル推論ロジックを `pdfukei` 内へ複製しない。
- **研究と製品の分離**: PBI-21〜25・27 では `src/`・`gui/`・`Cargo.toml`・製品 `tests/` を変更しない。研究コード・生成器・評価・学習設定は `research/doc-restoration/` に隔離し、推論ライブラリは独立リポジトリへ実装する。製品コードを変更するのは、独立ライブラリ公開後の **PBI-26（`pdfukei` 統合）** のみ。製品の純 Rust・ゼロビルド GUI・無劣化既定分割・既存 OCR/清書契約を維持する。
- **権利・プライバシー**: 合成ページ・自前図形・OFL フォント（固定 URL / SHA-256 / ライセンス台帳）のみ。外部の過去問 PDF・抽出画像・問題文・個人情報・権利不明モデル重み・権利不明データセットを扱わない。評価ログに個人情報やファイル名を外部送信しない。
- **再現性**: データ生成 seed、train/val/test 分割、劣化ファミリ、評価指標、OCR 設定、モデル SHA-256、実行環境を記録し、第三者が同一手順を再実行できる形にする。`RUSTC_WRAPPER="" make ci` は全 PBI で緑を維持する。

## ラウンド 2 RICE 表（現行主シーケンス・2026-12-23 改定）

2026-12-23 の原点回帰（人間目視主軸・文字優先 Text-First・1x/2x 両対応・CLI/Tauri v2 GUI 同梱）に伴い、ラウンド 2 を **PBI-34 → PBI-35 → PBI-36 → PBI-37（連携: PBI-31/32）→ PBI-25 → PBI-26** として進める。ラウンド 1（PBI-21〜24、28〜30）の資産と安全ガードはそのまま活用する。

| 順位 | PBI | 種別 / 状態 | SP | R | I | C | E | RICE | 依存 |
|---:|---|---|---:|---:|---:|---:|---:|---:|---|
| 1 | [2026-12-23-34-backlog-workspace-core-text-first-restoration-lib.md](archive/2026-12-23-34-backlog-workspace-core-text-first-restoration-lib.md) | `backlog` / **DONE**（[結果メモ](archive/2026-12-23-34-backlog-workspace-core-text-first-restoration-lib-results.md)） | 5 | 8 | 3.0 | 0.80 | 3.0 | **6.40** | なし |
| 2 | [2026-12-23-35-backlog-pure-rust-pdf-image-cli.md](archive/2026-12-23-35-backlog-pure-rust-pdf-image-cli.md) | `backlog` / **DONE**（[結果メモ](archive/2026-12-23-35-backlog-pure-rust-pdf-image-cli-results.md)） | 5 | 8 | 3.0 | 0.70 | 3.0 | **5.60** | PBI-34 |
| 3 | [2026-12-23-36-backlog-tauri-visual-evaluation-gui.md](archive/2026-12-23-36-backlog-tauri-visual-evaluation-gui.md) | `backlog` / **DONE**（[結果メモ](archive/2026-12-23-36-backlog-tauri-visual-evaluation-gui-results.md)） | 8 | 8 | 3.0 | 0.75 | 3.75 | **4.80** | PBI-35 |
| 4 | [2026-12-23-37-backlog-print-like-1x-2x-text-first-model.md](archive/2026-12-23-37-backlog-print-like-1x-2x-text-first-model.md) | `backlog` / **DONE（目視 go）**（[結果メモ](archive/2026-12-23-37-backlog-print-like-1x-2x-text-first-model-results.md)） | 8 | 8 | 3.0 | 0.60 | 3.20 | **4.50** | PBI-34〜36（準備は先行可） |
| 5 | [2026-12-20-25-backlog-independent-rust-restoration-library.md](archive/2026-12-20-25-backlog-independent-rust-restoration-library.md) | `backlog` / **DONE（`v0.2.0` 公開済み・アーカイブ済み）**（[結果メモ](archive/2026-12-20-25-backlog-independent-rust-restoration-library-results.md)） | 5 | 7 | 3.0 | 0.65 | 3.0 | **4.55** | PBI-34, PBI-37 目視 go |
| 6 | [2026-12-20-26-backlog-pdfukei-learned-restoration-integration.md](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-26-backlog-pdfukei-learned-restoration-integration.md) | `backlog` / **READY**（`doc-restoration = "=0.2.0"` 公開済み、`pdfukei` 0.10.0 以降） | 5 | 9 | 3.0 | 0.70 | 3.0 | **6.30** | PBI-25（公開済みクレート） |
| 拡張 | [2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s.md](archive/2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s.md) | `backlog` / **PubLayNet 実測済 / Manga109-s ハーネス整備済**（[結果メモ](archive/2026-12-24-38-backlog-external-zero-shot-benchmarks-publaynet-manga109s-results.md)） | 3 | 8 | 2.0 | 0.75 | 3.0 | **4.00** | PBI-25 |
| 連携 | [2026-12-20-31-backlog-region-limited-and-vertical-text-path.md](archive/2026-12-20-31-backlog-region-limited-and-vertical-text-path.md) | `backlog` / **実施済み（full_page 維持・回転不採用）**（[結果メモ](archive/2026-12-20-31-backlog-region-limited-and-vertical-text-path-results.md)） | 4 | 6 | 2.0 | 0.50 | 4.0 | **1.50** | PBI-34, PBI-37 連携 |
| 連携 | [2026-12-20-32-backlog-rights-clean-real-capture-eval-set.md](archive/2026-12-20-32-backlog-rights-clean-real-capture-eval-set.md) | `backlog` / **ハーネス整備済（実写 N/A）**（[結果メモ](archive/2026-12-20-32-backlog-rights-clean-real-capture-eval-set-results.md)） | 3 | 6 | 2.0 | 0.60 | 3.0 | **2.40** | PBI-21, PBI-22（PBI-36 GUI と連携） |
| 任意 | [2026-12-20-33-backlog-inference-backend-comparison-spike.md](2026-12-20-33-backlog-inference-backend-comparison-spike.md) | `backlog` / 任意・低優先 | 3 | 4 | 1.0 | 0.50 | 3.0 | **0.67** | PBI-23, PBI-28 |
| 任意 | [2026-12-20-27-backlog-optional-research-dissemination.md](2026-12-20-27-backlog-optional-research-dissemination.md) | `backlog` / 任意・ON HOLD（主シーケンス外） | 3 | 7 | 3.0 | 0.65 | 2.0 | 参考 6.83 | PBI-25/26 完了後・価値ある成果とオーナー希望がある場合のみ |

## ラウンド 1 RICE 表（完了・基盤資産）

基準: `Reach = 1〜10`、`Impact = 1（中）/ 2（大）/ 3（最大）`、`Confidence = 0.0〜1.0`、`Effort = 相対工数 1〜5`。`RICE = (Reach × Impact × Confidence) / Effort`。

| 順位 | PBI | 種別 / 状態 | SP | R | I | C | E | RICE | 依存 |
|---:|---|---|---:|---:|---:|---:|---:|---:|---|
| 1 | [2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark.md](archive/2026-12-20-21-backlog-rights-clean-synthetic-document-benchmark.md) | `backlog` / 実装済み | 5 | 8 | 2.0 | 0.85 | 3.0 | **4.53** | なし |
| 2 | [2026-12-20-22-backlog-document-restoration-evaluation-harness.md](archive/2026-12-20-22-backlog-document-restoration-evaluation-harness.md) | `backlog` / 実装済み・実 OCR ベースライン取得済み（enhance-text は未） | 5 | 8 | 2.0 | 0.80 | 3.0 | **4.27** | PBI-21 |
| 3 | [2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype.md](archive/2026-12-20-23-backlog-lightweight-synthetic-restoration-prototype.md) | `backlog` / 実施済み・品質ゲート未達で no-go（tract・速度は達成） | 8 | 7 | 3.0 | 0.50 | 5.0 | **2.10** | PBI-21, PBI-22 |
| 4 | [2026-12-20-24-backlog-document-restoration-full-evaluation.md](archive/2026-12-20-24-backlog-document-restoration-full-evaluation.md) | `backlog` / **DONE**（test 本評価は候補不採用、[結果メモ](archive/2026-12-20-24-backlog-document-restoration-full-evaluation-results.md)） | 5 | 8 | 2.0 | 0.70 | 3.0 | **3.73** | PBI-21〜23 |
| 並行 | [2026-12-20-28-backlog-external-literature-license-survey.md](archive/2026-12-20-28-backlog-external-literature-license-survey.md) | `backlog` / **DONE**（[調査レポート](../docs/research/2026-12-20-external-literature-license-survey.md)） | 2 | 8 | 2.0 | 0.90 | 2.0 | **7.20** | なし |
| 拡張 | [2026-12-20-29-backlog-second-order-degradation-sinc.md](archive/2026-12-20-29-backlog-second-order-degradation-sinc.md) | `backlog` / 実装済み（sinc の定量化は 23 以降） | 2 | 7 | 2.0 | 0.70 | 2.0 | **4.90** | PBI-21, PBI-28 |
| 拡張 | [2026-12-20-30-backlog-text-prior-stroke-loss-ablation.md](archive/2026-12-20-30-backlog-text-prior-stroke-loss-ablation.md) | `backlog` / 実施済み（構造系補助損失、[結果メモ](archive/2026-12-20-30-backlog-text-prior-stroke-loss-ablation-results.md)） | 4 | 6 | 2.0 | 0.40 | 4.0 | **1.20** | PBI-23, PBI-28 |

PBI-28〜33 は調査メモの見直しで追加した。PBI-28 は完了し、PBI-29・30 は実施済み。2026-12-23 の原点回帰により、PBI-31 は文字優先ルーティング高度化・縦書き経路として中核拡張へ格上げし、PBI-34〜37 をラウンド 2 主シーケンスとして新設した。`pdfukei` 側の PBI-26 は **`pdfukei` 0.10.0 以降**に実施する（0.9.9 には含めない）。

## 実行順とゲート

**ラウンド 2 主シーケンス（現行）: `PBI-34` → `PBI-35` → `PBI-36` → `PBI-37`（連携: `PBI-31` / `PBI-32`）→ `PBI-25` → `PBI-26`**（`PBI-27` / `PBI-33` は任意・主シーケンス外）

- **PBI-34**: Cargo Workspace と `crates/doc-restoration` 先行構築（`default-members` で純 Rust 維持）。
- **PBI-35**: `crates/doc-restoration-cli`（共有アプリ層＋純 Rust PDF/JPEG/PNG＋CLI）。
- **PBI-36**: `gui/src-tauri` + `gui/dist/`（Tauri v2 ゼロビルド目視評価 GUI）。
- **PBI-37**: 印刷物品質・文字優先の 1x/2x モデル再設計・学習・人間目視評価（OCR/H3/保護指標は自動安全ガード）。
- **PBI-25**: PBI-37 の人間目視主判定＋自動安全ガード通過後に crates.io 公開・公式モデルマニフェスト・ベンチ・`pdfukei` 連携を仕上げる。

**ラウンド 1 シーケンス（完了）: `PBI-21` → `PBI-22` → `PBI-23` → `PBI-24`**

- 21 と 22 は部分的に並行可能だが、22 の完全な評価には 21 の train/val/test 生成仕様とメタデータが必要。
- **PBI-23 は早期 go/no-go ゲート**: `tract-onnx 0.23.11` 互換・150 DPI CPU 速度・OCR CER/WER・字形トポロジー・ハルシネーション・保護指標の予備判定を行う。未達でも研究全体は中止せず、PBI-24 で評価・失敗知見を記録し利用可能な成果物としてまとめる（この場合 PBI-25/26 のライブラリ公開・製品統合は行わない、または別途オーナー判断。任意発信 PBI-27 は価値がある場合のみ）。
- **PBI-24** は完了し、test split の事前固定条件による本評価と再現マニフェスト・成果物監査を記録した（[結果メモ](archive/2026-12-20-24-backlog-document-restoration-full-evaluation-results.md)）。候補 `w24aug` は事前定義ゲート、補助ゲート H1 から H3、CER 改善の条件を満たさず **不採用** で、PBI-25 の独立ライブラリ公開と PBI-26 の統合は着手せずオーナー判断待ちとする。任意発信 PBI-27 は ON HOLD のままとする。
- **PBI-25** は研究の実装結果を独立リポジトリ `armaniacs/doc-restoration-rs`（仮称）のクレート `doc-restoration` として公開する。`orono-tiny-rs` と同じく `MIT OR Apache-2.0`、既定 feature `tract` の純 Rust 推論、モデル資産は tarball 外で固定 URL/SHA-256、`examples/pdfukei_adapter.rs` と `docs/pdfukei-integration.md`、テスト・ベンチ・CHANGELOG/README/CI・パッケージ検証を備える。`pdfukei` に依存しない。
- **PBI-26** は公開されたクレートを `pdfukei` の exact pin 依存として追加し、モデルストア（固定 URL/SHA-256/オフラインキャッシュ/明示ディレクトリ）・共有コアアダプタ・opt-in の CLI/GUI・進捗/エラー・ドキュメント・テストを実装する。推論ロジックは `pdfukei` に複製せず、ネイティブランタイム feature を有効化しない。未指定時は既存の出力 PDF と完全一致を維持する。**`pdfukei` での利用は 0.10.0 以降とし、0.9.9 には含めない**（オーナー決定 2026-12-20）。
- **PBI-27（任意・ON HOLD）**: 学会発表・技術記事・論文ドラフト等は、PBI-25/26 完了後に発信する価値のある成果が得られ、オーナーが希望した場合のみ着手する。未着手のままでも PBI-21〜26 の完了を妨げず、完了条件に含めない。
- 各 PBI は完了時に `pbi/` 直下へ結果メモ（例: `2026-12-20-21-...-results.md`）を残し、本台帳と [pbi/2026-12-05-00-backlog.md](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-05-00-backlog.md) の状態を更新する。

## ファイル所有権（予定）

- **PBI-21**: `research/doc-restoration/`（生成器・データ仕様・ライセンス台帳・テスト）、結果メモ。製品 `src/`・`gui/`・`Cargo.toml` は変更しない。
- **PBI-22**: `research/doc-restoration/`（評価指標・保護指標・ベースライン実行・レポート雛形）、結果メモ。
- **PBI-23**: `research/doc-restoration/`（学習・ONNX 変換・`tract-onnx` 検証ハーネス・設定・結果メモ）。重み・ONNX はリポジトリ外または明示ライセンス下の成果物置き場。
- **PBI-24**: `research/doc-restoration/`（本評価・アブレーション・輸出マニフェスト・集計表）、結果メモ。
- **PBI-34**: ルート `Cargo.toml`、`crates/doc-restoration/`（公開ライブラリ・テスト・純 Rust ガード）、結果メモ。
- **PBI-35**: `crates/doc-restoration-cli/`（共有アプリ層 `lib.rs`・CLI `main.rs`・PDF/画像テスト）、結果メモ。
- **PBI-36**: `gui/src-tauri/`、`gui/dist/`、`scripts/generate-icon.py`、`scripts/build-macos-app.sh`、`scripts/e2e-gui.sh`、`.github/workflows/ci.yml`、結果メモ。
- **PBI-37**: `research/doc-restoration/`（明朝/ゴシック・薄インク・2x ペア拡張・文字重み付け損失・補助ヘッド検証・目視チェックリスト）、結果メモ。
- **PBI-25**: `crates/doc-restoration/` の公開仕上げ・モデルマニフェスト・`docs/pdfukei-integration.md`・`examples/pdfukei_adapter.rs`・`docs/eval/`・`README.md`・`CHANGELOG.md`。`pdfukei` の製品コードは変更しない（結果メモのみ `pbi/` に記録）。
- **PBI-26**: `pdfukei` の `Cargo.toml`・`Cargo.lock`・`src/`・`gui/src-tauri/src/`・`gui/dist/`・`tests/`・`scripts/`（モデル staging が必要な場合）・`README.md`・`docs/`・`CHANGELOG.md`。共有コアアダプタ・モデルストア・CLI/GUI オプション。
- **PBI-27（着手時のみ）**: 任意発信物（学会発表・技術記事・論文ドラフト等）と図表・確認チェックリスト、結果メモ、必要に応じ台帳更新。製品コードは変更しない。未着手時は ON HOLD のまま。

## 検証コマンド

- **現行検証**: `make ci`（Python 研究テスト + `scripts/check-docs-charset.py` CP932 検査）
- **Workspace 実装後（PBI-34 以降）**: `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（既定 `default-members` 純 Rust）、`cargo check -p doc-restoration --no-default-features`、`cargo check -p doc-restoration --features download`
- **GUI 実装後（PBI-36 以降）**: `cargo test --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`node --check gui/dist/app.js`、`bash -n scripts/*.sh`、`./scripts/e2e-gui.sh`
- **研究コードのテスト**: 各 PBI の結果メモに実行コマンドを記録（研究用依存は研究ディレクトリ内で管理し、製品 CI に新規依存を持ち込まない）
- **公開仕上げ（PBI-25）**: `cargo package --locked`、`cargo publish --dry-run`、モデルなし/ありテスト、ベンチ
- `pdfukei` 統合（PBI-26、**`pdfukei` 0.10.0 以降**）: `RUSTC_WRAPPER="" make ci`、GUI 変更時は `make e2e-app`。既存の純 Rust/ネイティブランタイム禁止・無劣化既定分割・OCR/清書契約の guard を維持。0.9.9 では未導入のまま維持する。
