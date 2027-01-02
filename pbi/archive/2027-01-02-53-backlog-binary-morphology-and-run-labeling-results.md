# PBI-53 結果メモ: 二値モルフォロジーのビットセット化とラン直接ラベリング

- 実施日: 2027-01-02
- 状態: DONE（採用）
- 関連: [PBI-53](2027-01-02-53-backlog-binary-morphology-and-run-labeling.md)、[技術調査](../../docs/research/2027-01-02-performance-techniques-survey.md)

## 実装

- `classical.rs`: `dilate_binary_u8` を追加。水平は 64 bit ワードの OR シフト（1..=radius）、垂直はワード単位の OR を固定 64 行バンドで並列。並列ゲートは `map_row_bands_min` にソース画素数を渡して判定（ビットセットは要素数が小さいため）。
- `classical.rs`: `label_components` をラン直接列挙へ変更し、`gid_of_pixel` を廃止。`major_mask` を `Vec<u8>` 化。`SmallComponent` の画素順はランのスキャン順 + x 昇順で従来と一致。
- `classical.rs` / `mask.rs` / `paper.rs`: `mask.dilate_core` / `mask.dilate_feather` / `ht_halo` の二値 dilate と、`halftone.guard_dilate` / `specks.dilate_r10` / `despeckle.dilate_r10` をビットセット版へ切替え。`box_blur_horizontal_impl` をジェネリック化し、`box_blur_binary_u8_f32` で u8 から直接 f32 の box blur を計算。

## 実測（1x、1240x1754）

| ステージ | 変更前 | 変更後 |
|---|---:|---:|
| halftone.guard_dilate | 2.21ms | 1.06ms |
| specks.dilate_r10 | 2.00ms | 0.99ms |
| specks.label | 2.63ms | 1.41ms |
| mask.dilate_core + feather | 2.54ms | 0.99ms |
| analysis.ht_halo | 3.32ms | 2.68ms |

- 並列ゲート修正前はビットセット版が出力 35k 要素のため逐次実行され、`guard_dilate` は 2.21ms のままだった。`map_row_bands_min` でソース 2.17M 画素を渡すと 1.06ms に半減した。
- 全体（PBI-54/55 と合算、最終再計測、詳細は [実測記録](../../docs/eval/2027-01-02-classical-perf-round3.md)）: 1x 交互 4 ラウンド中央値 73.76ms -> 59.70ms（-19.1%、全ラウンド改善・除外なし）、命令数 11.48B -> 9.83B、peak RSS 約 169.8MB -> 約 141.6MB。

## パリティ

- 1x `0a34d6708caf36a0df6c4cc9a23e057e18991a9559e52a40c855cdcf33391b3d`、2x `665869bd43f3804821ae25d75fa182ab1d46b58d26959e6db01c3b2b30d87cbd`（threads=0/1 とも変更前と一致）
- 追加テスト: `dilate_binary_u8_matches_f32_max_and_threading`、`label_components_returns_major_pixels_and_small_components_in_scan_order`、`box_blur_binary_u8_f32_matches_f32_plane_blur_bits`

## 検証

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 警告
- `cargo test --workspace`: 111 passed（9 suites）
- `cargo test -p doc-restoration --features profile`: 75 passed（4 suites）
- `make ci`: pass
