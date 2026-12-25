# PBI-42 結果メモ: PDF 文書セッションによる 1 回パース・ページ読込境界

- 実施日: 2026-12-26
- 状態: DONE
- ブランチ / PR: `fix/pdf-document-session-page-loading`

## 変更内容

- `crates/doc-restoration-cli/src/pdf.rs` に `PdfSession` を追加した。`open` で `lopdf::Document` を 1 回だけ読み込み、`info` と `load_page` が同じセッションを再利用する。`hayro` フォールバック用のファイルバイト列は遅延取得して `Mutex<Option<Arc<Vec<u8>>>>` にキャッシュし、ページごとの再読込を行わない。
- 既存の `inspect_pdf` / `load_pdf_page_image` は `PdfSession::open(...).info()` / `.load_page(...)` の互換ラッパとして維持した。
- `crates/doc-restoration-cli/src/pipeline.rs` に `InputDocument` を追加した。PDF は `Box<PdfSession>`、JPEG/PNG はパスと形式を保持し、`open` / `info` / `load_page` / `estimated_bytes` を提供する。`inspect_input` / `load_page` は互換ラッパとして維持した。
- `restore_file` と `compare_file` は `InputDocument::open` を 1 回だけ呼び、全ページを `document.load_page` で読み込むように変更した。
- GUI に `document_cache` を追加した（パスキー、件数上限 4、256 MiB 予算）。`inspect_document` と `load_page_cached` は同じ文書セッションを再利用し、文書オープンはキャッシュロック内で行って同時リクエスト時の重複パースを防いでいる。
- テスト用に `#[cfg(test)]` の `PDF_SESSION_OPEN_COUNT` カウンタを追加した。
- `crates/doc-restoration-cli/src/lib.rs` から `PdfSession` と `InputDocument` を公開した。CHANGELOG を更新した。

## テスト

追加・更新した自動テスト:

- `crates/doc-restoration-cli/src/pdf.rs`
  - `pdf_session_parses_document_once_across_info_and_pages`: `open` 1 回で `info` 2 回と 2 ページの `load_page` を処理し、セッションオープン回数が 1 のままであること、ページ寸法・物理寸法・推定バイト数
  - `pdf_session_caches_bytes_for_hayro_fallback_across_pages`: ベクター PDF で 1 ページ目を hayro レンダリング後、ファイルを削除しても 2 ページ目が成功すること（キャッシュ済みバイト列を使い再読込しないことの証明）
- `crates/doc-restoration-cli/src/pipeline.rs`
  - `input_document_reuses_session_across_pages`: `InputDocument::open` 後に `info` と 2 ページを読み込み、セッションオープン回数 1
  - `restore_file_opens_pdf_session_once_for_multiple_pages`: 2 ページ PDF の `restore_file` でセッションオープン回数 1、出力生成成功
- `gui/src-tauri/src/main.rs`
  - `document_cache_reuses_session_for_same_path`: 同一パスの文書セッションが `Arc::ptr_eq` で再利用され、2 ページ目を読み込めること
  - 既存の IPC JSON 契約テストは `InputDocument::open(...).info()` 経由へ更新

実行結果:

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo clippy -p doc-restoration-gui --features smoke --all-targets -- -D warnings`: pass
- `cargo test --workspace`: pass（77 tests / 9 suites）
- `cargo test --doc`: pass
- `node --check gui/dist/app.js`: pass
- `make ci`: pass（248 tests、skipped=72）

## 注意点

- `InputDocument::Pdf` は enum サイズを抑えるため `Box<PdfSession>` を保持する。
- 文書セッションは開いた時点の内容を保持する。保持中の元ファイル変更は既存キャッシュと同様に反映されない。
- GUI の文書キャッシュはパスをキーにするため、同一パスを上書きした場合も古いセッションが返る。必要なら将来パス + mtime キーを検討する。
