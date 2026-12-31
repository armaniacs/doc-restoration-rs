# PBI-48 結果メモ: RGB 展開と box blur の融合 - 不採用

- 実施日: 2026-12-31
- 状態: **不採用（実測悪化により棄却）**。コードは元に戻し、採用変更なし
- 関連: [PBI-48 PBI](2026-12-31-48-backlog-rgb-blur-fusion.md)、[PBI-46 結果メモ](2026-12-31-46-backlog-permanent-stage-profiling-results.md)

## 実測と不採用理由

- 実装した案: `blurred_rgb_planes` で unpack 平面を作らず、`box_blur` の水平 prefix 計算を raw RGB バイトから直接行う（stride 3 読み）
- f32 出力は参照実装と to_bits 完全一致、パイプライン出力 SHA-256 も 1x/2x で完全一致した（正しさは問題なし）
- しかし同一プロセス内で旧実装と新実装を交互計測した結果（1240x1754、r=2、RowParallelGuard 有効、15 回中央値）:
  - 旧実装（unpack 3 平面 + box_blur x3）: **5.929ms**
  - 融合実装（raw から直接 horizontal）: **7.962ms（+34.3% 悪化）**
- 全体の `instructions retired` は 9,090,768,844 → 8,994,784,019（-1.0%）とわずかに減ったが、strided な RGB 読みが連続プレーン読みより遅く、wall は PBI-47 比で若干悪化した（4 ラウンド中 3 ラウンドで +0.7〜4.7ms）
- 原因の推定: 水平 blur の prefix 累積ループが stride-3 の u8 読みと f32 変換を抱え込み、行単位の連続アクセス・VLO 最適化の恩恵を失う。unpack 自体は並列の単純コピーで、連続平面経路の高速性を支えていた

## 記録（次回の再試行防止）

| 案 | 実測 | 判定 |
|---|---:|---|
| unpack 3 平面 + box_blur x3（現行） | 5.929ms | 維持 |
| raw RGB から直接 horizontal prefix（本 PBI） | 7.962ms | 不採用 |

## 次に検討する場合

- unpack を「1 パスで 3 平面を書く」形にまとめる案は未検証（raw を 3 回読むのを 1 回にするが、書き先は連続プレーンのまま）。今回は PBI の主目的（horizontal への融合）が悪化したため未実施
- 検証コードは戻しており、`cargo test --workspace` 等は元の実装でパスする
