# PBI: 純 Rust PDF/JPEG/PNG パイプラインと CLI（`doc-restoration-cli`）

## ユーザーストーリー
入試問題などのスキャン PDF や画像を手元に持つ利用者・開発者として、外部ツールを入れずに CLI から PDF/JPEG/PNG を検査・復元・並列比較したい、なぜなら GUI を待たずとも実際のスキャン資料で 1x/2x や文字優先モードの違いを即座に目視確認し、印刷時に実寸でくっきりした出力を得たいから

## 優先度
- ラウンド 2 内順位: 2 / 4（PBI-34 完了後。PBI-36 GUI の共有アプリ層を提供）
- RICE 目安: 5.60（Reach=8 / Impact=3.0 / Confidence=0.70 / Effort=3.0）
- 根拠: 共有アプリ層 `lib.rs` に PDF/JPEG/PNG 入出力・オプション検証・進捗通知を集約することで、CLI と GUI の重複実装を防ぎ、純 Rust 単体完結の土台を完成させる。設計書は [2026-12-23-human-centric-text-first-restoration-design.md](../../docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)。

## ビジネス価値
- 手元のスキャン PDF/JPEG/PNG をコマンド 1 つで復元（1x/2x、古典/ONNX、文字優先/全頁一様）し、比較画像を生成できる
- 2x 超解像 PDF でも物理ページ寸法（pt）を維持して実効 DPI を 2 倍にするため、そのまま実寸印刷しても拡大崩れしない
- 測定方法: 合成スキャン PDF（単一画像・複合）・JPEG・PNG の `inspect` / `restore` / `compare` E2E テスト、2x 出力 PDF の物理寸法不変＋画素数 2 倍テスト、失敗時の一時ファイル非残留テスト全緑

## BDD受け入れシナリオ

```gherkin
Scenario: 2x 超解像でスキャン PDF を復元しても物理ページ寸法を維持し実効 DPI を 2 倍にする
  Given A4 物理寸法（pt）を持つ合成スキャン PDF がある
  When  doc-restoration restore を --scale 2x --method classical --region text-first で実行する
  Then  出力 PDF が生成され、物理ページ寸法（pt）は入力と一致したまま埋め込み画像の縦横画素数が 2 倍になる
  And   外部コマンド（pdftoppm 等）を呼び出さずに純 Rust のみで処理が完了する

Scenario: compare サブコマンドで複数方式の比較画像を出力する
  Given 合成 JPEG/PNG または PDF がある
  When  doc-restoration compare --methods original,classical --scale 1x を実行する
  Then  指定ディレクトリに方式別 PNG と並列比較画像が出力され、目視で違いを確認できる

Scenario: 暗号化 PDF や破損 PDF・不正オプションでは明示エラーになり壊れた出力を残さない
  Given 暗号化された PDF、破損した PDF、または存在しないモデルパスがある
  When  doc-restoration inspect または restore を実行する
  Then  構造化エラーに対応するメッセージと非ゼロ終了コードで停止し、出力先へ部分ファイルを残さない
```

## 受け入れ基準
- [x] **ワークスペースと責務分離**:
  - `crates/doc-restoration-cli` を Workspace メンバ（および `default-members`）に追加する
  - `lib.rs` に型付きオプション（`AppOptions::validate()` 等）、PDF/JPEG/PNG 入出力、ページ範囲解析、復元・比較・検査の共有ワークフロー、進捗コールバックを集約する
  - `main.rs` は CLI 引数パースと `lib.rs` 呼び出し・表示のみの薄い層にする（後の PBI-36 GUI と重複ゼロにする）
- [x] **純 Rust PDF パイプライン**:
  - 着手時の初期スパイクで、MIT/Apache-2.0 の純 Rust PDF レンダラ候補（`hayro` 等）のライセンス・描画精度・依存ツリー・純 Rust ビルド可否を実測し、採用クレートと制約を記録する
  - 入力経路 1: 単一埋め込みスキャン画像ページは不要な再サンプリングを避けて直接抽出する
  - 入力経路 2: 複合画像・ベクタ文字・図形・回転を含むページは選定した純 Rust レンダラで指定 DPI（既定 150 DPI）へ展開する
  - 出力経路: `lopdf` 等で PDF を再構成し、2x 超解像時も元の物理ページ寸法（pt）を維持して実効解像度（DPI）を 2 倍にする
  - JPEG/PNG 入力は `image` で直接読み込み、PNG（既定）または JPEG（`--jpeg-quality` 指定可）で出力する
- [x] **CLI サブコマンド**:
  - `doc-restoration restore <input> -o <output> [--scale 1x|2x] [--method classical|onnx] [--model <path>] [--region text-first|full-page] [--pages 1-5] [--dpi 150] [--jpeg-quality 90]`
  - `doc-restoration compare <input> -o <dir> --methods original,classical,onnx:<path> [--scale 1x|2x] [--region text-first|full-page] [--pages 1-5] [--dpi 150]`
  - `doc-restoration inspect <input>`（PDF ページ数・物理寸法 pt・埋め込み画像解像度・推定 DPI の表示）
- [x] **安全性・エラー処理**:
  - 暗号化 PDF・破損 PDF・未対応拡張子・不正ページ範囲・欠落モデル・画素上限超過を構造化エラーで明示する
  - ファイル書き出しは一時ファイル経由のアトミック置換とし、失敗時に部分ファイルを残さない
  - フォールバック発生（全面図版等）時は CLI ログへ明記する
  - `Cargo.lock` の GPL/AGPL およびネイティブ推論ランタイム非混入を維持する

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- 合成スキャン PDF（単一画像ページ・複合ページ）と JPEG/PNG に対し、CLI バイナリ経由で `inspect` / `restore`（1x/2x）/ `compare` を実行し、終了コード・出力ファイル・寸法を確認する
- 暗号化または破損 PDF、未対応拡張子、不正 `--pages` 指定で非ゼロ終了し、出力ファイルが作成されないことを確認する

### 統合テスト
- 2x 出力 PDF を再読込し、物理ページ寸法（pt）が入力と許容誤差内で一致し、埋め込み画像の画素数が縦横 2 倍であることを自動検証する
- 進捗コールバックのページ番号・総数・順序が `lib.rs` 呼び出し時に期待どおり発火することを確認する
- 一時ファイル置換で失敗時（出力先ディレクトリ不正や中断）に壊れた目標ファイルが残らないことを確認する

### 単体テスト
- ページ範囲パーサ（単一・範囲・逆順・0 指定・範囲外）、出力拡張子解決、`AppOptions::validate()`
- 単一画像ページ判定ロジックと物理寸法（pt）→ 推定 DPI 換算
- `compare` の方式指定パーサ（`original`, `classical`, `onnx:<path>`）

## 実装アプローチ
- **スパイク先行 + Outside-In**: まず純 Rust PDF レンダラ候補（`hayro` 等）を小検証してライセンスとビルドを確認し、次に `restore` / `compare` / `inspect` の E2E テスト（Red）を作成してから、共有 `lib.rs` → CLI `main.rs` の順に Green 化する。

## 見積もり
5 SP （要チームでの見積もり）

## 技術的考慮事項
- 依存関係: `doc-restoration`（workspace path 依存）、`lopdf`、スパイク選定した MIT/Apache-2.0 純 Rust PDF レンダラ、`clap`、`image`、`tempfile`（または自前一時置換）等。`pdftoppm` 等の外部プロセス依存は入れない。
- テスタビリティ: PDF テストフィクスチャはコード上で合成生成し、実入試 PDF や個人データをリポジトリに置かない。
- 非機能要件: 巨大 PDF や高 DPI 2x 展開でのメモリ膨張を防ぐため画素上限チェックを展開前に行う。
- 依存先: PBI-34。後続: PBI-36。

## 実装者向け注記

### 現状コードの確認（フェーズ 0 実施済み・2026-12-23）
```bash
find . -maxdepth 4 -not -path '*/.git/*' | sort
```
確認済み事実:
- `crates/doc-restoration-cli/` は未作成。PDF 抽出・レンダリング・再構成・CLI サブコマンドはすべて未実装。
- 前提となる `crates/doc-restoration` は PBI-34 で作成予定。

### 実装手順
1. 純 Rust PDF レンダラ候補（`hayro` 等）のライセンス（MIT/Apache-2.0）・依存ツリー・ベクタ/画像混在 PDF 描画可否・A4 150 DPI 展開速度をスパイク確認し、選定根拠を結果メモへ残す。
2. `crates/doc-restoration-cli` を Workspace と `default-members` に追加し、失敗する `inspect` / `restore`（1x/2x）/ `compare` E2E テストを書く。
3. 共有アプリ層 `lib.rs`（オプション検証、JPEG/PNG 入出力、PDF 直接抽出＋レンダリング、物理寸法維持 PDF 再構成、進捗通知、アトミック書き出し）を実装する。
4. 薄い `main.rs`（`clap` 等）を配線し、全テストとエラー・フォールバック出力を確認する。
5. `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`make ci` を実行し、結果メモと台帳を更新する。

### 落とし穴
- **PDF レンダラのライセンス・依存確認漏れ**: 候補クレートが GPL/AGPL や C/C++ ビルド依存・重すぎる描画バックエンドを持ち込まないか必ず `cargo tree` とライセンスで検証する。未検証のクレートを設計書の例示だけで採用しない。
- **PDF の回転メタデータ（`/Rotate`）**: スキャン PDF は `/Rotate 90/180/270` や CropBox と MediaBox の差を持つことがある。物理寸法維持と画像抽出時の向きズレを単体テストで確認する。
- **2x 出力 PDF の拡大表示**: 画素数だけ 2 倍にして MediaBox を 2 倍にすると印刷時に巨大なページになる。MediaBox（pt）は元サイズを維持し、描画行列（cm）で実効 DPI を 2 倍にする。
- **共有層への CLI 依存漏れ**: `lib.rs` が標準出力への `println!` や `std::process::exit` に依存すると PBI-36 GUI から再利用できなくなる。結果は戻り値とコールバックで返す。

## Definition of Done
- [x] 全 BDD シナリオが自動テストとして実装されパスしている
- [x] 純 Rust PDF レンダラ選定結果（ライセンス・依存・制約）が結果メモに記録されている
- [x] 2x 出力 PDF の物理寸法不変＋画素数 2 倍が自動テストで検証されている
- [x] `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`make ci` が全緑
- [x] 結果メモと台帳（`pbi/README.md`・ラウンド台帳）を更新している
