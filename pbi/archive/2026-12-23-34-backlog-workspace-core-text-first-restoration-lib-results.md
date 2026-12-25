# PBI-34 結果メモ: Cargo Workspace と純 Rust コアライブラリ `doc-restoration` の先行構築

## 結論

ルート Cargo Workspace（`default-members = ["crates/doc-restoration"]`）と純 Rust コアライブラリ `crates/doc-restoration` を先行構築し、PBI-34 の全受け入れ基準・BDD シナリオ・純 Rust ガード・警告ゼロビルド（既定 feature・`--no-default-features`・`--features download`）を達成した。

## 実行環境

- OS: macOS (arm64, Apple Silicon)
- Rust: `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)`
- 既定推論基盤: `tract-onnx = "=0.23.11"`（既定 feature `tract`）
- 主要依存: `image 0.25` (`png`, `jpeg`)、`rayon 1.12`、`serde 1`、`sha2 0.10`、`thiserror 2`
- 注記: サンドボックス内では `sccache` が動作しないため検証コマンドに `RUSTC_WRAPPER=""` を付与した。初回 `cargo fetch` のみネットワーク経由で実施し、以後のビルド・テストは `--offline` で完結している。

## 実装した構成と公開 API

- ルート `Cargo.toml` / `Cargo.lock`（`.gitignore` から `Cargo.lock` 除外を解除し再現性と `--locked`・ガード検査を可能化）
- `crates/doc-restoration/Cargo.toml`（`MIT OR Apache-2.0`、`default = ["tract"]`、`tract = ["dep:tract-onnx"]`、`download = []`。`pdfukei`/PDF/CLI/GUI 依存ゼロ）
- `src/error.rs`: `RestorationError`（`InvalidInput`, `ModelLoadError`, `ImageTooLarge`, `UnsupportedFeature`, `InferenceError`, `Io`, `Cancelled`）
- `src/types.rs`: `ScaleMode`（`X1`/`X2`）、`ClassicalConfig`、`ModelSource`（`Path`/`Bytes`）、`ModelSpec`、`RestorationMethod`（`Original`/`Classical`/`OnnxModel`）、`TextRegionConfig`、`RegionPolicy`（`TextPrioritized`/`FullPage`/`CustomMask`）、`RestorerConfig`、`RestoreRequest`、`MaskStats`、`RestorationResult` と全 `validate()`
- `src/classical.rs`: `upscale_original_2x`（`CatmullRom`）、`restore_classical_1x`（分離可能移動和の局所背景白化＋インク濃化＋エッジ保持アンシャープ）、`restore_classical_2x`（`Lanczos3` 拡大＋鮮鋭化）
- `src/mask.rs`: 純 Rust 軽量文字優先ソフトマスク推定（局所背景差・勾配・彩度保護・膨張・フェザーぼかし・`min_text_ratio` フォールバック）および線形フェザー合成（重み和 `1.0`、2x 時はマスクを `Triangle` 拡大）
- `src/tiling.rs`: 1x/2x 対応オーバーラップタイル分割/結合（reflect pad・線形ランプ重み・非有限値検出）
- `src/onnx.rs`: `tract-onnx 0.23.11` ロード（`.onnx`/ディレクトリ `model.onnx`/メモリバイト列）・任意 SHA-256 検証・静的形状出力 `[1, 3, tile*s, tile*s]` 検証・プランキャッシュ・`--no-default-features` スタブ
- `src/restorer.rs`: `Restorer`（`Send + Sync`、`warmup`, `estimate_text_mask`, `restore_image`, `restore_batch`）
- `tests/pure_rust_guard.rs`: `Cargo.lock` のネイティブ推論ランタイム非混入およびコア `Cargo.toml` 境界ガード
- `tests/restoration_e2e.rs`: PBI-34 の全 BDD シナリオ E2E テスト（テスト内で最小 ONNX opset 17 protobuf を動的生成し、`.onnx` バイナリをコミットせずオフライン完結）

## 計画書からの実測差分

- `tract-core 0.23.11` の `RunnableModel<F, O>` は型引数 2 つであり、`into_runnable()` が `Arc<RunnableModel<TypedFact, Box<dyn TypedOp>>>` を返すため型エイリアスを修正した。
- ONNX `AttributeProto.s`（文字列属性）のフィールド番号は `4`（`5` は `TensorProto t`）のため、テスト内最小 protobuf エンコーダを修正した。
- `crates/doc-restoration` で未使用だった `serde_json` を削除し、`--no-default-features` ビルド時も warnings ゼロになるよう `mod tiling` / `onnx` 補助関数 / `test_onnx_builder` に `cfg` と `PlanCache::new()` を整理した。

## 検証結果

| コマンド | 結果 |
| --- | --- |
| `RUSTC_WRAPPER="" cargo fmt --all -- --check` | 終了コード 0 |
| `RUSTC_WRAPPER="" cargo clippy --offline --all-targets -- -D warnings` | 終了コード 0（警告 0） |
| `RUSTC_WRAPPER="" cargo clippy --offline -p doc-restoration --no-default-features --all-targets -- -D warnings` | 終了コード 0（警告 0） |
| `RUSTC_WRAPPER="" cargo test --offline` | 終了コード 0（unit 18 + pure_rust_guard 2 + restoration_e2e 4 = 24 passed） |
| `RUSTC_WRAPPER="" cargo test --offline --doc` | 終了コード 0（doctest 1 passed） |
| `RUSTC_WRAPPER="" cargo test --offline -p doc-restoration --no-default-features --lib` | 終了コード 0（17 passed） |
| `RUSTC_WRAPPER="" cargo check --offline -p doc-restoration --features download` | 終了コード 0 |
| `make ci` | 終了コード 0（Python `Ran 215 tests / OK (skipped=61)`、`check-docs-charset.py` OK） |

`Cargo.lock` に `ort`、`ort-sys`、`onnxruntime`、`onnxruntime-sys`、`opencv`、`pdfium-render` は含まれていないことを `tests/pure_rust_guard.rs` で自動検証した。

## 未実施・次フェーズ範囲

- 学習済み実モデル重みの接続・目視品質評価は PBI-37 で実施する（`.onnx` 重みは引き続き Git 非管理）。
- 純 Rust PDF/JPEG/PNG パイプラインと共有アプリ層・CLI は **PBI-35** で実装する。
- Tauri v2 目視評価デスクトップ GUI は **PBI-36** で実装する。
- crates.io 公開仕上げ・固定 URL マニフェスト・`pdfukei` 連携ドキュメントは **PBI-25** で実施する。
