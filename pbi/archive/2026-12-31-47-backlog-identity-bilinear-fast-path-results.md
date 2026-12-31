# PBI-47 結果メモ: 1x 恒等 BilinearMap の直接参照 fast path（whiten/snap）

- 実施日: 2026-12-31
- 状態: DONE（採用）
- 測定環境: Apple Silicon（8 論理コア）、macOS、release ビルド、`bench_a4`（1240x1754 合成 A4）。計測時間帯は load average 5〜22 と高負荷で、wall の絶対値は変動が大きい
- 関連: [PBI-47 PBI](2026-12-31-47-backlog-identity-bilinear-fast-path.md)、[PBI-46 結果メモ](2026-12-31-46-backlog-permanent-stage-profiling-results.md)

## 実装

- `paper.rs` の `whiten_paper_background` / `snap_near_white_paper` で、`analysis.width == ow && analysis.height == oh`（1x）のとき `BilinearMap` を構築せず解析プレーンを `idx` で直接参照する
- 2x / 異寸は従来の BilinearMap 経路を維持
- `interp.rs` に恒等写像の単体テスト `identity_map_sample_matches_direct_plane_bits` を追加（正負・0・非正規化値を含む平面で、非ゼロ値は f32 ビット完全一致、±0 は値同値で下流の u8 出力に影響なし）

## パリティ（出力 SHA-256 完全一致）

`bench_a4 --runs 1 --hash`:

| 条件 | 導入前 | 導入後 |
|---|---|---|
| classical-1x (threads=0) | `0a34d6708caf36a0df6c4cc9a23e057e18991a9559e52a40c855cdcf33391b3d` | 同一 |
| classical-1x (threads=1) | 同上 | 同一 |
| classical-2x (threads=0) | `665869bd43f3804821ae25d75fa182ab1d46b58d26959e6db01c3b2b30d87cbd` | 同一 |

## 実測

- **命令数（`/usr/bin/time -l` の instructions retired、`--threads 1 --runs 1`＝ウォームアップ含む2復元）**: 9,686,006,952 → **9,090,768,844（-6.13%）**
- **プロセス合計 CPU 時間（user+sys、`--runs 7`＋ウォームアップ＝8 復元、交互 3 ラウンド）**:
  - 導入前: 4.73 / 4.78 / 5.07 s（中央値 4.78s）
  - 導入後: 4.68 / 4.68 / 4.59 s（中央値 4.68s、-2.1%。8 復元合計で約 -0.10s 約 -12.5ms/復元の CPU）
- **wall の交互 A/B（`--runs 11`、負荷変動あり）**: 同一ラウンド内では導入後が劣ることはなく、例: R1 90.49→89.40ms、R2 96.41→93.08ms、R3 106.68→94.10ms、R4 116.46→107.19ms（先行バイナリ→導入後。負荷ドリフトが大きく絶対値のばらつきは ±15ms 程度）
- **`--stages` の相対シェア**: `whiten.total` は導入前 6.54% → 導入後 4.86%、`snap.total` は 3.99% → 3.06%（負荷で総時間が膨らんだ run の比較のため比率で評価。1x wall 換算で約 2.4ms 相当の削減見込み）。1x では `whiten.map_new` / `snap.map_new` が記録されなくなった

## 検証

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 警告
- `cargo test --workspace`: 101 passed（9 suites）
- `cargo test -p doc-restoration --features profile`: 69 passed（4 suites）
- `make ci`: pass（Python tests, skipped=72、docs 文字種検査）

## 備考

- 環境は終日バックグラウンド負荷（Spotlight metadata / XProtect / node の短命プロセス等）が上下し、PBI-44 記録時よりさらに不安定だった。絶対 wall の確定値は静穏時に再計測するのが望ましいが、命令数・CPU 時間・相対シェア・ハッシュ一致の 4 点で効果とパリティを裏付けた
