# PBI-55 結果メモ: RGB blur 垂直パスと chroma 点演算の融合

- 実施日: 2027-01-02
- 状態: DONE（採用）
- 関連: [PBI-55](2027-01-02-55-backlog-fused-rgb-blur-chroma.md)、[技術調査](../../docs/research/2027-01-02-performance-techniques-survey.md)

## 実装

- `parallel.rs`: `map_row_bands3` と `for_row_bands_fixed2` を追加。
- `classical.rs`: `box_blur_horizontal_f32` / `box_blur_vertical_f32` / `box_blur_binary_u8_f32` を分離し、`BOX_BLUR_BAND_ROWS = 256` を共有定数化。
- `paper.rs`: `blurred_rgb_chroma_planes` を追加。R/G/B の水平 blur 結果を固定 256 行バンドの垂直 sliding window で処理し、同じループで chroma と p_color を計算。`analyze_paper_and_protection` から `blurred_rgb_planes` + `chroma_pointwise` を置換。
- `paper.rs` / `mask.rs`: `ht_core` f32 プレーンを廃止し `halftone_guard` を直接参照。`ht_halo` は `dilate_binary_u8` + `box_blur_binary_u8_f32`。`mask.halo_blur` も `box_blur_binary_u8_f32` を利用。

## 実測

- 融合 blur/chroma 単独（交互 A/B、1x、--runs 9、中央値）: 変更前 65.98 / 66.56 / 67.06ms -> 変更後 63.30 / 63.34 / 64.51ms（約 -5%）
- peak RSS（PBI-53/54/55 合算、threads=1、最終再計測）: 1x 約 169.8MB -> 約 141.6MB（約 -16.6%）
- 中間プレーン 3 本（約 26MB）を除去し、`analysis.chroma_pointwise` ステージを `analysis.blurred_rgb_chroma` に統合した（`analysis.blurred_rgb` と `analysis.ht_core_f32` は廃止）。
- `analysis.blurred_rgb_chroma` ステージは約 5.53ms（旧 blurred_rgb + chroma_pointwise の合算は約 8.5ms）。
- レビュー指摘を受け、垂直 sliding window は `box_blur_vertical_band` として `box_blur_vertical_f32` と実装共有にし、帯境界・並列ビット一致の参照実装比較テスト（131x513）を追加した。

## 不採用にした融合実験（同一ラウンド）

| 案 | 実測 | 不採用理由 |
|---|---|---|
| whiten + feather_blend + snap の 1 パス融合 | 命令数 -3.9% だが wall は並列 +2.6%、逐次 +7%（交互 A/B: 67.8-69.6ms -> 65.4-68.3ms で分離が優位） | 1 ループ内のレジスタ圧と分岐増で自動ベクトル化・スケジューリングが悪化 |
| classical fine_blur 垂直 + sharpen_out 融合 | 命令数 +1.6%、wall +1.8%、逐次 +1.6% | 同上。中間プレーン削減よりループ複雑化の損が大きい |
| dilate 小半径のリングバッファ化 | 命令数同等、wall 有意差なし | 効果を確認できず、複雑さのみ増えるため |

## パリティ・検証

- 1x / 2x の SHA-256 は変更前と一致（threads=0/1 とも）。
- 追加テスト: `blurred_rgb_chroma_planes_matches_separate_stages_bits`
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci` がクリーン。
