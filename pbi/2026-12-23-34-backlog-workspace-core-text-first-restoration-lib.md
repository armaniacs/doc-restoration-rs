# PBI: Cargo Workspace と純 Rust コアライブラリ `doc-restoration` の先行構築

## ユーザーストーリー
文書復元の開発者および評価者として、学習済みモデル確定前でも 1x/2x の復元方式・文字優先マスク・ローカル ONNX モデルを差し替え比較できる純 Rust のコアライブラリと Cargo Workspace がほしい、なぜなら PDF/CLI/GUI を先に立ち上げて手元のスキャン資料で目視判断する土台を作り、かつ将来の `pdfukei` 統合と依存境界を清潔に保ちたいから

## 優先度
- ラウンド 2 内順位: 1 / 4（PBI-35・36・37 および PBI-25 公開仕上げの共通基盤）
- RICE 目安: 6.40（Reach=8 / Impact=3.0 / Confidence=0.80 / Effort=3.0）
- 根拠: 原点回帰方針に基づき、CLI/GUI の器を先に立ち上げる最小縦スライス。設計書は [2026-12-23-human-centric-text-first-restoration-design.md](../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)、台帳は [研究ラウンド台帳](2026-12-20-00-backlog-license-clean-document-restoration-research.md)。

## ビジネス価値
- モデル重み未配置でも印刷物調古典処理（1x/2x）で即座に復元結果と文字優先マスクを生成でき、CLI/GUI の開発と目視比較を先行できる
- `crates/doc-restoration` を `pdfukei` 非依存・PDF/CLI/GUI 非依存の純 Rust クレートとして分離することで、後の crates.io 公開と `pdfukei` exact pin 依存へそのまま移行できる
- 測定方法: `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（既定純 Rust）、合成画像・極小 ONNX ラウンドトリップ・ロックファイル純 Rust ガード全緑

## BDD受け入れシナリオ

```gherkin
Scenario: 印刷物調の古典復元と文字優先フェザー合成で 1x/2x 画像を復元できる
  Given テキスト・淡灰図版・写真風領域を含む合成 RGB 画像と Restorer 設定がある
  When  Classical 方式・TextPrioritized ポリシーで ScaleMode X1 または X2 の復元を実行する
  Then  X1 は同一解像度、X2 は縦横 2 倍の解像度かつ有限値の RGB 画像が返り、文字領域は鮮鋭化・濃化される
  And   非文字の保護領域は過シャープ化されず、使用マスク統計と処理時間が RestorationResult に記録される

Scenario: ローカル ONNX モデルを tract-onnx で読み込みタイル推論できる
  Given 静的形状の極小 1x または 2x ONNX モデルと、任意の期待 SHA-256 値がある
  When  OnnxModel 方式で Restorer を初期化して合成画像を復元する
  Then  SHA-256 検証を通過したモデルで純 Rust タイル推論が実行され、期待倍率の画像が返る
  And   既定ビルドで外部ネットワーク通信やネイティブ推論ランタイムを要求しない

Scenario: 破損・改ざんモデルや画素上限超過で明示エラーを返しパニックしない
  Given SHA-256 が一致しない ONNX ファイル、欠落パス、または画素上限を超える入力画像がある
  When  公開 API を呼び出す
  Then  ModelLoadError または ImageTooLarge などの構造化エラーを返して失敗し、パニックや暗黙のダウンロードを起こさない
```

## 受け入れ基準
- [ ] **Cargo Workspace 構成**:
  - ルート `Cargo.toml` を `[workspace]`（`resolver = "2"`、`members = ["crates/doc-restoration", "crates/doc-restoration-cli", "gui/src-tauri"]`、`default-members = ["crates/doc-restoration", "crates/doc-restoration-cli"]`）として構築する（PBI-34 時点では未実装メンバを追加せず、段階的に追加してもよい。ただし `default-members` で既定純 Rust を守る境界を最初から固定する）
  - `crates/doc-restoration` は `MIT OR Apache-2.0`、`pdfukei` 非依存、PDF/CLI/GUI クレート依存ゼロを維持する
  - `research/doc-restoration/` の Python 研究コード・テスト・`make ci` を壊さない
- [ ] **公開 API**:
  - `ScaleMode`（`X1` / `X2`）、`RestorationMethod`（`Original` / `Classical(ClassicalConfig)` / `OnnxModel(ModelSpec)`）、`RegionPolicy`（`TextPrioritized(TextRegionConfig)` / `FullPage` / `CustomMask(GrayImage)`）、`RestorerConfig`、`Restorer`（`Send + Sync`）、`RestorationResult`、`RestorationError`（`thiserror`）を提供する
  - `warmup`、`restore_image`、`restore_batch`（進捗コールバック対応）、`estimate_text_mask` を公開する
  - `Original` の `X2` 指定時は補間ベースライン（bicubic または Lanczos 等、方式を明記）を返す
- [ ] **文字優先・非文字保護**:
  - 外部モデル不要・純 Rust の軽量文字領域ソフトマスク推定（`0.0〜1.0`）を実装する
  - フェザー合成で文字側重みと非文字側重みの和が `1.0` になり、1x では非文字領域を原画像保護、2x では穏健補間パスで保護する
  - 全面図版・白紙など文字領域が検出されない場合は安全なフォールバックへ倒し、`RestorationResult` に記録する
  - `CustomMask(GrayImage)` による外部マスク注入と、サイズ不一致時の明示エラーを実装する
- [ ] **ONNX 推論と安全境界**:
  - 既定 feature `tract`（`tract-onnx = "=0.23.11"` 系）でローカル `.onnx` パス・モデルディレクトリ・バイト列からのロードとタイル推論（オーバーラップ＋ブレンド）を実装する
  - 任意 SHA-256 検証、入力画素上限、非有限値ガード、倍率不一致検出を実装し、暗黙ダウンロードを行わない
  - `Cargo.lock` に `ort` / `ort-sys` / `onnxruntime` 等のネイティブ推論ランタイムが含まれない検査テストを追加する

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- 合成 RGB 画像（文字風高コントラスト領域＋淡灰・写真風保護領域）に対し、`Classical`（1x/2x）× `TextPrioritized` / `FullPage` の組み合わせと、`Original`（1x/2x）を実行して期待解像度・保護領域差分・メタデータを確認する
- 合成極小 1x/2x ONNX モデル（テスト生成または極小フィクスチャ、学習済み実重みは含めない）を `tract-onnx` で読み込み、`restore_image` ラウンドトリップを通す

### 統合テスト
- `Cargo.lock` を検査し、既定ビルドに `ort` / `ort-sys` / `onnxruntime` 等のネイティブ推論ランタイムが混入していないことを確認する
- `Send + Sync` 境界と `restore_batch` の順序保持・進捗コールバック呼び出し・エラー分離を確認する

### 単体テスト
- ソフトマスク推定の値域（`0〜255` 正規化 `0.0〜1.0`）、フェザー合成の重み和 `1.0`、保護領域の非破壊、全面図版フォールバック
- タイル分割・オーバーラップ重み付け結合（境界シーム・端数サイズ）
- `ClassicalConfig` / `RestorerConfig` バリデーション、SHA-256 不一致、欠落ファイル、マスクサイズ不一致、画素上限超過のエラー分類

## 実装アプローチ
- **Outside-In**: まず `crates/doc-restoration` の公開型・シグネチャと上記 E2E/統合テスト（Red）を書き、続けて古典 1x/2x → ソフトマスク推定・フェザー合成 → `tract-onnx` タイル推論 → バッチ・エラー検証の順で Green 化し、重複計算や境界処理をリファクタリングする。
- **Red-Green-Refactor**: 既存 `research/doc-restoration/tract-harness/` の `tract-onnx 0.23.11` 利用実績を参考にしつつ、研究ハーネス自体は破壊せずライブラリへ整理する。

## 見積もり
5 SP （要チームでの見積もり）

## 技術的考慮事項
- 依存関係: 既定 feature `tract` に `tract-onnx = "=0.23.11"`、`image`、`sha2`、`thiserror`、`rayon`（必要時）等を採用し、GPL/AGPL 依存を入れない。
- テスタビリティ: 学習済み重みや `.onnx` バイナリを Git 管理下へコミットしない方針を守るため、テスト用極小モデルをコード上で構築する、または環境変数 opt-in の実モデル E2E と分離する。
- 非機能要件: 既定 `cargo build` / `cargo test` はオフライン・純 Rust で高速に完了すること。
- 関連 PBI: PBI-35（CLI/PDF）、PBI-36（GUI）、PBI-25（公開仕上げ）。

## 実装者向け注記

### 現状コードの確認（フェーズ 0 実施済み・2026-12-23）
```bash
find . -maxdepth 4 -not -path '*/.git/*' | sort
cat research/doc-restoration/tract-harness/Cargo.toml
```
確認済み事実:
- ルート `Cargo.toml` および `crates/` ディレクトリは未作成（未実装）。
- `research/doc-restoration/tract-harness/` に `tract-onnx = "=0.23.11"` を pin した独立研究ハーネスが存在し、`Makefile` は現在 Python 研究テストと `docs-charset` のみを実行する。
- `doc-restoration` の公開 API・古典印刷物調処理・文字優先マスク推定・タイル推論ライブラリはすべて未実装。

### 実装手順
1. ルート `Cargo.toml` と `crates/doc-restoration/Cargo.toml` を作成し、`MIT OR Apache-2.0` と純 Rust 既定 feature `tract` を設定する（`default-members` を明示）。
2. 公開型（`ScaleMode`、`RestorationMethod`、`RegionPolicy`、`RestorerConfig`、`RestorationResult`、`RestorationError`）と失敗する E2E テスト（古典 1x/2x、文字優先保護、エラー系）を先に作成する。
3. 古典 1x/2x（背景白化・インク濃化・エッジ保持鮮鋭化・補間）と文字領域ソフトマスク推定・フェザー合成（重み和 1.0・フォールバック）を実装してテストを緑にする。
4. `tract-onnx 0.23.11` によるモデルロード（パス・ディレクトリ・バイト列・任意 SHA-256）、静的形状タイル分割/結合、1x/2x 出力検証、バッチ並列処理を実装する。
5. `Cargo.lock` のネイティブ推論ランタイム非混入テストと `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`make ci` を確認し、結果メモを `pbi/` に記録する。

### 落とし穴
- **重みの誤コミット**: テスト用に `.onnx` バイナリをリポジトリへ置かないこと（`.gitignore`・方針違反）。極小グラフは `tract` のモデル構築またはテスト時生成、あるいは環境変数指定 opt-in とする。
- **2x タイル結合の境界ズレ**: オーバーラップ幅と出力スケール（`2x`）の座標換算を誤るとタイル境界に線や色段差が出る。入力座標系・出力座標系の変換を単体テストで固定する。
- **全面図版での誤検出**: 白紙や低コントラスト写真でマスク推定が過反応したりゼロ除算したりしないよう、分散・閾値とフォールバック条件を境界テストで確認する。
- **依存の混入**: `crates/doc-restoration` に PDF ライブラリや CLI パーサ依存を入れない。`pdfukei` 統合の薄い依存境界を守る。

## Definition of Done
- [ ] 全 BDD シナリオが自動テストとして実装されパスしている
- [ ] `crates/doc-restoration` が `pdfukei`/PDF/CLI/GUI 非依存でビルド・テストできる
- [ ] `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`make ci` が全緑
- [ ] `Cargo.lock` にネイティブ推論ランタイムが混入していないガードが緑
- [ ] 結果メモと台帳（`pbi/README.md`・ラウンド台帳）を更新している
