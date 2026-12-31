# PBI: box_blur の水平・垂直パス融合（band-local 水平バッファ）

> 状態: **不採用（実測で改善なし/悪化により棄却）**。詳細は [結果メモ](2027-01-01-50-backlog-box-blur-fused-bands-results.md)

## ユーザーストーリー

GUI プレビュー利用者・CLI バッチ利用者として、古典 1x/2x 復元のレイテンシをさらに下げたい。なぜなら、PBI-46 の実測で `box_blur.horiz` 10.35ms + `box_blur.vert` 4.46ms = 約 14.8ms（1x wall の約 17%）が box_blur に費やされており、フルプレーンの中間 `horiz` プレーン（1x で 8.7MB）の書き込み・読み戻しが純粋なメモリトラフィックの無駄になっているから。

## 背景（実測）

- `box_blur_f32` は (1) 全行の水平 prefix blur をフルプレーン `horiz` へ書き出し、(2) 垂直パスが固定 256 行バンドで `horiz` を再シードしながら読み直す構成
- PBI-44 で `dilate_max_f32` の縦パスを band-local prefix 方式に融合して約 1/3 のトラフィック削減を得たのと同じ構造の無駄が box_blur に残っている
- ベースライン（2027-01-01、Apple Silicon 8 論理コア、load average 1.86、release、`bench_a4 --only classical-1x --runs 5 --stages`）: 中央値 85.94ms、`box_blur.horiz` 10.348ms、`box_blur.vert` 4.464ms
- 相対 RICE: R=5, I=2, C=0.95, E=1.0 → 9.5

## ビジネス価値

- box_blur の全呼び出し（analysis.blurred_rgb r2 x3、p_color_blur r1、ht_halo r2、non_paper_density r7、despeckle/planes/classical bg r8/r12、fine_blur r1、mask.halo_blur r3、coarse 系）が一括で改善する
- 全半径・全スレッド数で bit 一致を維持するため、既存の出力互換テスト全体が回帰網になる

## BDD受け入れシナミオ

```gherkin
Scenario: 融合 box_blur は従来の分離パスとビット一致する
  Given 1240x1754 の決定論的 f32 平面がある
  When 半径 1, 2, 7, 12 で box_blur_f32 を実行する
  Then 出力はフルプレーン horizontal + vertical の参照実装と f32::to_bits で完全一致する

Scenario: 平行/逐次の出力は融合後も一致する
  Given bench_a4 の古典 1x/2x 入力がある
  When threads=0 と threads=1 で復元する
  Then 出力 SHA-256 は融合前と完全一致する

Scenario: 計測で box_blur の時間が短縮する
  Given release ビルドの bench_a4 --stages がある
  When 融合前後を交互に計測する
  Then box_blur 合計時間は悪化しない
```

## 受け入れ基準

- [ ] `box_blur_f32` がバンド単位で水平 prefix blur をバンドローカルバッファに計算し、直後に同一式の垂直スライディング和を実行する
- [ ] 単体テストで半径 1/2/7/12・複数バンドにまたがる決定論的平面の参照実装（分離パス）との f32 ビット一致を固定する
- [ ] `bench_a4 --hash` の 1x / 2x / threads=1 ハッシュが融合前と完全一致する
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci` がすべてクリーン
- [ ] 実測（交互 A/B、同じ環境で複数回）と結果メモを記録する

## テスト戦略（t_wadaスタイル）

### 単体テスト
- `classical::tests::box_blur_fused_matches_split_reference_bits`（次元 1240x1754、半径 1/2/7/12、参照実装はフルプレーン分離パス、`to_bits` 比較）
- 既存 `box_blur_f32_matches_brute_force` を回帰として維持

### E2E/統合テスト
- `bench_a4 --hash` の 1x / 2x / threads=1 で導入前ハッシュと一致
- 既存 `row_parallel_output_is_bit_identical_to_sequential` 等すべてのテスト

## 実装アプローチ

1. `box_blur_f32` を固定 256 行バンド（`for_row_bands_fixed`）の単一ループに変更
   - バンドの担当行 `[y0, y1)` に対し、必要な水平 blur 行 `[max(0, y0-r), min(height, y1+r))` をバンドローカル `Vec<f32>` に計算
   - 水平計算は現行と同一の prefix 累積・`inv_width` 乗算
   - 垂直計算は現行と同一のシード（`y0-r..=y0+r` を昇順加算）とスライディング（行の減算・加算の順序、`s / cnt`）
2. フルプレーン `horiz` の確保を廃止し、ピークメモリも削減
3. 一時的な ignored テストで旧実装と新実装を同一プロセスで交互計測し、採否と改善幅を実測

## 見積もり

1 SP

## 技術的考慮事項

- バンド境界で ±radius 行の水平 blur を重複計算する（256 行バンド・r12 で約 9% の追加演算）。トラフィック削減と引き換えのトレードオフで、実測で採否判断する
- 順序・丸めが変わる変更は行わない（bit-exact 維持）

## Definition of Done

- [ ] BDD シナリオをテストで固定
- [ ] 実測値・採否を結果メモに記録し、台帳更新・アーカイブ
