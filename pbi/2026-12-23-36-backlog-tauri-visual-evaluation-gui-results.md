# PBI-36 結果メモ: Tauri v2 目視評価デスクトップ GUI（`doc-restoration-gui`）

## 結論

ゼロビルドの Tauri v2 デスクトップ GUI（`gui/src-tauri` + `gui/dist/`）、純 Python 標準ライブラリのみのアイコン生成、macOS `.app` バンドル・E2E スクリプト、3-OS CI ワークフロー、および未署名バイナリ初回起動手順を実装し、さらに自動実アプリ検証（2 層構成: Rust IPC 契約テスト + 実 Tauri v2 WKWebView セルフスモーク `--features smoke`）を組み込んで検証中に発見した実 UI バグ 2 件を修正・全自動検証パスした。

## 実装構成

- Workspace 構成: ルート `Cargo.toml` の `members` に `"gui/src-tauri"` を追加。`default-members`（`crates/doc-restoration`, `crates/doc-restoration-cli`）には含めないため、既定 `cargo build` / `cargo test` は引き続き WebView 非依存の純 Rust を維持する。
- `gui/src-tauri/`（`doc-restoration-gui`）:
  - `Cargo.toml`, `build.rs`, `tauri.conf.json`（`withGlobalTauri: true`, `frontendDist: "../dist"`, `dragDropEnabled: true`）, `capabilities/default.json`（`core:default`, `dialog:default`）
  - `src/main.rs`: `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`、`doc-restoration-cli` の共有 API を呼ぶ薄い IPC 層（`get_app_version`, `default_export_path`, `inspect_document`, `render_comparison`, `export_document`, `cancel_export`, `reveal_in_finder`）、`spawn_blocking` 非同期実行、LRU 有界キャッシュ（ページ 8 件、プレビュー 12 件）、`doc-restoration://progress` 進捗通知、単体・IPC 契約テスト 7 件
  - `src/smoke.rs` + `src/smoke_driver.js`（`--features smoke` かつ環境変数 `DOC_RESTORATION_SMOKE_REPORT` 指定時のみ起動）: 合成 2 頁 A4 PDF・キャンセル用 8 頁 PDF・破損 PDF を一時生成し、本物の WKWebView + 本物の Rust IPC 上で 10 項目の自動スモークを実行し JSON レポート出力後に自動終了する（90 秒ウォッチドッグ付き）。通常ビルド・通常起動には影響しない
- `gui/dist/{index.html, styles.css, app.js}`: ゼロビルド Vanilla HTML/CSS/ES Modules（Node/npm/外部 CDN 不使用、`[hidden] { display: none !important; }`、ライト/ダーク適応、D&D・ファイル選択・ページ送り・分割スライダー/並列表示/文字マスクオーバーレイ・物理座標同期ズーム 100%〜400% & パン・書き出し・キャンセル・`textContent` XSS 対策）
- `scripts/generate-icon.py` および生成済み `gui/src-tauri/icons/{icon.png, icon.icns, icon.ico}`（Python 標準ライブラリ `zlib` + `struct` のみ）
- `scripts/build-macos-app.sh` / `scripts/e2e-gui.sh`（`CARGO_TARGET_DIR` 解決、`plutil -lint`、Mach-O・ICNS 検証、macOS での自動 WKWebView スモーク実行。`SKIP_GUI_SMOKE=1` で抑止可）
- `.github/workflows/ci.yml`: 3-OS CI（`ubuntu-latest` 純 Rust コア/CLI + Python + CP932、`macos-latest`・`windows-latest` workspace + `--features smoke` clippy）
- `.gitignore`: Tauri v2 ビルド生成物 `/gui/src-tauri/gen/` を追加

## 自動スモーク実装時に発見・修正した実バグ（2 件）

1. **書き出し完了表示・フォルダ表示の JSON キー名不一致**（`gui/dist/app.js`）
   - Rust 側 `RestoreSummary` は `snake_case`（`output_path`, `processed_pages`, `elapsed_ms`）を返すが、`app.js` が `camelCase`（`outputPath`, `processedPages`, `elapsedMs`）を参照していた。
   - 修正: `app.js` を `snake_case` に統一し、`tests::ipc_json_contract_matches_frontend_keys`（TDD Red -> Green）で再発防止を固定した。
2. **200% / 400% ズーム時の上端・左端パン到達不能**（`gui/dist/styles.css`）
   - `.viewer-viewport` の `align-items: center; justify-content: center;` により拡大フレームが負のスクロール領域へはみ出していた。
   - 修正: `.viewer-viewport` を `flex-start` に変更し、`.compare-split-frame` と `.side-by-side-wrap` に `margin: auto;` を設定した。

## 検証結果

### PR #11（3-OS CI 基盤実装）

- 3-OS CI run `51177779986`（HEAD `fcb4e0b`）: `check-core-linux` SUCCESS（3m54s）、`check-workspace-macos` SUCCESS（2m6s）、`check-workspace-windows` SUCCESS（14m33s）

### 自動スモーク・バグ修正（今回）

- `RUSTC_WRAPPER="" cargo fmt --all -- --check`: 終了コード 0
- `RUSTC_WRAPPER="" cargo clippy --offline --all-targets -- -D warnings`: 終了コード 0（警告 0）
- `RUSTC_WRAPPER="" cargo clippy --offline --workspace --all-targets -- -D warnings`: 終了コード 0（警告 0）
- `RUSTC_WRAPPER="" cargo clippy --offline -p doc-restoration-gui --features smoke --all-targets -- -D warnings`: 終了コード 0（警告 0）
- `RUSTC_WRAPPER="" cargo test --offline --workspace`: 終了コード 0（計 40 passed: `doc-restoration` unit 18 + `pure_rust_guard` 2 + `restoration_e2e` 4 + `doc-restoration-cli` unit 4 + `cli_e2e` 5 + `doc-restoration-gui` unit/IPC contract 7）
- `RUSTC_WRAPPER="" cargo test --offline --doc`: 終了コード 0（1 passed）
- `RUSTC_WRAPPER="" cargo check --offline -p doc-restoration --no-default-features`: 終了コード 0
- `RUSTC_WRAPPER="" cargo check --offline -p doc-restoration --features download`: 終了コード 0
- `node --check gui/dist/app.js` / `node --check gui/src-tauri/src/smoke_driver.js` / `bash -n scripts/build-macos-app.sh scripts/e2e-gui.sh`: 終了コード 0
- `make ci`: 終了コード 0（Python `Ran 215 tests / OK (skipped=61)`、`scripts/check-docs-charset.py` OK）
- `RUSTC_WRAPPER="" ./scripts/e2e-gui.sh`（macOS 実 WKWebView、`dist/doc-restoration.app` 再生成・検証 + 自動スモーク 10 項目、計 52,292 ms）: 終了コード 0（`e2e-gui: OK`）

| スモーク項目 | 結果 | 時間 | 実測結果 |
|---|---|---:|---|
| `initial_ui` | PASS | 0 ms | `version=v0.1.0` |
| `drag_drop_load` | PASS | 1027 ms | `file=synthetic_exam_2p.pdf, left=595x842, right=595x842` |
| `split_slider_and_modes` | PASS | 573 ms | `divider=28%, mask=595x842` |
| `scale_2x_physical_sync_zoom_and_pan` | PASS | 6317 ms | `widths={"1":794,"2":1587,"4":3175,"fit":445}, pan=(140,160)` |
| `page_navigation` | PASS | 6931 ms | `1 -> 2 -> 1` |
| `export_single_page_png_and_reveal` | PASS | 5607 ms | `書き出し完了 (1 頁, 5446 ms)` |
| `export_full_2x_pdf_with_progress` | PASS | 10748 ms | `書き出し完了 (2 頁, 10546 ms), progressEvents=3` |
| `cancel_export_recovery` | PASS | 20349 ms | `処理をキャンセルしました` |
| `error_recovery` | PASS | 694 ms | 破損 PDF・欠損 ONNX の日本語エラー表示と復帰を確認 |
| `disk_artifact_verification` | PASS | 3 ms | `outPageDims=[1190,1684]`, `outFullPages=2`, `595.28x841.89 pt`, `outFullEmbeddedDims=[1190,1684]`, `cancelFileAbsent=true`, `revealedCount=2` |

## 自動化対象外の境界

- macOS/Windows ネイティブの「開く」「保存」ファイルダイアログ実操作、Finder/エクスプローラーの実ウィンドウ起動（スモーク時はパス注入・呼び出し記録で確認）、未署名バイナリの Gatekeeper / SmartScreen 警告通過そのものは OS UI 領域のため自動化対象外。
- 「本番印刷物らしく気持ちよく見えるか」の主観的品質評価は PBI-37（人間目視評価ループ）で扱う。
