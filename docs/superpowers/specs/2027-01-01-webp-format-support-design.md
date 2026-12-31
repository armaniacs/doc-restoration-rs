# WebP フォーマット対応（CLI / GUI 入出力）設計書

- 日付: 2027-01-01
- 状態: 承認済み（実装中）
- 関連 PBI: [PBI-49](../../../pbi/archive/2027-01-01-49-backlog-webp-format-support.md)

## 目的

`doc-restoration-cli` と `doc-restoration-gui` で WebP を入力・出力の両方で扱えるようにする。
コアライブラリ `doc-restoration` は `DynamicImage` を受け取る形式非依存のまま変更しない。

## スコープ

- 入力: CLI の `inspect` / `restore` / `compare` と GUI で `.webp` を開ける（拡張子の大文字小文字は区別しない）
- 出力: CLI `restore -o out.webp` と GUI 書き出しで lossy WebP を生成
  - 画像出力は既存の PNG/JPEG と同じく 1 ページのみ（複数ページ選択時はエラー）
  - WebP 入力から PDF/PNG/JPEG への出力、PDF/PNG/JPEG 入力から WebP への出力も可能
  - `compare` の出力は従来どおり PNG
- 品質: CLI に `--webp-quality`（既定 90、1..=100）。GUI は既存の「JPEG 品質」欄を「JPEG / WebP 品質」に改称して共用する
- 対象外: animated WebP の全フレーム展開（静止画として先頭フレームを扱う）、lossless WebP 出力、AVIF 等の他形式

## アーキテクチャと依存関係

- `doc-restoration` クレート: 変更なし（形式非依存、既定ビルドの純 Rust 制約を維持）
- `crates/doc-restoration-cli`:
  - `image` クレートに `webp` feature を追加（純 Rust `image-webp` でデコード。`image::open` と `image::image_dimensions` をそのまま利用）
  - `webp-lossy = "=0.2.0"` を追加（純 Rust、`#![forbid(unsafe_code)]`、MIT OR Apache-2.0、MSRV 1.80.1）
    - `Config::new(quality as f32).with_method(1)` と `Encoder::new(config).encode_rgb(width, height, rgb.as_raw())` で RGB8 を lossy エンコード
    - method は実測で選定: A4 150dpi 相当 1240x1754 の合成ページ q=90 で method 4 は 283ms / 41.8KB / PSNR 45.68dB、method 1 は 62ms / 45.0KB / PSNR 46.76dB（method 1 が速度・画質とも有利でサイズ差は小さい）
  - `InputFormat::WebP` / `OutputFormat::WebP` を追加し、`save_image_atomic` に WebP 分岐を追加（既存の一時ファイル + persist による原子的書き込み）
- `gui/src-tauri`:
  - 入出力は `doc-restoration-cli` のパイプラインを共用する
  - GUI の `image` dependency にも `webp` feature を明示（テスト・直接デコード用）

## CLI の変更点

- `RestoreOptions` に `webp_quality: u8`（既定 90、1..=100 を validate）を追加。`jpeg_quality` は既存のまま
- `restore` に `--webp-quality`（既定 90）を追加し、`build_restore_options` 経由で渡す
- `detect_input_format` / `detect_output_format` が `webp` を受理。未対応拡張子のエラーメッセージを `(expected pdf, png, jpg, jpeg, or webp)` に更新
- `save_image_atomic` は WebP 品質も受け取るよう引数を追加（公開 re-export はクレート内 GUI とテストのみ）
- CLI の about / サブコマンド説明を PDF / JPEG / PNG / WebP に更新
- `RestoreSummary` は既存の serde 設定のまま `output_format: "webp"` を返す

## GUI の変更点

- `gui/dist/app.js`:
  - `SUPPORTED_EXT` に `.webp` を追加
  - オープンダイアログのフィルタを `pdf / png / jpg / jpeg / webp` に拡張
  - 保存ダイアログのフィルタを拡張: PDF 全頁書き出しは `PDF` のみ、それ以外は `PNG` / `JPEG` / `WebP` を選択可能にする（出力形式は保存パスの拡張子で決まる既存仕様を維持）
- `gui/dist/index.html`: 品質欄のラベルを `JPEG / WebP 品質` に変更
- `gui/src-tauri/src/main.rs`:
  - 既定保存パスは従来維持（PDF 全頁は `.pdf`、それ以外は `.png`）
  - GUI の共有品質欄の値を `RestoreOptions` の `jpeg_quality` と `webp_quality` の両方に設定
  - プレビュー IPC は従来どおり PNG data URL のままで変更なし
- Rust の `InputDocument` 経由で `.webp` のキャッシュ・ページ読込・検査がそのまま動く

## エラー処理

- 不正な WebP 入力: `image_dimensions` / `image::open` のエラーを既存の `InvalidInput("failed to read/decode image: ...")` に包む
- エンコード失敗（寸法上限超過など）: `AppError::InvalidInput("WebP encode failed: ...")`
- 未対応拡張子: `AppError::UnsupportedFormat`（メッセージに webp を含む）

## テスト戦略

### 単体テスト
- `options`: `webp` / `WEBP` の入出力判定、エラーメッセージ、`webp_quality` の 0/101 拒否と 90 受理、`RestoreOptions` の JSON シリアライズ
- `gui`: `GuiSideOptions::to_restore_options` が共有品質値を `jpeg_quality` と `webp_quality` の両方に反映する
- `interp` 等の既存テストは変更なし

### 統合・E2E テスト
- テスト内で合成 RGB 画像を `webp_lossy` で `.webp` に書き出し:
  - `inspect_input` が `InputFormat::WebP` と正しい寸法を返す
  - `restore_file` で `.webp` 入力 -> `.webp` 出力し、`image` でデコードして寸法・非空・画質（quality 90 の平均絶対誤差の上限）を確認
  - `.webp` 入力 -> `.png` / `.pdf` 出力、`.png` 入力 -> `.webp` 出力のラウンドトリップ
  - 複数ページ PDF -> `.webp` が 1 ページ制約で失敗し、出力ファイルを残さない
  - 破損 `.webp` がエラーになる
  - quality 50 と 90 でファイルサイズと PSNR/MAD の傾向を確認
- CLI バイナリの E2E: `--webp-quality` 指定と `.webp` 入出力、`--webp-quality 0` の拒否
- 既存の PNG/JPEG/PDF 出力テストがすべてパスすること（既存形式の退行なし）
- GUI: `node --check gui/dist/app.js`、`python3 scripts/check-site.py`、既存 GUI テスト

### 品質・検証
- 結果メモに quality 50/90/95 のサイズ・PSNR・MAD・エンコード時間を記録する
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci`、`make package-check` を通過させる

## ドキュメント・ライセンス

- `NOTICE` に `webp-lossy`（0.2.0、MIT OR Apache-2.0）と `image-webp`（`image` の webp feature 経由、MIT OR Apache-2.0）の帰属を追記
- `README.md`・CLI help・GUI 説明文を WebP 対応に更新
- `CHANGELOG.md` の `[Unreleased]` に Added/Changed を記録

## 既知の制約・リスク

- `webp-lossy` は比較的新しい純 Rust エンコーダであり、libwebp と出力が同一とは限らない。実測比較では q=90 の method 1 が libwebp（Pillow method 4）と同等のサイズ・PSNR で、エンコードは約 62ms（libwebp は約 90ms）。詳細は PBI-49 結果メモに記録する
- `image` の WebP デコーダも純 Rust `image-webp`。損傷入力・アニメーションの扱いはテストで確認する
- WebP の最大寸法は 16,383px（VP8 制約）。2x 復元などで超えた場合はエンコードエラーとして返す
- 既存の公開モデル・`doc-restoration` クレート API・既定ビルドの純 Rust 制約には影響しない
