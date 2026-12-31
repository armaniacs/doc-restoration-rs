# PBI-49 結果メモ: WebP フォーマット対応（CLI / GUI 入出力）

- 実施日: 2027-01-01
- 状態: DONE（実装・検証完了。バージョン更新とリリースは未実施）
- 関連: [PBI-49 PBI](2027-01-01-49-backlog-webp-format-support.md)、[設計書](../../docs/superpowers/specs/2027-01-01-webp-format-support-design.md)

## 実装内容

- **CLI 入力**: `InputFormat::WebP` を追加。`inspect` / `restore` / `compare` が `.webp` を受け付ける（`image` クレートの `webp` feature で純 Rust `image-webp` を使用）
- **CLI 出力**: `OutputFormat::WebP` を追加。`restore -o out.webp` が `webp-lossy = "=0.2.0"` で lossy WebP を生成
  - `--webp-quality`（既定 90、1..=100、`--jpeg-quality` と同じく検証）を追加
  - 画像出力の 1 ページ制約は PNG/JPEG と同様。複数ページ PDF -> `.webp` はエラーで出力を残さない
- **GUI**:
  - 対応拡張子・オープンダイアログフィルタに `.webp` を追加
  - 書き出し保存ダイアログに PNG / JPEG / WebP のフィルタを追加（PDF 全頁書き出しは従来どおり PDF のみ）
  - 既存の品質欄を「JPEG / WebP 品質」に改称し、`GuiSideOptions` から `jpeg_quality` と `webp_quality` の両方に設定
  - 既定保存パス（PDF 全頁は `.pdf`、その他は `.png`）は従来維持
- **依存・ライセンス**:
  - `crates/doc-restoration-cli`: `image` に `webp` feature、`webp-lossy = "=0.2.0"`（純 Rust、MIT OR Apache-2.0、MSRV 1.80.1）を追加
  - `gui/src-tauri`: `image` に `webp` feature を追加
  - 既定ビルドは純 Rust を維持（C/C++ 依存の追加なし）
  - `NOTICE`（ルートと `crates/doc-restoration/NOTICE` の同期コピー）に `webp-lossy` / `image-webp` の帰属を追記
- コアライブラリ `doc-restoration` は形式非依存のまま変更なし

## 品質・サイズ・速度の実測

計測条件: 合成 A4 150dpi 相当 1240x1754 RGB ページ（テキスト様バー + カラーグラデーション）、release ビルド、品質は表示値、PSNR/MAD は元 RGB との比較、時間は 5 回中央値。環境は不安定な負荷下のため時間は参考値。

### webp-lossy method 1（採用）

| quality | サイズ (B) | PSNR (dB) | MAD | エンコード時間 (ms) |
|---:|---:|---:|---:|---:|
| 50 | 34,886 | 39.36 | 1.08 | 62.3 |
| 90 | 45,038 | 46.76 | 0.54 | 62.4 |
| 95 | 50,314 | 47.43 | 0.53 | 62.6 |

### libwebp（Pillow、method 4）比較

| quality | サイズ (B) | PSNR (dB) | MAD | エンコード時間 (ms) |
|---:|---:|---:|---:|---:|
| 50 | 36,638 | 41.25 | 1.05 | 126.5 |
| 90 | 48,304 | 47.22 | 0.60 | 90.2 |
| 95 | 67,896 | 48.21 | 0.52 | 94.6 |

- 元画像の非圧縮 RGB は 6,524,880 B。q=90 では元の約 0.69% まで圧縮される
- libwebp と同等のサイズ・画質帯で、method 1 は約 62ms と高速。q=95 では libwebp より小さい

### webp-lossy method 比較（q=90）

| method | サイズ (B) | PSNR (dB) | MAD | 時間 (ms) |
|---:|---:|---:|---:|---:|
| 0 | 76,414 | 46.71 | 0.56 | 30.0 |
| **1（採用）** | **45,038** | **46.76** | **0.54** | **62.6** |
| 2 | 43,692 | 46.23 | 0.62 | 102.3 |
| 3 | 43,452 | 45.98 | 0.68 | 179.8 |
| 4 | 41,814 | 45.68 | 0.66 | 283.1 |

- 当初案の method 4 は 283ms と重く、method 1 の方が PSNR が高くサイズ差も小さいため method 1 を採用した（設計書にも記録）

## 検証

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 警告
- `cargo clippy -p doc-restoration-gui --features smoke --all-targets -- -D warnings`: 0 警告
- `cargo test --workspace`: 105 passed（9 suites）
- `cargo test -p doc-restoration --features profile`: 69 passed（4 suites）
- `make ci`: pass（Python 248 tests, skipped=72、docs 文字種検査）
- `node --check gui/dist/app.js` / `node --check site/demo.js`: pass
- `python3 scripts/check-site.py`: pass
- 追加テスト:
  - `options::tests::format_detection_checks_extensions`（webp / WEBP とエラーメッセージ）
  - `options::tests::restore_options_validate_bounds`（webp_quality 0/101 拒否、1/100 受理）
  - `options::tests::restore_options_deserialize_legacy_json_without_webp_quality`
  - `pipeline::tests::bdd_webp_input_inspect_restore_and_quality`（WebP 入力検査、WebP 出力の画質、WebP->PNG、PNG->WebP、quality 50 と 90 のサイズ・画質）
  - `pipeline::tests::bdd_webp_rejects_multipage_pdf_and_corrupt_input`
  - `bdd_cli_webp_input_output_and_quality_flag`（CLI バイナリ E2E、`--webp-quality 0` 拒否）
  - GUI `gui_side_options_convert_valid_and_reject_invalid` に共有品質が `jpeg_quality` / `webp_quality` 両方へ反映される検証を追加
- `make package-check` はコミット後に実行予定（作業ツリーがダーティな間は cargo package が拒否するため）

## 制約・補足

- animated WebP は先頭フレームを静止画として扱う（image クレートの `image::open` と同様）
- WebP の VP8 最大寸法 16,383px を超える画像はエンコードエラー（`InvalidInput("WebP encode failed: ...")`）
- 既存の PNG / JPEG / PDF 出力とコアライブラリの出力・API は変更なし（既存テストがすべてパス）
- まとめ: CLI/GUI の WebP 入出力が動作し、純 Rust 制約を維持したまま lossy 必須要件を満たした
