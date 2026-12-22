# PBI-36 結果メモ: Tauri v2 目視評価デスクトップ GUI（`doc-restoration-gui`）

## 結論

ゼロビルドの Tauri v2 デスクトップ GUI（`gui/src-tauri` + `gui/dist/`）、純 Python 標準ライブラリのみのアイコン生成、macOS `.app` バンドル・E2E スクリプト、3-OS CI ワークフロー、および未署名バイナリ初回起動手順を実装し、全自動テスト・警告ゼロ `clippy -D warnings`・ビルド・バンドル検証を達成した。実デスクトップ画面での手動目視スモーク操作は未実施のため、`User Action Required` として PBI-36 の該当 DoD チェックを未チェックのまま残す。

## 実装構成

- Workspace 構成: ルート `Cargo.toml` の `members` に `"gui/src-tauri"` を追加。`default-members`（`crates/doc-restoration`, `crates/doc-restoration-cli`）には含めないため、既定 `cargo build` / `cargo test` は引き続き WebView 非依存の純 Rust を維持する。
- `gui/src-tauri/`（`doc-restoration-gui`）:
  - `Cargo.toml`, `build.rs`, `tauri.conf.json`（`withGlobalTauri: true`, `frontendDist: "../dist"`, `dragDropEnabled: true`）, `capabilities/default.json`（`core:default`, `dialog:default`）
  - `src/main.rs`: `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`、`doc-restoration-cli` の共有 API を呼ぶ薄い IPC 層（`get_app_version`, `default_export_path`, `inspect_document`, `render_comparison`, `export_document`, `cancel_export`, `reveal_in_finder`）、`spawn_blocking` 非同期実行、LRU 有界キャッシュ（ページ 8 件、プレビュー 12 件）、`doc-restoration://progress` 進捗通知、単体テスト 4 件
- `gui/dist/{index.html, styles.css, app.js}`: ゼロビルド Vanilla HTML/CSS/ES Modules（Node/npm/外部 CDN 不使用、`[hidden] { display: none !important; }`、ライト/ダーク適応、D&D・ファイル選択・ページ送り・分割スライダー/並列表示/文字マスクオーバーレイ・物理座標同期ズーム 100%〜400% & パン・書き出し・キャンセル・`textContent` XSS 対策）
- `scripts/generate-icon.py` および生成済み `gui/src-tauri/icons/{icon.png, icon.icns, icon.ico}`（Python 標準ライブラリ `zlib` + `struct` のみ）
- `scripts/build-macos-app.sh` / `scripts/e2e-gui.sh`（`CARGO_TARGET_DIR` 解決、`plutil -lint`、Mach-O・ICNS 検証）
- `.github/workflows/ci.yml`: 3-OS CI（`ubuntu-latest` 純 Rust コア/CLI + Python + CP932、`macos-latest` workspace + JS/shell、`windows-latest` workspace）
- `Makefile`（Rust/GUI ターゲット追記）、`README.md`（CLI/GUI 起動例・OS 対応表・未署名初回起動手順）

## 検証結果

- `RUSTC_WRAPPER="" cargo fmt --all -- --check`: 終了コード 0
- `RUSTC_WRAPPER="" cargo clippy --offline --all-targets -- -D warnings`: 終了コード 0（警告 0）
- `RUSTC_WRAPPER="" cargo clippy --offline --workspace --all-targets -- -D warnings`: 終了コード 0（警告 0）
- `RUSTC_WRAPPER="" cargo test --offline --workspace`: 終了コード 0（計 37 passed: `doc-restoration` unit 18 + `pure_rust_guard` 2 + `restoration_e2e` 4 + `doc-restoration-cli` unit 4 + `cli_e2e` 5 + `doc-restoration-gui` unit 4）
- `RUSTC_WRAPPER="" cargo test --offline --doc`: 終了コード 0（1 passed）
- `RUSTC_WRAPPER="" cargo check --offline -p doc-restoration --no-default-features`: 終了コード 0
- `RUSTC_WRAPPER="" cargo check --offline -p doc-restoration --features download`: 終了コード 0
- `node --check gui/dist/app.js` / `bash -n scripts/build-macos-app.sh scripts/e2e-gui.sh`: 終了コード 0
- `RUSTC_WRAPPER="" ./scripts/e2e-gui.sh`: 終了コード 0（`release` ビルド `dist/doc-restoration.app` 生成、`Info.plist: OK`、Mach-O・`Mac OS X icon` 検証 OK、`e2e-gui: OK`）
- `make ci`: 終了コード 0（Python `Ran 215 tests / OK (skipped=61)`、`scripts/check-docs-charset.py` OK）
- 3-OS CI（PR 上の `ci.yml`）: PR 作成後に確認

## User Action Required（手動目視スモーク）

- 実デスクトップ環境で `dist/doc-restoration.app`（または `cargo run -p doc-restoration-gui`）を起動し、合成スキャン PDF またはローカルの `eval-local/` 資料を D&D で開いて以下を確認する（実入試 PDF・キャプチャはコミットしない）:
  - 分割スライダー・並列表示・文字マスクオーバーレイの切り替え
  - 1x 対 2x の物理座標同期ズーム（全体/100%/200%/400%）とパン
  - 現在頁 PNG 保存・全頁 PDF 書き出し・進捗表示・キャンセル・Finder 表示
