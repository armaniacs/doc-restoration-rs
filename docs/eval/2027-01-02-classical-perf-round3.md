# 古典 1x/2x 性能改善ラウンド 3（2027-01-02）実測記録

- 一次データ: [2027-01-02-classical-perf-round3-results.json](2027-01-02-classical-perf-round3-results.json)
- 関連: [技術調査](../research/2027-01-02-performance-techniques-survey.md)、PBI-53〜55
- 計測環境: Apple M1（8 論理コア）、macOS Darwin 27.2.0 arm64、rustc 1.101.0、release ビルド。計測時間帯の load average は 5.80〜7.81 で共有マシンの負荷変動あり。
- 入力: `bench_a4` 合成 A4 150dpi 相当（1x は 1240x1754、2x は 620x877 を 1240x1754 に 2x 出力）。追加パリティ確認に `--size 800x600` の 1x。

## 交互 A/B（全ラウンド、除外なし）

| ケース | ラウンド別 before (ms) | ラウンド別 final (ms) | 中央値 before -> final | 変化 |
|---|---|---|---|---:|
| 1x, threads=0, --runs 9, 4 ラウンド | 74.30 / 72.90 / 86.27 / 73.22 | 60.29 / 59.87 / 59.41 / 59.52 | 73.76 -> 59.70 | -19.1% |
| 2x, threads=0, --runs 9, 4 ラウンド | 52.48 / 52.25 / 52.44 / 52.57 | 47.11 / 47.24 / 47.20 / 47.02 | 52.46 -> 47.16 | -10.1% |
| 1x, threads=1, --runs 3, 3 ラウンド | 233.05 / 233.13 / 234.37 | 189.84 / 189.03 / 192.17 | 233.13 -> 189.84 | -18.6% |

全 12 比較ラウンドで final が before を下回った。負荷スパイク等によるラウンド除外は行っていない。中央値は偶数個の場合は中間 2 値の平均。

## 命令数・ピーク RSS（threads=1、`/usr/bin/time -l`、--runs 2）

| 指標 | before | final | 変化 |
|---|---:|---:|---:|
| 1x instructions retired（2 サンプル平均） | 11,477,900,839 | 9,830,841,458 | -14.3% |
| 2x instructions retired | 9,198,427,484 | 8,726,419,910 | -5.1% |
| 1x maximum resident set size（2 サンプル平均） | 169,787,392 B (約 161.9 MiB) | 141,623,296 B (約 135.1 MiB) | -16.6% |
| 2x maximum resident set size | 97,894,400 B (約 93.4 MiB) | 94,142,464 B (約 89.8 MiB) | -3.8% |

## 出力一致（SHA-256）

| 条件 | 導入前 | 導入後 |
|---|---|---|
| classical-1x, A4 1240x1754, threads=0/1 | `0a34d6708caf36a0df6c4cc9a23e057e18991a9559e52a40c855cdcf33391b3d` | 同一 |
| classical-2x, A4 620x877 -> 1240x1754, threads=0/1 | `665869bd43f3804821ae25d75fa182ab1d46b58d26959e6db01c3b2b30d87cbd` | 同一 |
| classical-1x, 800x600, threads=0 | `c6281ae53cf2718696f01dead14b02db566408674843d309a0aa13d196fac7f4` | 同一 |

## 最終ステージ内訳（`--features profile --runs 9 --stages --only classical-1x`、中央値 合計 59.45ms）

| ステージ | ms |
|---|---:|
| analysis.total | 16.394 |
| planes.halftone | 10.670 |
| mask.total | 7.241 |
| restorer.despeckle | 7.389 |
| classical.total | 5.029 |
| whiten.total | 4.153 |
| blend.total | 1.940 |
| snap.total | 2.668 |
| box_blur.horiz | 8.306 |
| box_blur.vert | 2.822 |
| dilate.horiz | 5.927 |
| dilate.vert | 4.097 |
| dilate.small | 0.994 |
| mask.seed | 1.452 |
| mask.filter_specks | 2.109 |
| mask.halo_blur | 1.412 |
| mask.reduce | 0.783 |
| analysis.blurred_rgb_chroma | 5.530 |
| analysis.fullres.pass | 3.085 |
| analysis.ht_halo | 2.400 |
| analysis.p_color_blur | 1.490 |
| despeckle.bg12 | 4.055 |
| planes.bg8 | 4.065 |

注意: 開始時点の参考プロファイル（別時刻・別負荷、`--runs 5`、合計 85.66ms）の `mask.seed` は 2.298ms、`box_blur.horiz` は 11.125ms、`dilate.horiz` は 11.887ms だった。ステージ値は負荷変動の影響を受けるため、採否の主根拠は上記の交互 A/B wall と命令数とする。
