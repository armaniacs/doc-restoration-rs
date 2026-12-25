# PBI-40 結果メモ: 設定変換・タイル不変条件・画像プリミティブの単一化

- 実施日: 2026-12-26
- 状態: DONE
- ブランチ / PR: `fix/config-conversion-and-invariants-dedup`

## 変更内容

- **CLI オプション構築の共有**: `crates/doc-restoration-cli/src/main.rs` に `build_restore_options` を追加し、`Restore` と `Compare` の重複構築を統合した。
- **ONNX ModelSpec 変換の共有**: `MethodChoice::to_model_spec(scale)` を `options.rs` に追加し、`RestoreOptions::validate` と `build_request_for_method` の両方が同じ変換を使うようにした。`MethodChoice` / `RegionChoice` に `Hash` を導出した。
- **GUI キャッシュキーの正規化**: `PreviewCacheKey` を `path` / `page` / `PreviewOptionsKey` に変更し、`PreviewOptionsKey::from(&RestoreOptions)` が全プレビュー関連フィールド（scale、method、region、background、classical の数値群、text_region の数値群、dpi、max_input_pixels）をビット表現込みで保持するようにした。`cache_method_key` の手書き文字列は削除した。`jpeg_quality` と `pages` はプレビュー画像に影響しないためキーに含めない。
- **タイル不変条件の単一化**: `types.rs` に `TilingError` と `validate_tile_overlap` を置き、`ModelSpec::validate`（InvalidInput）、`ModelEntry::validate`（ModelLoadError）、`tiling::validate_tiling`（InvalidInput）が同じ規則を呼ぶようにした。既存メッセージとエラー variant を維持した。
- **画像プリミティブの共有**: `interp.rs` に `sample_bilinear` / `upsample_bilinear_f32` を集約し、`classical.rs` と `paper.rs` の重複を削除した。`classical.rs` に `blurred_rgb_planes` を追加し、`restorer.rs` の `clamp_invented_chroma` と `paper.rs` の保護分析が共有するようにした。
- **テストフィクスチャの共有**:
  - `crates/doc-restoration/src/test_support.rs` に ONNX ビルダーを集約し、`onnx.rs` の単体テストと `tests/restoration_e2e.rs` の `#[path]` 参照の両方から使うようにした。
  - `gui/src-tauri/src/test_support.rs` に合成ページ／PDF ビルダーを集約し、GUI テストと `smoke.rs` から共有した（`#[cfg(any(test, feature = "smoke"))]`）。
- CHANGELOG の Unreleased に追記した。

## テスト

追加・更新した自動テスト:

- `crates/doc-restoration-cli/src/main.rs`: `restore_and_compare_share_option_construction`
- `crates/doc-restoration-cli/src/options.rs`: `onnx_model_spec_conversion_is_shared_between_validation_and_request`
- `crates/doc-restoration/src/manifest.rs`: `entry_validation_uses_shared_tiling_rules_and_preserves_error_kind`
- `crates/doc-restoration/src/interp.rs`: `sample_bilinear_identity_and_upsample_corners_match`
- `crates/doc-restoration/src/classical.rs`: `blurred_rgb_planes_preserve_channel_order_and_normalization`
- `gui/src-tauri/src/main.rs`: `preview_cache_key_tracks_every_normalized_option_field`、既存の強度プリセット／キャッシュキーテストを正規化キー比較へ更新

実行結果:

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo clippy -p doc-restoration-gui --features smoke --all-targets -- -D warnings`: pass
- `cargo test --workspace`: pass（83 tests / 9 suites）
- `cargo test -p doc-restoration --no-default-features`: pass（47 tests / 4 suites）
- `cargo test --doc`: pass
- `node --check gui/dist/app.js`: pass
- `make ci`: pass（248 tests、skipped=72）

## 注意点

- `PreviewOptionsKey` は `RestoreOptions` の全プレビュー関連フィールドを明示的に列挙している。今後 `RestoreOptions` にプレビュー関連フィールドを追加する場合は `PreviewOptionsKey` と変更検知テストへ追記すること。
- `test_support.rs` はテスト／smoke 時のみコンパイルされる（本番バイナリには含まれない）。
