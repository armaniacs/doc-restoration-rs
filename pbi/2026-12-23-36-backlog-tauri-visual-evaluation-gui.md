# PBI: Tauri v2 目視評価デスクトップ GUI（`doc-restoration-gui`）

## ユーザーストーリー
入試問題などのスキャン PDF・JPEG・PNG を扱う人間ユーザーとして、独立したデスクトップアプリで原本と復元結果（1x/2x、古典/ONNX、文字優先/全頁一様）を拡大・分割・マスク表示で直感的に見比べ、気に入った結果を PDF や画像として保存したい、なぜなら CLI や数値指標だけでは印刷物のような見やすさや細画・ルビ・図版保護を正確に判断できないから

## 優先度
- ラウンド 2 内順位: 3 / 4（PBI-35 完了後。PBI-37 の人間目視評価ループの器になる）
- RICE 目安: 4.80（Reach=8 / Impact=3.0 / Confidence=0.75 / Effort=3.75）
- 根拠: `pdfukei` 流の Tauri v2 + ゼロビルド Vanilla HTML/CSS/ES Modules 構成により、Node/npm ビルド複雑性を避けつつ `.app` / `.exe` で直感的な目視比較を実現する。設計書は [2026-12-23-human-centric-text-first-restoration-design.md](../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)。

## ビジネス価値
- ユーザーがファイルを開き、スライダー分割・並列表示・文字マスクオーバーレイ・物理座標同期ズームで文字のキレと図版保護を即座に判断できる
- PBI-37 以降の 1x/2x モデル改善において、手元実スキャンでの素早い人間目視フィードバックループを実現する
- 測定方法: Rust IPC 単体テスト、`node --check gui/dist/app.js`、`bash -n scripts/*.sh`、`./scripts/e2e-gui.sh`（macOS `.app`・`plutil -lint`・バイナリ/アイコン検査）、既定 `cargo test` 純 Rust 維持、3-OS CI 全緑

## BDD受け入れシナリオ

```gherkin
Scenario: PDF または画像を開いて A/B 比較・文字マスク表示・同期ズームで目視確認できる
  Given ユーザーがデスクトップ GUI を起動している
  When  ドラッグ＆ドロップまたはファイル選択で PDF・JPEG・PNG を開き、A と B の方式・倍率（1x/2x）・領域モード（文字優先/全頁一様）を選ぶ
  Then  分割スライダー・並列表示・文字マスクオーバーレイを切り替えられ、物理座標を揃えた同期ズーム（全体/100%/200%/400%）とパンで比較できる
  And   展開・推論・マスク生成中も UI スレッドは固まらず、処理時間とフォールバック有無がステータスに表示される

Scenario: 現在ページまたは全ページを書き出し、進捗表示と OS ファイラ表示ができる
  Given PDF または画像が読み込まれ復元条件が選択されている
  When  現在ページの保存（PNG/JPEG）または全ページの PDF 書き出しを実行する
  Then  進捗イベントで処理中のページ数と経過時間が更新され、完了時にアトミック保存されたファイルを OS ファイラで表示できる

Scenario: 未対応ファイル・破損モデル・キャンセル時に UI が復帰し壊れたファイルを残さない
  Given 暗号化 PDF、SHA-256 不一致モデル、または処理中のキャンセル操作が発生する
  When  GUI がバックエンド処理の結果を受け取る
  Then  日本語の明確なエラーメッセージまたはキャンセル完了を表示して操作可能状態に戻り、部分出力ファイルを残さない
```

## 受け入れ基準
- [x] **ゼロビルド Tauri v2 構成**:
  - `gui/src-tauri/`（`doc-restoration-gui`）を Workspace メンバに追加し、`default-members` には含めない（既定 `cargo build`/`cargo test` は純 Rust 維持）
  - `gui/dist/{index.html, styles.css, app.js}` は Plain HTML/CSS/ES Modules（`"frontendDist": "../dist"`、`"withGlobalTauri": true`）。`node_modules` / Vite / Webpack を導入しない
  - `gui/dist/styles.css` 冒頭に `[hidden] { display: none !important; }` を置く
  - `gui/src-tauri/src/main.rs` 冒頭に `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` を置く
  - `get_app_version` コマンドで `env!("CARGO_PKG_VERSION")` を返す
- [x] **ロジック非重複と非同期設計**:
  - `gui/src-tauri/src/main.rs` は `doc-restoration-cli` の共有アプリ層を呼ぶ薄い IPC 層に徹し、復元・PDF・バリデーションロジックを複製しない
  - PDF 展開・推論・マスク生成・書き出しは `tauri::async_runtime::spawn_blocking` で実行し、進捗は `doc-restoration://progress` イベントで通知する
  - 展開済みページ画像・直近プレビューは上限付きメモリキャッシュ（有界キャッシュ）で保持する
  - 既定経路で外部通信を行わず、完全ローカルで動作する
- [x] **MVP 機能（体感・比較・書き出し）**:
  - PDF/JPEG/PNG の D&D およびファイル選択ダイアログ、ページ送り（前頁・次頁・番号指定）
  - A/B 自由比較（原本 vs 復元、古典 1x vs ONNX 2x、文字優先 vs 全頁一様 等）、ローカル ONNX モデル参照
  - 3 つの表示モード: スライダー分割・並列表示・文字優先マスクオーバーレイ
  - 物理ページ座標を揃えた同期ズーム（全体/100%/200%/400%）とパン
  - 現在ページ（PNG/JPEG）および全ページ（PDF）の書き出し、処理キャンセル、完了後の OS ファイラ表示（`#[cfg(target_os = ...)]` で macOS `open -R` / Windows `explorer /select,`）
- [x] **配布基盤（`pdfukei` 流）**:
  - 純 Python 標準ライブラリのみのアイコン生成スクリプト `scripts/generate-icon.py`（`icon.png`, `icon.icns`, `icon.ico`）
  - `scripts/build-macos-app.sh`、`scripts/e2e-gui.sh`（ファイル確認、`node --check`、`cargo test -p doc-restoration-gui`、`.app`、`plutil -lint`、Mach-O・アイコン確認）
  - 3-OS CI（`ubuntu-latest` コア/CLI、`macos-latest`・`windows-latest` workspace）、未署名バイナリの初回起動手順（macOS Gatekeeper / Windows SmartScreen）の文書化

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- `./scripts/e2e-gui.sh` により、`gui/dist/` 存在・`node --check`・Rust GUI テスト・macOS `.app` バンドル組み立て・`plutil -lint`・実行バイナリ・アイコン検証を自動実行する
- 手動目視スモーク（結果メモへ証跡記録）: 合成スキャン PDF を D&D で開き、分割/並列/マスク・100%〜400% 同期ズーム・2x PDF 書き出し・キャンセルが動くことを確認する

### 統合テスト
- IPC コマンドの引数変換が `doc-restoration-cli` の共有 `AppOptions::validate()` と一致し、エラー型が UI 向けメッセージへ正しく変換されることをテストする
- 有界キャッシュの上限超過時に古いエントリが破棄されることを単体/統合テストで確認する

### 単体テスト
- `gui/src-tauri/src/main.rs` 内でオプション変換、出力ファイル名/パス解決、物理座標同期ズームの計算ロジック、キャンセルフラグ制御をテストする
- `scripts/generate-icon.py` 出力の PNG/ICNS/ICO ヘッダおよびサイズ検証

## 実装アプローチ
- **Outside-In**: `doc-restoration-cli` の共有 API に合わせた IPC 契約とテストを先に定義し、`scripts/generate-icon.py` → `gui/src-tauri` IPC 層 → `gui/dist/`（開く・表示 → A/B 分割/並列/マスク/同期ズーム → 書き出し・進捗・キャンセル）→ バンドル・検証スクリプト・CI の順に縦スライスで組み上げる。

## 見積もり
8 SP （要チームでの見積もり。1 スプリントを超える見込みなら「MVP ビューア・書き出し」と「配布パッケージ・3-OS CI」に 2 分割して着手する）

## 技術的考慮事項
- 依存関係: Tauri v2（`gui/src-tauri` のみ）。ルート `default-members` ビルドには WebView 依存を入れない。
- 非機能要件: ブラインド採点ログ・フォルダ一括バッチ・有料コード署名/公証は MVP スコープ外。
- セキュリティ: Tauri capabilities は必要最小限（ダイアログ・D&D・ファイル読み書き・ファイラ表示）に絞る。

## 実装者向け注記

### 現状コードの確認（フェーズ 0 実施済み・2026-12-23）
```bash
find . -maxdepth 4 -not -path '*/.git/*' | sort
```
確認済み事実:
- `gui/`、`scripts/generate-icon.py`、`scripts/build-macos-app.sh`、`scripts/e2e-gui.sh`、`.github/workflows/ci.yml` は未作成。
- 既存の `.github/workflows/` は `pages.yml` のみ。
- 前提となる共有アプリ層 `crates/doc-restoration-cli` は PBI-35 で作成予定。

### 実装手順
1. `scripts/generate-icon.py` を作成・実行し、`gui/src-tauri/icons/{icon.png,icon.icns,icon.ico}` を生成する。
2. `gui/src-tauri/{Cargo.toml, build.rs, tauri.conf.json, capabilities/default.json, src/main.rs}` を作成し、IPC オプション変換と有界キャッシュの単体テスト（Red→Green）を書く。
3. `gui/dist/{index.html, styles.css, app.js}` をゼロビルドで構築する（D&D、ファイル選択、ページ送り、A/B 比較、分割/並列/マスク表示、物理同期ズーム・パン、書き出し・進捗・キャンセル）。
4. `scripts/build-macos-app.sh`・`scripts/e2e-gui.sh`・`.github/workflows/ci.yml`・未署名バイナリ初回起動手順（README/docs）を整備する。
5. `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js`、`bash -n scripts/*.sh`、`./scripts/e2e-gui.sh`、`make ci` を確認し、結果メモと台帳を更新する。

### 落とし穴
- **CSS `[hidden]` 上書き**: `styles.css` 冒頭に `[hidden] { display: none !important; }` を入れないと flex/grid が `hidden` 属性に勝ち、初期画面と読み込み済み画面が同時に表示される。
- **1x と 2x のズームズレ**: 画素数基準でズームすると 2x が 2 倍大きく表示されてしまう。常に「物理ページ幅（または 1x 相当論理サイズ）」基準で表示サイズを揃え、同じ位置を拡大する。
- **Windows のコンソールウィンドウ出現**: `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` を忘れない。
- **`iconutil` の不安定さ**: macOS の `iconutil` ではなく Python 標準ライブラリ（`zlib` + `struct`）で ICNS/ICO バイナリを直接組み立てる。
- **巨大画像の IPC 転送・メモリ膨張**: 高解像度 2x ページを無制限キャッシュしたり無圧縮 Base64 で毎回再送しない。有界キャッシュとローカル描画・必要時再取得で抑える。
- **スコープ肥大**: 本 PBI が大きくなりすぎたら、先に「ビューア・比較・書き出し」で完了させ、3-OS Release 配布・アテステーションは別 PBI に切り出す。

## Definition of Done
- [ ] 全 BDD シナリオに対応する自動テスト（および手動目視スモーク証跡）が完了している（自動テスト・`.app` 検証は完了。実画面手動目視スモークは `User Action Required`）
- [x] `gui/dist/` がゼロビルド（Node/npm 不使用）で動作し、`default-members` ビルドの純 Rust が維持されている
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`node --check gui/dist/app.js`、`./scripts/e2e-gui.sh`、`make ci` が全緑
- [ ] 結果メモ（スクリーンショットまたは確認記録。実入試 PDF は含めない）と台帳を更新している（結果メモ・台帳は更新済み。実画面手動確認記録のみ待ち）
