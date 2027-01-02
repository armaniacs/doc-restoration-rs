# PBI: 二値モルフォロジーのビットセット化とラン直接ラベリング

## ユーザーストーリー

CLI / GUI の利用者として、古典 1x/2x 復元のレイテンシとメモリ使用量を下げたい。なぜなら PBI-46 の計測で `halftone.guard_dilate`（r=9）、`specks.dilate_r10`（r=10）、`mask.filter_specks`、`mask.dilate_core` / `mask.dilate_feather`、`ht_halo` の二値 f32 平面向け処理が全体の約 1 割を占め、しかも入出力が `{0,1}` に限られているのに f32 の汎用 max フィルタと 8.7MB の run-id プレーンを使っていたから。

## 背景

- `{0,1}` 平面では max は OR と等価。64 bit ワードで 64 画素を同時に dilate できる。
- `label_components_union_find` は全画素の `gid_of_pixel: Vec<u32>`（8.7MB）を作り、その後もう一度全画素を走査して small component を集めていた。ランは `(y, x0, x1)` と root を既に持つので、ラン単位で直接列挙できる。
- 二値ビットセットは出力要素数（words x height = 約 35k）が `MIN_PAR_ELEMENTS`（65536）未満になり、当初は逐次実行されていた。並列ゲートはソース画素数で判定する必要がある。

## BDD 受け入れシナリオ

```gherkin
Scenario: 二値 dilate は f32 max フィルタと一致する
  Given 幅 1〜129、高さ 1〜257 の乱数二値平面がある
  When 半径 1, 2, 3, 9, 10 で dilate_binary_u8 を並列・逐次で実行する
  Then 全ての画素が dilate_max_f32 の結果と一致する

Scenario: ラベル結果は走査順の small component を返す
  Given 大きなブロックと複数の小さな連結成分を含む二値マスクがある
  When label_components を実行する
  Then major_mask は大きな成分の画素だけが 1 になり、small 成分は最初の画素の走査順に並び、各成分内の画素も走査順になる

Scenario: パイプライン出力は導入前と完全一致する
  Given bench_a4 の古典 1x/2x 入力がある
  When --hash で出力 SHA-256 を取る
  Then 導入前の基準ハッシュと完全一致する
```

## 受け入れ基準

- [x] `dilate_binary_u8` を 64 bit ビットシフトの水平パス + ワード単位 OR の垂直パスで実装
- [x] `label_components` から `gid_of_pixel` を廃止し、ラン直接列挙で major（u8）と small を生成
- [x] `mask.dilate_core` / `mask.dilate_feather` / `ht_halo` の二値入力をビットセット dilate に切替え、f32 変換は必要な場所だけに限定
- [x] `dilate_binary_u8_matches_f32_max_and_threading` / `label_components_returns_major_pixels_and_small_components_in_scan_order` / `box_blur_binary_u8_f32_matches_f32_plane_blur_bits` を追加
- [x] `bench_a4 --hash` の 1x / 2x / threads=1 が導入前と完全一致
- [x] `cargo fmt` / `clippy -D warnings` / `cargo test --workspace` / `make ci` がクリーン

## 見積もり

2 SP

## テスト戦略

- 単体: 二値 dilate の f32 max 参照比較（並列/逐次）、ラベルの走査順、二値 u8 box blur の bit 比較
- E2E: `bench_a4 --hash` の SHA-256 一致、既存の復元テスト群
