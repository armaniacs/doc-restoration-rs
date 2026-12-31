# PBI: WebP フォーマット対応（CLI / GUI 入出力）

## ユーザーストーリー

文書復元の利用者として、WebP 画像を入力として扱い、復元結果を lossy WebP で書き出したい。なぜなら、WebP は同程度の画質でファイルサイズが小さく、共有やプレビュー用途で既に使われているため、CLI/GUI の入り口と出口の両方で扱えるとワークフローが途切れないから。

## 背景

- 現状 CLI は `.pdf/.png/.jpg/.jpeg`、GUI は `pdf/png/jpg/jpeg` のみ対応（`detect_*_format` と `SUPPORTED_EXT`）
- `image` クレート 0.25 は WebP デコードに対応（`webp` feature、純 Rust `image-webp`）だが、エンコードは lossless のみ
- ユーザー要件: CLI/GUI の入出力両方、**lossy 必須**、CLI は `--webp-quality` 専用フラグ、GUI は既存品質欄を JPEG/WebP 共用
- 設計書: [2027-01-01 WebP 対応設計書](../../docs/superpowers/specs/2027-01-01-webp-format-support-design.md)

## ビジネス価値

- WebP 入力・出力の追加により、共有用の軽量画像を直接復元・書き出しできる
- 純 Rust のエンコーダ `webp-lossy` を採用し、既定ビルドの純 Rust 制約を維持する
- 出力形式が増えても `doc-restoration` コア API・モデル配布・既存形式の挙動は不変

## BDD受け入れシナリオ

```gherkin
Scenario: CLI が WebP を入力として検査・復元できる
  Given 保存された WebP 画像がある
  When CLI の inspect と restore を実行する
  Then 入力形式は webp と報告され、復元結果が指定形式で書き出される

Scenario: CLI が lossy WebP を出力できる
  Given PNG 入力と --webp-quality 90 がある
  When restore -o out.webp を実行する
  Then out.webp は WebP としてデコードでき、寸法が一致し、画質が基準以上である
  And 複数ページの PDF を -o out.webp にすると 1 ページ制約エラーになり、出力を残さない

Scenario: WebP 品質の境界が検証される
  Given --webp-quality に 0 または 101 を指定する
  When restore を実行する
  Then 入力エラーで失敗する

Scenario: GUI が WebP を開いて書き出せる
  Given GUI の対応拡張子とファイルダイアログがある
  When .webp を開き、保存形式に WebP を選ぶ
  Then 共有品質欄の値が JPEG 品質と WebP 品質の両方に反映され、WebP で書き出される
```

## 受け入れ基準

- [x] `InputFormat::WebP` / `OutputFormat::WebP` が追加され、`inspect` / `restore` / `compare` が `.webp` 入力を受け付ける
- [x] `restore -o out.webp` が `--webp-quality`（既定 90、1..=100）で lossy WebP を書き出す。複数ページは既存の画像出力制約と同じくエラー
- [x] GUI が `.webp` を開けて、保存ダイアログから WebP 書き出しを選べる。共有品質欄の値が反映される
- [x] 既存の PNG / JPEG / PDF 出力とコアライブラリの挙動が変わらない
- [x] 品質・サイズ・速度の実測結果を結果メモに記録する
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci`、`make package-check` がクリーン
- [x] `NOTICE`・`README.md`・`CHANGELOG.md` を更新

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- CLI バイナリ経由の `.webp` 入力・出力・`--webp-quality` 検証
- 既存の CLI E2E 全件を回帰として維持

### 統合テスト
- `webp-lossy` で作成した `.webp` を `inspect_input` / `restore_file` に通すラウンドトリップ
- `.webp` -> `.png` / `.pdf`、`.png` -> `.webp`、複数ページ PDF -> `.webp` エラー、破損 WebP エラー
- GUI のオプション変換・キャッシュ契約テスト

### 単体テスト
- 形式判定と品質境界検証（`options.rs`）
- 平均絶対誤差・PSNR による品質下限の確認（統合テスト内）

## 実装アプローチ

1. `doc-restoration-cli` に `image` の `webp` feature と `webp-lossy = "=0.2.0"` を追加
2. `InputFormat` / `OutputFormat` / `RestoreOptions` / CLI フラグ / `save_image_atomic` / `detect_*_format` を更新
3. GUI の拡張子・ダイアログフィルタ・品質欄ラベル・`GuiSideOptions` の変換を更新
4. テストを追加して Red -> Green -> Refactor
5. 品質・サイズ・エンコード時間を実測し、結果メモに記録

## 見積もり

2 SP

## 技術的考慮事項

- 純 Rust 維持（`webp-lossy` は `#![forbid(unsafe_code)]`、依存なし既定）
- WebP 入力の画素上限チェックは既存の `max_input_pixels` 経路を維持
- WebP エンコードは `max_input_pixels` とは独立に VP8 の 16,383px 制約を受けるため、エラーは `InvalidInput` として返す
- 既存の `RestoreOptions` は CLI/GUI 内部の共有型。`webp_quality` 追加による既存 JSON の読み込み互換が必要なら serde default を付ける

## 実装者向け注記

- 着手前に `cargo test --workspace` がグリーンであることを確認する
- `save_image_atomic` は `doc-restoration-cli/src/lib.rs` から re-export されており、呼び出し箇所（`pipeline.rs` とテスト）を漏れなく更新する
- GUI の既定保存パス（`build_default_export_path`）は既存テストがあるため従来維持する
- `webp-lossy` の `Config::new` は品質 0..100、既定 method 4。品質 1..=100 は CLI 側で validate する

## Definition of Done

- [x] 全 BDD シナリオが自動テストでパスする
- [x] 品質・サイズ・速度の実測値を結果メモに記録する
- [x] 全検証コマンドがクリーン
- [x] 台帳（`pbi/README.md`）の状態更新とアーカイブ
