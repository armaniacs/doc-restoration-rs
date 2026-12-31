# PBI: 1x 恒等 BilinearMap の直接参照 fast path（whiten/snap）

## ユーザーストーリー

GUI プレビュー利用者・CLI バッチ利用者として、古典 1x 復元のレイテンシを下げたい。なぜなら、PBI-46 の実測で `whiten.pass` 5.62ms + `snap.pass` 3.62ms が 1x wall の約 10% を占め、その中で恒等写像の BilinearMap 経由の 4 点読み・lerp が無駄になっていると判明したから。

## 背景（PBI-46 実測）

- 1x の `whiten_paper_background` と `snap_near_white_paper` は、入力画像と解析プレーンが同寸（`analysis.width == ow && analysis.height == oh`）でも `BilinearMap::new` + `sample`/`sample2` を使う
- 恒等写像では `tx = ty = 0`、`x0 == x1 == x` 相当のため、実際には `plane[idx]` と同一の値になるはずだが、現状は 4 近傍ロード + 3 lerp を毎画素実行し、除算 `i % ow` / `i / ow` も行う
- `whiten.map_new` / `snap.map_new` はそれぞれ 0.01ms 未満で、支配的なのは pass 側。BilinearMap の再利用ではなく「恒等写像の直接参照 fast path」が本命
- 相対 RICE: R=5, I=2, C=0.95, E=0.5 → **19.0**（次ラウンド候補 1 位）

## ビジネス価値

- 1x 復元 wall の数 %（想定 2〜4ms）を、小さい実装差分と bit-exact 維持で短縮する
- GUI プレビューと CLI バッチの両方に効く

## BDD受け入れシナリオ

```gherkin
Scenario: 恒等 BilinearMap は直接参照とビット一致する
  Given 任意の値を持つ平面と 2 平面がある
  When 同寸の BilinearMap で sample / sample2 する
  Then 結果は plane[dst_y * src_w + dst_x] と f32 ビット単位で一致する

Scenario: 1x whiten / snap の出力は fast path 導入前と完全一致する
  Given 古典 1x の合成 A4 ページがある
  When bench_a4 --only classical-1x --runs 1 --hash で出力 SHA-256 を取る
  Then 導入前の 0a34d6708caf36a0df6c4cc9a23e057e18991a9559e52a40c855cdcf33391b3d と一致する

Scenario: 2x の出力は変わらない
  Given 古典 2x の合成 A4 ページがある
  When bench_a4 --only classical-2x --runs 1 --hash で出力 SHA-256 を取る
  Then 導入前の 665869bd43f3804821ae25d75fa182ab1d46b58d26959e6db01c3b2b30d87cbd と一致する
```

## 受け入れ基準

- [x] `whiten_paper_background` と `snap_near_white_paper` が同寸のとき BilinearMap を作らず直接参照する
- [x] `bench_a4 --hash` の 1x / 2x 出力 SHA-256 が導入前と完全一致する
- [x] 1x の `bench_a4 --only classical-1x` 中央値が導入前より悪化しない（複数ラウンドの交互 A/B）
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci` がクリーン
- [x] 結果メモに実測値とパリティを記録

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- `bench_a4 --hash` による導入前後の出力 SHA-256 完全一致（1x / 2x / 1x threads=1）
- 既存 `row_parallel_output_is_bit_identical_to_sequential` / `batch_with_row_parallel_matches_single_threaded_bit_for_bit`

### 統合テスト
- `cargo test -p doc-restoration --features profile` で profile 有効時もパス

### 単体テスト
- `interp::tests::identity_map_sample_matches_direct_plane_bits`（sample と sample2、正負・0・非正規化値を含む平面で f32::to_bits 比較）
- 既存 `paper::tests::*`（whiten/snap の保護・白色化挙動）を維持

## 実装アプローチ

- `whiten_paper_background`: `analysis.width == ow && analysis.height == oh` なら `BilinearMap` を構築せず、per-pixel pass で `analysis.protect[idx]` / `analysis.paper_surface[idx]` を直接読む
- `snap_near_white_paper`: 同条件で `analysis.protect[idx]` を直接読む
- 2x や異寸の場合は従来どおり BilinearMap 経路を通る
- 恒等性は `BilinearMap::sample` の `tx=ty=0` で `v00 + (v10-v00)*0 = v00` が成り立つことで担保（既知の NaN/Inf は解析プレーンに出現しない）

## 見積もり

0.5 SP

## 技術的考慮事項

- 純 Rust 維持、依存追加なし
- 出力の bit 一致を厳守（v0.4.x 互換）
- `-0.0` の符号差は解析プレーン（非負）では発生しない。f32 ビット一致テストを単体テストで固定する

## Definition of Done

- [x] 全 BDD シナリオをテスト・`bench_a4 --hash` で確認
- [x] 交互 A/B の実測値と `--stages` の前後比較を結果メモに記録
- [x] 全検証コマンドがクリーン
- [x] 台帳更新とアーカイブ
