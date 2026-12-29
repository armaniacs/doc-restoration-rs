# v0.4.0 ONNX モデル経路の v0.3.0 対面実測（2026-12-30）

- 目的: 公式 ONNX モデル経路（タイル推論）の v0.4.0 スループット・max RSS を、git タグ `v0.3.0` と同一ハーネスで正面比較する（古典経路の対面実測は [2026-12-29-v0.4.0-throughput-vs-v0.3.0.md](2026-12-29-v0.4.0-throughput-vs-v0.3.0.md)）
- 結論: **モデル経路は全ターゲットで 3.4〜8.1% 短縮、max RSS も全ターゲットで低減**（-4.2〜-16.0 MB）。モデル自体は凍結 `v0.1.0` の 3 本から変更しており、タイル並列化は bit-exact（回帰テスト済み）
- 状態: DONE（`v0.4.0` 公開済み。本測定は site トップのモデル経路表の差し替え用）

## 結果サマリー（ラウンド中央値の中央値、threads=1）

| ターゲット（モデル / 領域） | v0.3.0 | v0.4.0 | 短縮率 | v0.3.0 RSS | v0.4.0 RSS | RSS 差 |
|---|---:|---:|---:|---:|---:|---:|
| 2x-t128 / full-page | 988.0 ms | 907.5 ms | -8.1% | 191.3 MB | 182.8 MB | -8.5 MB |
| 2x-t128 / text-first | 1,079.9 ms | 1,005.5 ms | -6.9% | 196.5 MB | 192.3 MB | -4.2 MB |
| 2x-t256 / text-first | 1,109.3 ms | 1,045.4 ms | -5.8% | 271.2 MB | 255.2 MB | -16.0 MB |
| 1x-aux / full-page | 3,031.8 ms | 2,929.9 ms | -3.4% | 288.4 MB | 280.9 MB | -7.5 MB |
| 1x-aux / text-first | 3,121.0 ms | 2,986.6 ms | -4.3% | 291.7 MB | 281.9 MB | -9.8 MB |

ラウンド別のばらつき（ラウンド中央値の最小〜最大）:

| ターゲット | v0.3.0 | v0.4.0 |
|---|---|---|
| 2x-t128-fp | 975.4〜1,010.6 ms | 906.0〜942.4 ms |
| 2x-t128-tf | 1,077.1〜1,083.9 ms | 997.3〜1,017.5 ms |
| 2x-t256-tf | 1,106.8〜1,116.0 ms | 1,042.5〜1,058.2 ms |
| 1x-fp | 3,013.2〜3,044.7 ms | 2,912.5〜2,939.1 ms |
| 1x-tf | 3,078.8〜3,146.7 ms | 2,978.8〜3,054.7 ms |

全ラウンドで v0.4.0 が v0.3.0 を下回り、短縮の方向は全ターゲットで一貫しています。

## 観察

1. 短縮幅はタイル数の多い（小さいタイル＝並列度の高い）ターゲットほど大きい傾向: 2x-t128（35 タイル）-8.1% / -6.9%、2x-t256（同面積を 256 タイルへ）-5.8%、1x-aux（256 タイル + 補助平面）-3.4〜-4.3%。t128 は fp/tf で並列に回せるタイル数が異なるため差が出る
2. max RSS は全ターゲットで低減（2x-t256 で最大 -16.0 MB）。v0.4.0 のバッファ確保削減（PBI-44 のバンド局所バッファ）がモデル経路にも効いている
3. モデル出力は不変: タイル並列化は bit-exact で、行並列の bit 一致 e2e 試験（コミット `843af44`）と CHANGELOG [0.4.0] の記載どおり

## 測定方法

- ハーネス: `crates/doc-restoration/examples/bench_a4.rs`（`--model-dir` + `--only <model> --region <full-page|text-first> --threads 1 --runs 4`、両タグで同一ファイル）
- モデル: GitHub Release `v0.1.0` から 3 本を取得し、`crates/doc-restoration/manifest.json` の SHA-256・サイズで検証してから使用（配置は `eval-local/`、git 管理外）
- 交互実行（ABBA 方式）: 各ラウンドで v0.3.0 -> v0.4.0 と v0.4.0 -> v0.3.0 の実行順を反転し、4 ラウンド × 5 ターゲット × 2 バージョン（40 レコード）。各実行は warmup 1 回 + runs=4 の中央値を 1 レコードとして出力
- max RSS: `/usr/bin/time -l` で 2 セッションずつ（各 warmup + runs=3）計測し平均。生値は [2026-12-30-onnx-maxrss-v0.4.0-vs-v0.3.0.txt](2026-12-30-onnx-maxrss-v0.4.0-vs-v0.3.0.txt)
- 環境: Apple M1（arm64、8 論理コア）、16 GB RAM、`rustc 1.101.0`、`--release`。測定期間の load avg は 2.9〜6.7（常駐プロセスの背景負荷あり、全レコードに記録）。交互実行により相対比較は頑健
- 生データ: [2026-12-30-onnx-throughput-vs-v0.3.0-raw.jsonl](2026-12-30-onnx-throughput-vs-v0.3.0-raw.jsonl)（40 レコード）、集約は [2026-12-30-onnx-throughput-vs-v0.3.0-summary.json](2026-12-30-onnx-throughput-vs-v0.3.0-summary.json)

### 再現手順

```sh
git worktree add ../docrestoration-bench-v030 v0.3.0
CARGO_TARGET_DIR=/tmp/cargo-v030 cargo build --release -p doc-restoration --example bench_a4
cargo build --release -p doc-restoration --example bench_a4

# 交互に実行する（例: 1 ラウンド分、モデルは manifest.json 検証済みを model-dir へ）
/tmp/cargo-v030/release/examples/bench_a4 --model-dir /path/to/assets \
  --only text-first-2x-t128-v0.1.0 --region full-page --threads 1 --runs 4
target/release/examples/bench_a4 --model-dir /path/to/assets \
  --only text-first-2x-t128-v0.1.0 --region full-page --threads 1 --runs 4
```

## 注意点

- v0.3.0 の 12/26 記録値（例: 2x-t128 fp 979.3 ms）と本測定の v0.3.0 値（988.0 ms）は約 1% 違う。背景負荷と runs 数（3 -> 4）の違いによる誤差の範囲で、本測定は同日交互実行のため対面比較として頑健
- `threads=1` で統一しているのは、12/26 のモデル経路記録と条件を揃えるため。`threads=0`（頁間並列）の対面比較は未実施
- 本測定は合成 A4 ページ（ベンチハーネス描画）であり、実スキャンでの体感確認は PBI-44 結果メモの宿題として継続
