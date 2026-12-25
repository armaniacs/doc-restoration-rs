# PBI-35 結果メモ: 純 Rust PDF/JPEG/PNG パイプラインと CLI（`doc-restoration-cli`）

## 結論

純 Rust 完結の PDF/JPEG/PNG 入出力パイプライン・共有アプリ層（`lib.rs`）・CLI バイナリ（`doc-restoration`）を `crates/doc-restoration-cli` に実装し、PBI-35 の全受け入れ基準・BDD シナリオ・警告ゼロ検証を達成した。あわせて PBI-34 のフォローアップ 2 点（`classical.rs`/`error.rs` の fmt 整形、`.gitignore` への `/research/**/Cargo.lock` 追加）と、白紙ページでもモデル欠落・改ざんを早期拒否する `Restorer::restore_image` の修正を実施した。

## 純 Rust PDF レンダラ選定スパイク結果

| クレート | 版 | ライセンス | MSRV | 役割 | 選定結果 |
| --- | --- | --- | --- | --- | --- |
| `hayro` | `0.10.0` | `Apache-2.0 OR MIT` | `1.92` | 複合・ベクタ・特殊圧縮（CCITT/JBIG2/JPEG2000）PDF の純 Rust CPU ラスタライズ（`#![forbid(unsafe_code)]`、既定 `[embed-fonts, embed-cmaps]`） | **採用** |
| `lopdf` | `0.48.0` | `MIT` | `1.88` | PDF 検査・単一スキャン画像直接抽出・物理寸法（pt）維持 PDF 再構成（`default-features = false, features = ["rayon"]`） | **採用** |
| `clap` / `tempfile` | `4.6` / `3.27` | `MIT OR Apache-2.0` | - | CLI パーサ / アトミック一時ファイル置換 | **採用** |

- `cargo tree --offline -p doc-restoration-cli --edges normal` および `Cargo.lock` 検査で、`ort`、`ort-sys`、`onnxruntime`、`opencv`、`pdfium`、`mupdf`、`poppler` の非混入を確認した。
- `crates/doc-restoration` の MSRV（`1.80`）と依存境界は維持し、`crates/doc-restoration-cli/Cargo.toml` のみ `rust-version = "1.92"` を個別指定した。
- A4 ベクタ PDF の `hayro 0.10.0` 150 DPI レンダリング時間（Apple Silicon, debug ビルド実測）: **135 ms（1240x1753 px）**。

## 実装構成と PBI-36 GUI 向け共有 API

- `crates/doc-restoration-cli/src/error.rs`: `AppError`（`InvalidInput`, `UnsupportedFormat`, `UnsupportedPdf`, `Restoration`, `Io`, `Cancelled`）
- `crates/doc-restoration-cli/src/options.rs`: `InputFormat`, `OutputFormat`, `MethodChoice`, `RegionChoice`, `ProgressEvent`, `RestoreOptions`（`validate`, `to_restore_request`, `build_request_for_method`）、`detect_input_format`, `detect_output_format`, `parse_page_range`, `parse_compare_methods`
- `crates/doc-restoration-cli/src/pdf.rs`: `PageGeometry`, `PageInfo`, `DocumentInfo`, `inspect_pdf`（`/CropBox`・`/MediaBox`・`/Rotate` 継承解決、暗号化拒否）、`load_pdf_page_image`（展開前画素上限チェック、単一スキャン画像直接抽出＋`hayro` レンダリング）、`write_pdf_from_pages`（元の物理寸法 pt を維持して JPEG 埋め込み、2x 時は実効 DPI 2 倍、一時ファイル置換）
- `crates/doc-restoration-cli/src/pipeline.rs`: `inspect_input`, `load_page`, `preview_page`（任意で文字マスク返却）, `restore_file`（進捗・キャンセル・アトミック保存・フォールバック頁記録）, `compare_file`（方式別 PNG + 左右並列比較 PNG）, `save_image_atomic`
- `crates/doc-restoration-cli/src/main.rs`: `inspect` / `restore` / `compare` サブコマンド（`clap` パースと表示のみの薄い層）
- `crates/doc-restoration-cli/tests/cli_e2e.rs`: テスト内合成 PDF による BDD E2E（`.pdf` 非コミット）

## 実測検証結果

- `RUSTC_WRAPPER="" cargo fmt --all -- --check`: 終了コード 0
- `RUSTC_WRAPPER="" cargo clippy --offline --all-targets -- -D warnings`: 終了コード 0（警告 0）
- `RUSTC_WRAPPER="" cargo clippy --offline -p doc-restoration --no-default-features --all-targets -- -D warnings`: 終了コード 0（警告 0）
- `RUSTC_WRAPPER="" cargo test --offline`: 終了コード 0（計 33 passed: `doc-restoration` unit 18 + `pure_rust_guard` 2 + `restoration_e2e` 4 + `doc-restoration-cli` unit 4 + `cli_e2e` 5）
- `RUSTC_WRAPPER="" cargo test --offline --doc`: 終了コード 0（1 passed）
- `RUSTC_WRAPPER="" cargo check --offline -p doc-restoration --no-default-features`: 終了コード 0（`sha2` unused_dependencies 警告 1 件は `tract` 有効時使用のため既知）
- `RUSTC_WRAPPER="" cargo check --offline -p doc-restoration --features download`: 終了コード 0
- `make ci`: 終了コード 0（Python `Ran 215 tests / OK (skipped=61)`、`scripts/check-docs-charset.py` OK）

## テストで見つかった不具合と修正

- `cli_e2e` の異常系テストで、全面単色（文字未検出フォールバック対象）の 32x32 PNG に対し `--method onnx --model /nonexistent/missing.onnx` を指定した際、`Restorer::restore_image` が `fallback_triggered` を先に返してモデル読み込みをスキップする問題を発見した。`fallback_triggered` 判定より前に `self.cache.get_or_build(spec, self.cfg.use_plan_cache)?` で fail fast するよう修正し、回帰テスト通過を確認した。

## 未実施・次フェーズ範囲

- Tauri v2 目視評価デスクトップ GUI・アイコン生成・`.app` バンドル・3-OS CI は **PBI-36** で実装する。
- 1x/2x 印刷物品質モデルの再設計・学習・人間目視評価は **PBI-37** で実施する。
