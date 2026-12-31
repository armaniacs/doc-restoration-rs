# PBI-51 結果メモ: dilate 小半径カーネル（r=1..=3）のベクトル化可能化

- 実施日: 2027-01-01
- 状態: DONE（採用）
- 計測環境: Apple Silicon（8 論理コア）、macOS、release ビルド、`doc-restoration` の決定論的 1240x1754 f32 平面（同一プロセス内 9 回中央値、`RowParallelGuard` 有効/無効の双方）
- 関連: [PBI-51 PBI](2027-01-01-51-backlog-dilate-small-vectorizable.md)

## 実測

### dilate 単体（1240x1754、9 回中央値）

| radius | 変更前 small | 変更後 small | VHG（参考） | 変更前→変更後 |
|---:|---:|---:|---:|---:|
| 1 | 1.985ms | **0.982ms** | 3.345ms | -50.5% |
| 2 | 2.529ms | **1.377ms** | 3.129ms | -45.6% |
| 3 | 3.223ms | **1.995ms** | 3.181ms | -38.1% |

逐次（`parallel=false`）: r=1 8.839→2.417ms、r=2 10.189→4.610ms、r=3 13.969→6.941ms。

### パイプライン全体（`bench_a4 --only classical-1x --runs 9`、交互 4 ラウンド、変更前=post48 バイナリ / 変更後=post51 バイナリ）

| ラウンド | 変更前 | 変更後 |
|---|---:|---:|
| R1 | 86.40ms | 79.59ms |
| R2 | 86.21ms | 79.13ms |
| R3 | 85.93ms | 79.49ms |
| R4 | 85.88ms | 79.15ms |

- 中央値（4 ラウンド）: 86.0ms → **79.3ms（約 -7.8%）**。負荷平均は 3.2〜4.3
- `--stages` の `dilate.small` は 10.24ms（PBI-46 安静時）→ 5.13ms（PBI-51 直後の計測、負荷ありのため参考値）

### 出力一致（SHA-256）

| 条件 | 導入前 | 導入後 |
|---|---|---|
| classical-1x (threads=0) | `0a34d6708caf36a0df6c4cc9a23e057e18991a9559e52a40c855cdcf33391b3d` | 同一 |
| classical-1x (threads=1) | 同上 | 同一 |
| classical-2x (threads=0) | `665869bd43f3804821ae25d75fa182ab1d46b58d26959e6db01c3b2b30d87cbd` | 同一 |

## 実装

- `classical.rs`: `dilate_max_row` を追加（左端・内側・右端を分割し、内側の r=1/2/3 は固定タップ数でベクトル化可能な形に）
- `classical.rs`: `dilate_max_f32_vhg` を分離し、`dilate_max_f32` は r<=3 で small、それ以外で VHG を呼ぶディスパッチャに
- 切替点 r<=3 は再実測（VHG r=3 3.18ms に対し最適化後 small 1.995ms）のため維持

## 検証

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 警告
- `cargo test --workspace`: pass（105 tests、9 suites）
- `cargo test -p doc-restoration --features profile`: pass
- `make ci`: pass
- 追加テスト: `dilate_max_row_matches_naive_for_edges_and_narrow_rows`（幅 1/2/3/5/9/37 × 半径 1/2/3/4）
