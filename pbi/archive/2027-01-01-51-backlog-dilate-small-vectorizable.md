# PBI: dilate 小半径カーネル（r=1..=3）のベクトル化可能化

## ユーザーストーリー

GUI プレビュー利用者・CLI バッチ利用者として、古典 1x/2x 復元のレイテンシをさらに下げたい。なぜなら、PBI-46 の実測で小半径 dilate（`dilate.small`）が 1x で 10.24ms（wall の約 11%）を占め、r=3 の direct カーネル（3.22ms）が r=6 の VHG（3.01ms）より遅く、画素ごとの `saturating_sub` / `min` を含む可変長タップループが主因と判明したから。

## 背景（実測）

- 計測環境: Apple Silicon（8 論理コア）、macOS、release ビルド、1240x1754 平面、同一プロセス内交互 9 回中央値、`RowParallelGuard` 有効
- 変更前（dilate 単体）: r=1 1.985ms / r=2 2.529ms / r=3 3.223ms（VHG は r=1 3.429 / r=2 3.203 / r=3 3.121ms）
- 相対 RICE: R=5, I=2, C=0.95, E=1.0 → 9.5

## ビジネス価値

- `p_color_dilate`（r1）、`ht_halo`（r1）、`mask.dilate_core`（r2）、`mask.dilate_feather`（r3）のすべてが改善する
- max 演算は厳密演算のため並列・バンド・バージョンを問わず bit 一致を維持できる
- 実測で 1x wall が約 -7.8%（85.9〜86.4ms → 79.1〜79.6ms）

## BDD受け入れシナリオ

```gherkin
Scenario: 特化した水平 max は素朴実装と一致する
  Given 幅 1, 2, 3, 5, 9, 37 の決定論的 f32 行がある
  When 半径 1, 2, 3, 4 で dilate_max_row を実行する
  Then 各位置の値は素朴な範囲 max と完全一致する

Scenario: 小半径 dilate は最適化後も bit 一致する
  Given 半径 1, 2, 3 の境界形状を含むテスト平面がある
  When dilate_max_f32 を実行する
  Then brute force 参照および並列/逐次比較と一致する

Scenario: パイプライン出力は導入前と完全一致する
  Given bench_a4 の古典 1x/2x 入力がある
  When --hash で出力 SHA-256 を取る
  Then 導入前の基準ハッシュと完全一致する
```

## 受け入れ基準

- [x] `dilate_max_row` を追加し、r=1/2/3 の内側区間を固定タップ数で計算する（境界はクランプ版のまま）
- [x] VHG 本体を `dilate_max_f32_vhg` として分離し、切替点 r<=3 は実測（r=3 は small が VHG と同等以上に改善したため維持）
- [x] 単体テスト `dilate_max_row_matches_naive_for_edges_and_narrow_rows` を追加
- [x] `bench_a4 --hash` の 1x / 2x / threads=1 が導入前と完全一致
- [x] 交互 A/B で wall 改善を実測（85.88〜86.40ms → 79.13〜79.59ms）
- [x] `cargo fmt` / `clippy -D warnings` / `cargo test --workspace` / `make ci` がクリーン

## テスト戦略（t_wadaスタイル）

### 単体テスト
- `classical::tests::dilate_max_row_matches_naive_for_edges_and_narrow_rows`（幅 1〜37、半径 1〜4）
- 既存 `dilate_max_f32_matches_brute_force` / `dilate_max_f32_parallel_matches_sequential` / `dilate_max_f32_matches_brute_force_on_boundary_shapes`

### E2E/統合テスト
- `bench_a4 --hash` の 1x / 2x / threads=1 での SHA-256 一致
- 既存の bit 一致 E2E テスト群

## 実装アプローチ

- `dilate_max_row` を追加: 幅が `2r+1` 以下の行はクランプ版ループ、それ以外は左端・内側（r=1/2/3 を固定タップの max 式で明示）・右端に分割
- 内側の r=1/2/3 は独立したロードのみの固定長 max 式にして LLVM が SIMD ベクトル化できる形にする
- `dilate_max_f32` はディスパッチャ（r<=3 で small、それ以外で `dilate_max_f32_vhg`）とし、VHG 本体を関数として分離

## 見積もり

1 SP

## 技術的考慮事項

- 入力は有限 f32（luma 正規化 0..=1 や保護マスク）で、`f32::max` の NaN 伝播挙動は既存の `if v > m` と実効的に同じ（NaN は入力されない）
- 順序・丸めは変更しない（max は厳密演算）

## Definition of Done

- [x] BDD シナリオをテストで固定
- [x] 実測値・採否を結果メモに記録し、台帳更新・アーカイブ
