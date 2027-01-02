# PBI-54 結果メモ: 水平スキャンの行 ILP と画素ループの除算除去

- 実施日: 2027-01-02
- 状態: DONE（採用）
- 関連: [PBI-54](2027-01-02-54-backlog-horizontal-ilp-and-divmod-removal.md)、[技術調査](../../docs/research/2027-01-02-performance-techniques-survey.md)

## 実装

- `classical.rs`: `box_blur_horizontal_impl` の prefix 加算を 4 行単位でインターリーブ（残り行は従来ループ）。`dilate_max_f32_vhg` の水平パスで suffix / prefix / combine を 4 行ずつ処理。
- `mask.rs`: `estimate_text_mask_with_halftone` の seed、`feather_blend` の非整列（2x）経路をネストした行/x ループへ書き換え。
- `paper.rs`: `analysis.fullres.pass`、`whiten_paper_background`、`snap_near_white_paper` の map 経路をネストした行/x ループへ書き換え。
- `restorer.rs`: `clamp_invented_chroma` を同様に書き換え。`bg_for_scale` を `Cow` 化し、1x の whiten / blend で不要な全画像 clone を廃止。

## 実測（1x、1240x1754）

| 指標 | 変更前 | 変更後 |
|---|---:|---:|
| box_blur.horiz（プロファイル参考値、開始時 --runs 5 vs 最終 --runs 9） | 11.13ms | 8.31ms |
| dilate.horiz（PBI-53 と合算、同プロファイル参考値） | 11.89ms | 5.93ms |
| mask.seed（同プロファイル参考値） | 2.30ms | 1.45ms |
| 1x 命令数（threads=1、--runs 2） | 11.48B | 9.83B（PBI-53/55 含む合算） |
| 1x 逐次 wall（交互 3 ラウンド中央値） | 233.13ms | 189.84ms（合算、約 -18.6%） |

- ステージ値は負荷変動の影響を受けるため参考値。一次データと全ラウンドは [実測記録](../../docs/eval/2027-01-02-classical-perf-round3.md) を参照。

- 4 行 ILP はスカラコードのまま FP 加算レイテンシを隠すため、bit 一致を保てる。マイクロベンチでは r=7/12 で 8 行 ILP の余地も見えたが、r=1..3 では差がなく、複雑さに見合わないため 4 行を採用。
- 除算・剰余除去は `mask.seed` などで小～中程度の改善。命令数全体でも約 3% の削減に寄与。

## パリティ・検証

- 1x / 2x の SHA-256 は変更前と一致（[PBI-53 結果メモ](2027-01-02-53-backlog-binary-morphology-and-run-labeling-results.md)参照）。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci` がクリーン。
