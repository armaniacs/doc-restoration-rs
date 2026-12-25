# PBI-41 結果メモ: GUI プレビューの画像データ境界整理とバイト予算キャッシュ

- 実施日: 2026-12-26
- 状態: DONE
- ブランチ / PR: `fix/gui-preview-payload-cache-budget`

## 変更内容

- GUI 内部キャッシュの値型を `Arc<RenderedSide>` に変更した。`RenderedSide` は `Arc<RgbImage>`、マスク、時間・統計メタデータを保持し、PNG data URL 文字列はキャッシュに保存しない。
- `load_page_cached` の値も `Arc<(DynamicImage, PageGeometry)>` にし、キャッシュ取得時の画像バッファ clone を廃止した。
- `diff_overlay_image(&RgbImage, &RgbImage) -> (RgbaImage, f32)` を導入し、差分計算が自分で生成した PNG data URL を再デコードする経路を削除した。data URL 化は `ComparePreviewResponse` を組み立てる応答境界で 1 回だけ行う。
- `decode_png_data_url` はテスト専用 (`#[cfg(test)]`) に限定した。
- `BoundedCache` に `max_bytes` とエントリごとの重み関数を追加し、LRU 順・件数上限に加えて総バイト予算で追い出すようにした。単一エントリが予算を超える場合は保存せず応答だけ返す。
  - ページキャッシュ: 件数 8 / 512 MiB
  - プレビューキャッシュ: 件数 12 / 256 MiB
  - 予算の根拠: `RestorerConfig::max_input_pixels` 既定 25M 画素の RGB 入力は 1 ページ約 75 MB、2x プレビューは最大約 300 MB（画素上限いっぱいの場合）。通常の A4 150 DPI 1x（RGB 約 26 MB）や 2x（約 26 MB）では件数上限が先に効き、巨大ページ連続時はバイト予算が上限として働く。実機メモリの追加計測は未実施で、上限画素からの計算に基づく保守的な値。
- `AppState` に `Clone` を導出し、`render_comparison` は `state.inner().clone()` で共有ハンドルを渡す形にした（フィールド列挙の再構築を廃止）。
- CHANGELOG の Unreleased に変更内容を追記した。

## テスト

追加・更新した自動テスト:

- `gui/src-tauri/src/main.rs`
  - `bounded_cache_enforces_byte_budget`: 予算超過時の追い出し、単一エントリ超過の非保存、同一キー上書きの重み置換
  - `cache_byte_weights_cover_image_mask_and_reason`: ページ画像・マスク・理由文字列のバイト数見積もり
  - `preview_cache_reuses_shared_rendered_side`: キャッシュヒット時に `Arc<RenderedSide>` と `Arc<RgbImage>` が `Arc::ptr_eq` で同一
  - `diff_overlay_reports_transparent_for_equal_and_highlights_changes`: 画像直接入力の差分（透明画素・色・比率・サイズ違いリサイズ）
  - `render_comparison_include_diff_returns_overlay_without_decoding_data_urls`: 応答の `diffDataUrl` / `diffChangedRatio` 契約と Png デコード結果
  - 既存の IPC JSON 契約、マスクオーバーレイ、キャンセル非残存テストを維持

実行結果:

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo clippy -p doc-restoration-gui --features smoke --all-targets -- -D warnings`: pass
- `cargo test --workspace`: pass（72 tests / 9 suites）
- `cargo test --doc`: pass
- `node --check gui/dist/app.js`: pass
- `make ci`: pass（248 tests、skipped=72）
