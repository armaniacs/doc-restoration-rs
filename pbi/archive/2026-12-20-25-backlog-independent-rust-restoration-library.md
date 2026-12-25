# PBI: 独立 Rust ライブラリ `doc-restoration` の公開仕上げ（crates.io 公開・公式モデルマニフェスト）

> スコープ整理注記（2026-12-23）: [2026-12-23 設計書](../../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md) に基づき、Cargo Workspace と `crates/doc-restoration` の先行構築（1x/2x 抽象・印刷物調古典・文字優先マスク＋フェザー合成・ローカル ONNX 読込）は **PBI-34** へ分離した。本 PBI（PBI-25）は、**PBI-37 の人間目視主判定と自動安全ガードを通過した公式モデル確定後の crates.io 公開・固定 URL/SHA-256 マニフェスト・ベンチ・`pdfukei` 連携ドキュメント仕上げ**を担当する。

## ユーザーストーリー
Rust 開発者・文書処理アプリのメンテナとして、権利クリーンな日本語文書復元モデルの推論実装を、`pdfukei` に依存しない再利用可能な Rust クレート（`orono-tiny-rs` / `orono-tiny` と同型の独立ライブラリ）として使いたい、なぜならモデル・ライセンス・API・ベンチマークを独立にバージョン管理・公開でき、`pdfukei` を含む任意の Rust アプリが crates.io 経由で薄く利用できるようにしたいから

## 優先度
- ラウンド 2 内順位: 5 / 6（PBI-34 先行構築および PBI-37 の人間目視主判定＋自動安全ガード通過後に実施。完了後 PBI-26 で `pdfukei` が利用する）
- RICE 目安: 4.55（Reach=7 / Impact=3.0 / Confidence=0.65 / Effort=3.0）
- 根拠: 本リポジトリ自体を 3 メンバ Workspace とし、`crates/doc-restoration` を `orono-tiny-rs` と同様に独立した公開 Rust クレートとして仕上げる方針へ更新した（先行実装は PBI-34、CLI は PBI-35、GUI は PBI-36、モデル改善は PBI-37）。台帳は [研究ラウンド台帳](../2026-12-20-00-backlog-license-clean-document-restoration-research.md)、現行設計は [2026-12-23 設計書](../../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)。

## ビジネス価値
- 権利クリーンな文書復元モデルと純 Rust 推論を、任意の Rust アプリが利用できる独立クレートとして公開できる（`pdfukei` への密結合や推論ロジックの重複を避ける）
- API・モデルマニフェスト・ライセンス・ベンチマーク・SemVer を独立リポジトリで管理でき、`orono-tiny-rs` と同じ公開・統合パターンに揃えられる
- モデル重み・ONNX をクレート tarball から切り離し、固定 URL / SHA-256 / 権利クリアなライセンスで安全に配布できる
- 測定方法: 独立リポジトリでの `cargo fmt --check` / `cargo clippy -- -D warnings` / `cargo test --all-targets` / doctest / `cargo package --locked` / `cargo publish --dry-run` 全緑、純 Rust 既定ビルドでネイティブランタイム依存 0、公開 API の合成画像テスト、ベンチ・ドキュメント・モデルマニフェスト検査

## BDD受け入れシナリオ

```gherkin
Scenario: 独立クレートが pdfukei 非依存の公開 API でモデルを読み込み、合成ページを復元できる
  Given PBI-23/24 の go 判定済みモデル資産（固定 URL・SHA-256・権利クリアなライセンス）とモデルマニフェストがある
  When  独立リポジトリのクレートを pdfukei 非依存のサンプル/テストからビルドし、ローカルモデルディレクトリまたはメモリ上のバイト列を指定して復元を実行する
  Then  SHA-256 検証つきでモデルが読み込まれ、ウォームアップ後にページ画像（DynamicImage または RGB バッファ）を同一解像度で復元できる
  And   出力画像は期待形状・有限値で、入力検証・エラー型・設定（スレッド予算/plan cache/タイル等）・共有可能な複数ページ API が文書化されテストされている

Scenario: モデル欠落・破損・改ざん・未対応入力では明示エラーになり、暗黙の外部取得やパニックを起こさない
  Given モデルファイルが欠落、SHA-256 がマニフェストと不一致、入力画像サイズが上限外、または非対応設定である
  When  公開 API を呼び出す
  Then  自己完結した明確なエラー型で失敗し、パニックや部分出力を残さず、既定ビルド・テスト経路ではネットワークから暗黙にダウンロードしない

Scenario: クレートのパッケージ・公開物・ライセンス・純 Rust 制約を検証し、pdfukei 連合理由の資料を揃える
  Given 独立リポジトリの Cargo.toml・README・LICENSE-APACHE/LICENSE-MIT/NOTICE・CHANGELOG・docs/pdfukei-integration.md・examples/pdfukei_adapter.rs・モデルマニフェストがある
  When  パッケージ検証とライセンス監査を実行する
  Then  `cargo package --list --locked` にモデル重み・大容量評価データ・研究ローカル成果物が含まれず、`cargo publish --dry-run` が成功する
  And   既定ビルドは純 Rust `tract` feature で `ort` / `onnxruntime` 等のネイティブランタイムを要求せず、ドキュメントに exact pin 依存例（doc-restoration = "=x.y.z"）とモデル資産のライセンス/SHA-256/オフライン利用手順が記載されている
```

## 受け入れ基準
- [x] **独立リポジトリ・クレート構成**:
  - 独立リポジトリ `armaniacs/doc-restoration-rs` に、`MIT OR Apache-2.0` のクレート `doc-restoration` を配置（PBI-34 で構築済み）
  - `orono-tiny-rs` と同型に `Cargo.toml`（`license = "MIT OR Apache-2.0"`、`repository` / `readme` / `documentation` / `keywords` / `categories` / `exclude`）、`src/`、`tests/`、`examples/pdfukei_adapter.rs`、`examples/bench_a4.rs`、`docs/pdfukei-integration.md`、`docs/eval/`、`docs/release-checklist.md`、`README.md`、`LICENSE-APACHE`、`LICENSE-MIT`、`NOTICE`（クレートルートにも同梱）、`CHANGELOG.md`、`SECURITY.md`、CI を整備した
  - クレート・テスト・サンプルは `pdfukei` に依存せず、`pdfukei` 側の製品コードは変更していない
- [x] **公開 API・モデル読み込み**:
  - `pdfukei` 非依存の公開 API（`Restorer`, `ModelManifest`, `ModelEntry`, `ModelSpec`, `RestorationError` 等）を提供し、ローカルディレクトリ/メモリバイト列 + SHA-256 マニフェスト検証、設定、ウォームアップ、1x/2x 復元、`Send + Sync` 複数ページ処理を整備した
  - 入力サイズ上限・非有限値・空入力・不正設定・モデル欠落/破損/サイズ不一致/SHA-256 不一致/パストラバーサル/非互換 semver で panic せず明確なエラーを返す
  - API ドキュメント・doctest・合成画像テストに加え、`DOCRES_TEST_MODEL_DIR` による opt-in 実モデル E2E テストを追加した
  - 実モデル（PBI-37c 公式 3 本）で 150 DPI A4 相当の `--release` 速度・ピーク RSS を [`docs/eval/2026-12-24-v0.1.0-eval-and-bench.md`](../../docs/eval/2026-12-24-v0.1.0-eval-and-bench.md) に記録した
- [x] **純 Rust・features・モデル資産**:
  - 既定 feature は純 Rust `tract`（`tract-onnx = "=0.23.11"` + `rayon`）とし、ネイティブランタイム（`ort` 等）は一切含めない
  - 学習済み重み・ONNX はクレート tarball・Git 管理に同梱せず、権利クリアなライセンス（`MIT OR Apache-2.0`）・固定 URL・SHA-256・オフライン利用手順を `crates/doc-restoration/manifest.json` に記録した
  - モデル資産の出所（合成 OFL-1.1 データセットのみ学習）、ライセンス、SHA-256、互換クレートバージョンをマニフェストに記録した
- [x] **公開・統合ドキュメント**:
  - [x] `README.md` に特徴、Cargo features、使い方、API 例、モデル取得/ローカルディレクトリ、ライセンス、ベンチマーク、制限を記載した
  - [x] `docs/pdfukei-integration.md` と `examples/pdfukei_adapter.rs` に、`pdfukei` が exact pin 依存（`doc-restoration = "=0.1.0"`）・モデルストア分離・薄いアダプタで利用する手順を示した
  - `cargo package --list --locked` / `cargo publish --dry-run --locked` 通過後、オーナーによる初回 crates.io publish（`doc-restoration 0.1.0`）・Git タグ `v0.1.0`・GitHub Release `v0.1.0`（モデル 3 本 + `SHA256SUMS.txt`）を完了し、今後の公開は `make release` / `make release-check`（`scripts/release.sh`）で一発化した（[`docs/release-checklist.md`](../../docs/release-checklist.md)）
- [x] **テスト・CI・結果記録**:
  - [x] 独立リポジトリの CI に fmt / clippy `-D warnings` / 全テスト / doctest / `--no-default-features` / `--examples` / `cargo package --list --locked` 監査 / `cargo package --locked` を整備した
  - [x] 研究ラウンド台帳と結果メモ（[PBI-25 結果メモ](2026-12-20-25-backlog-independent-rust-restoration-library-results.md)）を更新し、PBI-26 の着手可否を明記した
  - 別リポジトリ `pdfukei` の `RUSTC_WRAPPER="" make ci` 実行は本リポジトリ作業スコープ外のため未実施（`pdfukei` 製品は未変更）

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- 独立クレートのサンプル/統合テストで、公開 API のモデル読み込み（ローカルディレクトリ/バイト列）→ ウォームアップ → 合成ページ復元 → 出力形状・有限値確認、の一連が `pdfukei` 非依存で動くことを確認する
- モデル欠落・破損・SHA-256 不一致・入力上限超過・不正設定で明確なエラーになり、部分ファイルや暗黙のダウンロードを残さないことを確認する
- `cargo package --locked --list` と `cargo publish --dry-run` で配布物の内容・メタデータ・モデル非同梱・ライセンスを確認する（初回の実公開はオーナー手順）

### 統合テスト
- `examples/pdfukei_adapter.rs` / `docs/pdfukei-integration.md` の手順がクレート公開 API と一致し、`pdfukei` 側が exact pin で依存できる形（セマンティックバージョン、features、モデルストア分離）であることを検証する
- 実モデルを使うテストは権利クリアな固定マニフェスト＋環境変数指定の opt-in とし、未指定時は明示的にスキップ/ローカル合成フィクスチャで代替する。モデル SHA-256・ライセンス・対応クレートバージョンを検査する
- ベンチマークテストが 150 DPI A4 相当の処理時間・ピーク RSS を記録し、PBI-24 の値と比較可能な形式で出力する

### 単体テスト
- モデルマニフェスト検証（SHA-256、欠落・破損・未知バージョン）、設定検証（スレッド予算・plan cache・タイル境界）、入力検証（サイズ 0・上限超過・非有限値）
- 前後処理・タイル分割/結合・境界処理・色空間/有界出力の小サンプルテスト
- 複数ページ API と共有（`Send + Sync`）の入力順・並列度・エラー分離のテスト
- エラー型の表示・分類、ライセンス/パッケージ検査スクリプトの単体テスト

## 実装アプローチ
- **Outside-In**: 独立リポジトリを `orono-tiny-rs` の構成に倣って初期化し、まず公開 API の利用例（`examples/pdfukei_adapter.rs` 相当）と最小テストを書く。次にローカル合成モデルでモデル読み込み〜復元〜エラー処理を green にし、PBI-23/24 の実モデル/ONNX を接続する。
- **Red-Green-Refactor**: API 契約・モデルマニフェスト・入力検証・タイル処理・エラー型を小さな単位でテストし、実モデル接続とベンチは最後に追加する。`orono-tiny-rs` の feature 分離・パッケージ exclude・ドキュメント構成を踏襲し、`pdfukei` 固有の型や依存を持ち込まない。
- **リリース準備**: CI とパッケージ検証を整え、`cargo publish --dry-run` までを自動化する。実際の crates.io 初回公開・タグ付け・Trusted Publishing 登録はオーナー承認後に実施する手順として残す。

## 見積もり
5 SP（要チームでの見積もり。独立リポジトリ新設・公開手順のオーナー作業は別途）

## 技術的考慮事項
- 依存関係: 独立クレートの依存は `image` / `serde_json` / `sha2` / `thiserror` / 既定 feature の `tract-onnx`・`rayon` 等を基本とし、`pdfukei` には依存しない。ネイティブランタイム（`ort` 等）は既定 OFF、`pdfukei` では使わない。研究用 Python 依存は持ち込まない。
- API 設計: モデル解決（呼び出し側のディレクトリ/バイト列、SHA-256 マニフェスト検証）と推論を分離し、`orono-tiny-rs` と同様に呼び出し側がモデルストア・キャッシュ・同梱を選べるようにする。スレッド予算・plan cache・タイル・複数ページ同時実行は設定可能にし、既定は安全な控えめ値にする。
- モデル資産とライセンス: 学習済み重み/ONNX は別配布（固定 URL・SHA-256・ライセンス・サイズ）。クレートの `Cargo.toml` `exclude` でモデル・評価ローカル・研究データを確実に除外する。`LICENSE-APACHE` / `LICENSE-MIT` / `NOTICE` と第三者依存ライセンス（`image` 等）の帰属を整える。
- 公開手順: `orono-tiny-rs` 同様、crates.io の名前確認・初回 publish・Trusted Publishing 設定はオーナー作業。リポジトリ作成・GitHub 設定・権限もオーナー確認を前提とし、無断で外部公開しない。
- 性能・互換性: `tract-onnx 0.23` 系の既定純 Rust で動作する ONNX モデルを対象とし、未対応演算子や過大入力は明示エラーにする。ベンチは Apple M1 等の実環境名・`--release`・スレッド/plan cache 設定を記録する。
- セキュリティ・安全性: 入力サイズ上限・メモリ上限・非有限値ガード・パニック防止・モデル改ざん検出を入れる。オフライン既定・外部送信なし・暗黙ダウンロードなし。

## 実装者向け注記

### 現状コードの確認（フェーズ0 実施済み・2026-12-20）
```bash
# 独立ライブラリの先例と pdfukei の既存利用パターン
curl -L --silent https://api.github.com/repos/armaniacs/orono-tiny-rs/contents | head -40
grep -n "orono-tiny\|pure-onnx-ocr\|tract-onnx" Cargo.toml Cargo.lock | head -30
grep -n "orono_model_store\|orono-tiny = " src/ocr/*.rs Cargo.toml | head -40
# 既存の研究計画・PBI と研究成果物の確認
ls pbi/2026-12-20-2*-backlog-*.md 2>/dev/null
find research/doc-restoration -maxdepth 3 -type f 2>/dev/null | sort
```
確認済み事実:
- `orono-tiny-rs` は独立リポジトリ `armaniacs/orono-tiny-rs` でクレート `orono-tiny`（`MIT OR Apache-2.0`、既定 feature `tract` の純 Rust、任意 feature `ort`/`download` 分離、モデル資産 exclude、`examples/pdfukei_adapter.rs`・`docs/pdfukei-integration.md`・README/LICENSE/CHANGELOG/CI を整備）を公開している。
- `pdfukei` は `orono-tiny = "=0.2.6"` の exact pin と自前モデルストア（`src/ocr/orono_model_store.rs`）で独立クレートを利用している。新ライブラリもこの構成に合わせる。
- `pdfukei` の `tests/guards/architecture_guard.rs` は `ort`/`ort-sys`/`onnxruntime` 等のネイティブランタイム禁止と純 Rust 制約を検査している。独立クレートのネイティブ feature を `pdfukei` から有効化しない。
- 2026-12-20 時点で `doc-restoration-rs` リポジトリ・`doc-restoration` クレートは未作成。PBI-21〜24 の研究成果物・モデル・結果メモが本 PBI の入力になる。
- 本 PBI は `pdfukei` の製品コードを変更しない（結果メモと PBI 台帳のみ更新）。

### 実装手順
1. オーナーとリポジトリ名・クレート名（仮称 `armaniacs/doc-restoration-rs` / `doc-restoration`）・ライセンス・crates.io 初回公開手順を確認する。
2. 独立リポジトリを `orono-tiny-rs` のレイアウトに倣って初期化し、README/LICENSE/NOTICE/CHANGELOG/SECURITY/CI/パッケージ exclude の雛形を置く。
3. 公開 API の利用例・単体テストを先に書き、ローカル合成モデルでモデル読み込み・ウォームアップ・復元・共有複数ページ API・エラー型を実装する。
4. PBI-23/24 の学習済み ONNX/重み・前後処理・保護知見を接続し、モデルマニフェスト（SHA-256・ライセンス・互換バージョン）と opt-in 実モデルテストを追加する。
5. 150 DPI A4 相当の `--release` ベンチ・ピーク RSS を測り、`docs/eval/` に記録する。`cargo package --locked` / `cargo publish --dry-run` を確認する。
6. `docs/pdfukei-integration.md` と `examples/pdfukei_adapter.rs` を完成させ、結果メモと研究ラウンド台帳を更新し、PBI-26 の着手可否を記録する。初回公開・タグ付けはオーナー確認後に行う。

### 落とし穴
- **`pdfukei` 内部依存の持ち込み**: `pdfukei` の型・エラー・PDF/OCR 処理をクレート API に混ぜない。モデル・画像処理と最小限の依存に保ち、`pdfukei` 側にアダプタを置く。
- **モデル/大容量データの同梱**: `Cargo.toml` の `exclude` とパッケージ一覧テストで、重み・ONNX・評価画像・研究ローカル成果物が tarball に入らないようにする。Git 履歴にもモデル重みをコミットしない。
- **ライセンス表記漏れ**: `MIT OR Apache-2.0` の両ライセンスファイル、NOTICE、第三者依存の帰属、モデル資産の別ライセンス/SHA-256 を README/docs に明記する。無断で crates.io へ publish しない。
- **API の pdfukei 都合への最適化**: 共有可能・複数ページ・設定可能など汎用的な API を先に設計し、特定 CLI オプション名や PDF 都合をクレートへ持ち込まない。
- **既定 feature の純 Rust 破り**: 既定ビルドに `ort` 等を入れない。任意 feature を追加しても `pdfukei` の lockfile にネイティブランタイムが混入しない構成を CI で確認する。
- **速度・メモリの過大主張**: ベンチ条件（CPU・RAM・スレッド・plan cache・解像度・モデル版）を必ず併記し、PBI-24 の値と比較可能にする。

## Definition of Done
- [x] 独立リポジトリ `armaniacs/doc-restoration-rs` に `MIT OR Apache-2.0` のクレート `doc-restoration` が実装され、`pdfukei` 非依存の公開 API（モデル読み込み/検証、設定、ウォームアップ、ページ復元、共有複数ページ、エラー型）がテスト・ドキュメント付きで提供されている
- [x] 既定 feature は純 Rust `tract` で、モデル重み・ONNX は tarball 外・固定 URL/SHA-256/権利クリアなライセンス・オフライン手順として管理されている
- [x] 独立リポジトリの fmt/clippy/全テスト/doctest/パッケージ検証/ベンチ手順が緑で、`cargo package --list --locked` に大容量データやモデルが含まれない
- [x] `README.md`・`LICENSE-APACHE`・`LICENSE-MIT`・`NOTICE`・`CHANGELOG.md`・`docs/pdfukei-integration.md`・`examples/pdfukei_adapter.rs`・`docs/eval/` が整備され、exact pin 依存とモデルストア分離の `pdfukei` 連携手順が明記されている
- [x] `pdfukei` の製品コードを変更せず結果メモ・台帳・PBI-26 着手可否を更新し、`v0.1.0` の GitHub Release / crates.io 公開と `make release` 自動化を完了した（別リポジトリ `pdfukei` 側 CI 確認は PBI-26 着手時に実施）
