# PBI-39 結果メモ: 文字マスク推定の単一経路化と実使用マスクの再利用

- 実施日: 2026-12-26
- 状態: DONE
- ブランチ / PR: `fix/text-mask-single-path`

## 変更内容

- `RestorationResult` に `used_mask: Option<GrayImage>` を追加し、実際にブレンドへ使われたマスクを返すようにした。`TextPrioritized` は使用マスク、`CustomMask` は指定マスク、`FullPage` / `Original` / 安全フォールバック時は `None`。
- `mask.rs` に `luma_and_halftone_planes` を追加し、輝度・ハルフトーンガードの事前計算をマスク推定と復元本体で共有した。
- `restorer.rs` の `restore_image` は同じ working RGB から計算したマスクを結果へ返し、ブレンドにも同じマスクを使用するよう整理した（`mask_opt.as_ref()` で借用し余分な clone を回避）。
- `doc-restoration-cli` の `preview_page` は `Restorer::estimate_text_mask` を再実行せず、`RestorationResult::used_mask` を返すように変更した。
- GUI のプレビューキャッシュ値を `CachedSideRender { payload, used_mask }` にし、`render_comparison` のマスクオーバーレイは右側の実使用マスクから生成するようにした。`FullPage`（および `Original`）ではマスクオーバーレイを返さない。
- README の API 記述と CHANGELOG の Breaking Changes を更新した。

## テスト

追加・更新した自動テスト:

- `crates/doc-restoration/tests/restoration_e2e.rs` の `bdd_used_mask_is_returned_only_when_blending_uses_it`
  - text-first の使用マスクと `MaskStats::text_pixel_ratio` の整合
  - `CustomMask` の返却、`FullPage` / `Original` / フォールバックでの `None`
- `crates/doc-restoration-cli/tests/cli_e2e.rs` の `bdd_preview_mask_reuses_used_mask_after_despeckle`
  - despeckle で除去される 3x3 スペックが実使用マスクから消えること
  - 生画像への公開 `estimate_text_mask` ではスペックが見えること（despeckle 経路の重要性を固定）
  - `preview_page` のマスクが実使用マスクと画素単位で一致し、統計も一致すること
- `gui/src-tauri/src/main.rs` の `render_comparison_full_page_has_no_mask_overlay`
  - `FullPage` で `mask_data_url` が `None` になること

実行結果:

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo test --workspace`: pass（68 tests / 9 suites、GUI テスト含む）
- `cargo test --doc`: pass
- `node --check gui/dist/app.js`: pass
- `make ci`: pass（248 tests、skipped=72）

## 仕様変更・注意点

- `RestorationResult` へのフィールド追加は構造体リテラルを書く外部利用者に影響するため Breaking Changes として記録した。
- GUI のマスクオーバーレイは `FullPage` / `Original` では表示されなくなる（これらはブレンドにマスクを使わないため）。復元画像の画素結果は変わらない。
- 既存の `Restorer::estimate_text_mask` 公開 API は後方互換として残し、生画像に対する従来の振る舞いを維持した。
