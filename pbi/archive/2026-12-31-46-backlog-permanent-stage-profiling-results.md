# PBI-46 結果メモ: ステージ内訳の恒久計測と analysis/classical 内訳の分解

- 実施日: 2026-12-31
- 状態: DONE（`profile` feature + `bench_a4 --stages` / `--hash` を追加）
- 測定環境: Apple Silicon（8 論理コア）、macOS、release ビルド、`bench_a4`（A4 150dpi 相当 1240x1754 合成ページ）。計測時間帯の load average は 6.7〜19（バックグラウンド負荷あり、wall 値は参考値）
- 関連: [PBI-46 PBI](2026-12-31-46-backlog-permanent-stage-profiling.md)、[PBI-45 なぜなぜ分析 30x3 ラウンド 2](2026-12-29-45-backlog-why-why-analysis-30x3-round2.md)

## 結論（先に数値）

1x（text-first + WhitenPaper、threads=0、`--runs 5 --stages` の中央値、合計 90.9ms）:

| ステージ | 中央値 (ms) | 占有 |
|---|---:|---:|
| restorer.to_rgb8 | 0.228 | 0.3% |
| restorer.despeckle | 9.346 | 10.3% |
| planes.luma_halftone | 14.831 | 16.3% |
| planes.bg8 | 4.753 | 5.2% |
| mask.total | 17.189 | 18.9% |
| classical.total | 9.952 | 10.9% |
| analysis.total | 22.669 | 24.9% |
| restorer.bg_for_scale.x1 | 0.185 | 0.2% |
| whiten.total | 5.945 | 6.5% |
| blend.total | 2.189 | 2.4% |
| snap.total | 3.629 | 4.0% |

- 上記 top-level 合計 = 90.916ms で wall 中央値 90.90ms とほぼ一致。計測はパイプライン全体を漏れなく分割できている
- 主要内訳（同一 run の中央値、ms）:
  - **analysis 22.67**: blurred_rgb 6.01 / ht_halo 4.22 / fullres.pass 3.55 / chroma_pointwise 2.00 / p_color_dilate 1.96 / p_color_blur 1.60 / coarse.cells 1.64 / noise 0.38 / ht_core_f32 0.27 / coarse.shaded 0.21 / plane_fit 0.15 / det_morph 0.14
  - **mask 17.19**: filter_specks 6.28（label 2.52 + dilate r10 3.12 + apply 0.02）/ dilate_feather r3 3.44 / dilate_core r2 2.71 / halo_blur r3 1.64 / seed 1.87 / reduce 0.78
  - **planes 19.58**: halftone 14.09（guard_dilate r9 3.25 / bg_wide r28 3.18 / bg_tight r6 3.08 / non_paper_density 2.18 / bfs 1.22 / core 0.69）/ bg8 4.75
  - **classical 9.95**: bg_estimate r12 4.59 / darken 1.91 / sharpen_out 1.76 / fine_blur r1 1.56
  - **despeckle 9.35**: bg12 4.84 / label 2.92 / luma 0.71 / cand 0.69（合成ページは specks small が空のため dilate r10 以降は未実行）
  - **whiten 5.95**（pass 5.62）/ **snap 3.63**（pass 3.62）/ **blend 2.19**
  - 低レベル集計: dilate.horiz 12.41 / dilate.vert 7.89 / dilate.small 10.24、box_blur.horiz 10.89 / box_blur.vert 4.42
- 2x（`--runs 5 --stages`、中央値 58.1ms）: classical 13.96（upscale2x 4.35 / lumas 1.94 / sharpen 1.80 / darken 1.78 / fine_blur 1.69 / bg_estimate 1.27 / bg_upsample 1.00）、whiten 11.24、analysis 7.44、blend 5.79、mask 5.73、snap 4.42、bg_for_scale.x2 4.42

## 実測から得られた知見（PBI-45 の推定との差分）

- PBI-45 の概算「analysis rest ~12ms」は実際には **analysis.total 22.7ms**（推定の約2倍）。blurred_rgb 6.0ms（3 チャンネルの unpach + box_blur r2 各3本 = 6 パス）が最大で、p_color 2.0+1.96+1.60、ht_halo 4.22、fullres 3.55 が続く
- **dilate 合計は 30.5ms（horiz 12.4 + vert 7.9 + small 10.2）**、box_blur 合計 15.3ms（horiz 10.9 + vert 4.4）。両者で wall の約 50%
- 3 回の背景推定（despeckle.bg12 4.84 + planes.bg8 4.75 + classical.bg_estimate 4.59 = 14.2ms）が独立に走っている
- **r=3 の direct カーネル（mask.dilate_feather 3.44ms）は r=6 の VHG（halftone.bg_tight 3.08ms）より遅い**。r4-r7 の閾値最適化だけでなく、r=3 の切替点も要再評価
- 1x では `whiten` と `snap` が BilinearMap を恒等写像として使っている（map_new は 0.01ms で、コストは sample 側）。BilinearMap 生成の再利用は効果が薄く、**恒等写像の直接参照 fast path** が本命
- classical 1x は bg_estimate r12（4.59ms）が本体の約 46% を占める

## 実装

- `crates/doc-restoration/src/profile.rs`: `profile` feature 有効時のみコンパイルされる thread-local ステージ計時。`StageRecord { name, elapsed }` と `scope`/`take`
- `lib.rs`: `profile_scope!` マクロ（feature 無効時は式のみに展開、ゼロコスト）、`#[cfg(feature = "profile")] pub mod profile`
- `restorer.rs` / `classical.rs` / `mask.rs` / `paper.rs`: 主要ステージと analysis/classical/mask/halftone/despeckle/dilate/box_blur の内訳に計時を挿入
- `bench_a4.rs`: `--stages`（feature 無効ビルドでは明確なエラー）、`--hash`（出力 RGB の SHA-256 を JSON に出力）、`stages_ms` を中央値降順で JSON 出力

## パリティ（PBI-47 作業前の基準ハッシュ）

`bench_a4 --runs 1 --hash`（profile なし、release）:

- classical-1x (threads=0, default): `0a34d6708caf36a0df6c4cc9a23e057e18991a9559e52a40c855cdcf33391b3d`
- classical-1x (threads=1): 同上
- classical-2x (threads=0, default): `665869bd43f3804821ae25d75fa182ab1d46b58d26959e6db01c3b2b30d87cbd`

## 検証

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 警告
- `cargo test --workspace`: 100 passed（9 suites）
- `cargo test -p doc-restoration --features profile`: 68 passed（4 suites）
- `make ci`: pass（Python 248 tests, skipped=72、docs 文字種検査）
- profile なしビルドで `bench_a4 --stages`: 終了コード 1 と明確なエラーメッセージを確認
- profile 有無の A/B（`--only classical-1x --runs 7`、交互 4 ラウンド、default 中央値 91.4〜96.7ms / profile 90.5〜95.7ms）: 差は環境ノイズ内で、計測オーバーヘッド（scope 約 30 回/call）は 2% 未満。既定ビルドはマクロが完全に消えるためゼロコスト

## 再評価した次ラウンド候補（PBI-47 以降）

1. **1x 恒等 BilinearMap fast path（whiten/snap）**: whiten.pass 5.62 + snap.pass 3.62 のサンプリングを直接参照化。実装小・bit-exact・数 ms 期待 → PBI-47 として着手
2. RGB blur 融合（analysis.blurred_rgb 6.0ms の unpack 3 パス除去）
3. 背景推定の重複削減（bg12 の重複 4.84ms 等。ただし despeckle 前後で画素差分が生じるため要設計/互換判断）
4. box_blur 水平パス（10.9ms）と dilate 水平/小半径カーネルの行内 ILP / 明示 SIMD 検討（bit-exact を維持できる行並列のILP化から）
5. mask.filter_specks 6.3ms の削減（label 2.5ms のデータ構造簡素化、dilate r10 3.1ms）
