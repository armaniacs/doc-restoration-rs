# PBI-52 結果メモ: despeckle と classical の紙地背景推定の重複削減

- 実施日: 2027-01-01
- 状態: DONE（採用）
- 計測環境: Apple Silicon（8 論理コア）、macOS、release ビルド、`bench_a4`（1240x1754 合成 A4、text-first + WhitenPaper）。計測時間帯の load average は 4〜7 で、wall は変動が大きいため決定的な命令数・CPU 時間も併記
- 関連: [PBI-52 PBI](2027-01-01-52-backlog-reuse-despeckle-paper-bg.md)、[PBI-51 結果メモ](2027-01-01-51-backlog-dilate-small-vectorizable-results.md)、[PBI-50 結果メモ](2027-01-01-50-backlog-box-blur-fused-bands-results.md)

## 実装

- `classical.rs`:
  - `DespecklePlanes { lumas, paper_bg12 }` と `DespeckleResult { image, unchanged_planes }` を追加
  - `despeckle_isolated_paper_specks_with_planes` は、小さな孤立スペックが 0 件で画像を返す場合（`small.is_empty()`）に、計算済みの輝度プレーンと半径 12 の紙地背景プレーンを `Some` で返す。スペックを除去した場合や対象外サイズでは `None`
  - `restore_classical_1x` / `restore_classical_2x` に `precomputed_bg: Option<&[f32]>` を追加
- `mask.rs`: `luma_and_halftone_planes` を `compute_luma_plane` と `halftone_guard_planes` に分解
- `restorer.rs`: despeckle が画像を変更しなかった場合、輝度プレーンを halftone / classical へ、半径 12 背景プレーンを `cfg.blur_radius == 12` のとき classical 1x/2x へ再利用する。despeckle がスペックを除去した場合や半径が異なるプリセット（Crisp の 14）では従来どおり再計算する

## 実測

### ステージ内訳（`bench_a4 --only classical-1x --runs 5 --stages`、代表値）

| ステージ | 変更前（PBI-51 後） | 変更後 |
|---|---:|---:|
| classical.total | 約 9.8ms | **5.229ms** |
| classical.bg_estimate | 約 4.6ms | 記録なし（再利用） |
| planes.luma | 0.74ms | 記録なし（再利用） |
| despeckle.bg12 | 4.855ms | 4.855ms（despeckle 自体は必要） |

### パイプライン全体（post48 = ラウンド開始時、post52 = 本 PBI 後、`bench_a4 --runs 9` 交互 4 ラウンド）

| ラウンド | post48 | post52 |
|---|---:|---:|
| R1 | 100.17ms | 79.62ms |
| R2 | 94.31ms | 78.86ms |
| R3 | 96.53ms | 81.44ms |
| R4 | 100.46ms | 84.41ms |
| 中央値 | 98.4ms | **80.5ms** |

- 上記は PBI-51 と PBI-52 の合算効果。PBI-52 単独（post51 vs post52、`--runs 3`、`/usr/bin/time -l`、1x）:
  - 実行命令数 17,212,597,642 → **16,063,960,973（-6.7%）**
  - user CPU 1.59s → **1.47s（-7.5%）**、中央値 80.05 → 75.45ms
  - ピーク RSS 179.1MB → 188.0MB（+8.9MB。再利用する半径 12 背景プレーンを mask 推定中も保持するため）
- 2x（post48 vs post52、`--runs 10`）: 命令数 37,075,811,264 → **35,025,342,338（-5.5%）**、user CPU 3.37s → 3.06s、中央値 61.65 → 54.20ms
- 逐次 `--threads 1` 1x（`--runs 3`）: 294.62ms → **236.74ms（-19.6%）**（PBI-51+52 合算）

### 出力一致（SHA-256）

| 条件 | 導入前 | 導入後 |
|---|---|---|
| classical-1x (threads=0) | `0a34d6708caf36a0df6c4cc9a23e057e18991a9559e52a40c855cdcf33391b3d` | 同一 |
| classical-1x (threads=1) | 同上 | 同一 |
| classical-2x (threads=0) | `665869bd43f3804821ae25d75fa182ab1d46b58d26959e6db01c3b2b30d87cbd` | 同一 |

## 検証

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 警告
- `cargo test --workspace`: 107 passed（9 suites）
- `cargo test -p doc-restoration --features profile`: 71 passed（4 suites）
- `make ci`: pass（Python 248 tests, skipped=72、docs 文字種検査）
- 追加テスト: `despeckle_returns_unchanged_planes_only_when_image_is_unchanged`（スペックなし→Some で独立計算と bit 一致、スペックあり→None）

## 備考

- 合成ベンチページは孤立スペックを含まないため、この経路の恩恵を受ける。実スキャンでスペックが除去されるページでは再利用されず、従来どおり post-despeckle 画像から再計算される（bit 一致は常に維持）
- ラウンド全体（PBI-51+52）の合算では、1x 中央値 98.4 → 80.5ms（約 -18%）、命令数 -14.2%、user CPU -12.4%
