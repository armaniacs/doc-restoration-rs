# PBI: 水平 box blur の 8 行 ILP / 明示 SIMD 比較スパイク

## ユーザーストーリー

CLI / GUI 利用者として、依然として上位の `box_blur.horiz`（最終プロファイル 8.31ms）と VHG `dilate.horiz`（5.93ms）をさらに短縮できるか、実測で採否を決めたい。なぜなら PBI-54 の 4 行 ILP で一定の改善はあったが、survey の未解決候補「8 行 ILP / 明示 NEON・SSE2」は未検証のまま残っているから。

## 背景

- 2027-01-02 最終プロファイル（1x A4, 59.45ms）: `box_blur.horiz 8.306ms`、`box_blur.vert 2.822ms`、`dilate.horiz 5.927ms`、`dilate.vert 4.097ms`。
- `box_blur_horizontal_impl` は 4 行の独立 prefix chain をインターリーブし、行ごとの加算順序を維持して bit 一致を保っている。
- 8 行 ILP はマイクロベンチで r=7/12 に 10% 程度の余地が示唆されたが、r=1..3 では差が小さく、全体パイプラインでの交互 A/B は未実施。
- 明示 SIMD（aarch64 NEON / x86_64 SSE2/AVX2）は stable Rust 1.80 では `std::arch` + `#[target_feature]` が必要で、unsafe と保守コストが増える。採用判断は実測で行う。

## ビジネス価値

- 水平 blur/dilate は 1x wall の約 1/4 を占め、改善余地が大きい。
- スパイクとして「8 行 ILP」「明示 SIMD」「不採用」の判断を数値付きで残し、次回の再試行を防ぐ。
- 出力 bit 一致を維持できれば既存利用者にリスクなく速度改善を届けられる。

## BDD受け入れシナリオ

```gherkin
Scenario: 8 行 ILP は 4 行 ILP と bit 一致する
  Given 幅 1〜300、高さ 1〜513、半径 1〜28 を含むテスト平面がある
  When box_blur_horizontal_f32 と dilate_max_f32 を 8 行 ILP 試作で実行する
  Then 全画素が現行実装の to_bits() と完全一致し、並列/逐次も一致する

Scenario: スパイクは事前に定義した採否基準で終了する
  Given 同一環境の before/after バイナリがある
  When 交互 A/B 4 ラウンド、--stages、/usr/bin/time -l を実行する
  Then 1x wall がノイズを超えて改善し、instructions/RSS が悪化しない場合のみ採用し、そうでなければ不採用理由と数値を残す

Scenario: 明示 SIMD を試す場合も非対応環境で安全にフォールバックする
  Given aarch64 または x86_64 で SIMD 試作をビルドする
  When SIMD 非対応環境または別アーキテクチャで実行する
  Then スカラ実装へフォールバックし、結果が bit 一致する
```

## 受け入れ基準

- [ ] 8 行 ILP 試作を `box_blur_horizontal_impl` と VHG 水平パスの両方（または片方ずつ）でマイクロベンチ比較する。r 別（1,2,3,7,8,12,28）の中央値を記録
- [ ] 採用する場合は全体 `bench_a4` 交互 A/B 4 ラウンドで wall 改善、`/usr/bin/time -l` の instructions と peak RSS が悪化しないことを確認
- [ ] 明示 SIMD を試す場合は `#[cfg(target_arch)]` + 実行時 dispatch とスカラフォールバックを備え、`unsafe` の安全性コメントを書く。ただし「8 行 ILP で十分、または効果なし」なら SIMD は実装せず理由を記録してよい
- [ ] 出力 bit 一致（1x/2x SHA-256、`to_bits` 比較、並列/逐次）を維持
- [ ] 不採用案は実測値・理由とともに `pbi/archive/` の結果メモまたは台帳へ記録
- [ ] `cargo fmt` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` / `make ci` がクリーン

## テスト戦略（t_wadaスタイル）

### 単体テスト
- 既存の `box_blur_horizontal_f32_handles_edges_narrow_widths_and_degenerate_inputs`、`box_blur_horizontal_f32_parallel_matches_sequential_bits_across_bands`、`dilate_max_f32_matches_brute_force_on_boundary_shapes` を回帰として維持。
- 8 行 ILP 用に幅・高さ・半径の追加ケース（行数 < 8、端数行、r > width）を `to_bits` で比較。

### E2E
- `bench_a4 --hash` の 1x/2x threads=0/1 一致。

### 性能
- 同一プロセス内マイクロベンチ（9 回中央値）+ 全体交互 A/B 4 ラウンド + `/usr/bin/time -l`。
- 低 vCPU CI を想定し、wall だけでなく total CPU / instructions を確認する。

## 実装アプローチ

- **スパイク分離**: まず `box_blur_horizontal_impl` の 8 行版を追加的な実験関数として実装し、既存関数と bit 一致を確認。
- 効果が出る半径域を特定（r=7/8/12 など VHG 側も含む）し、全体パイプラインで交互 A/B。
- 効果が限定的なら `dilate_max_f32_vhg` の水平 suffix/prefix 側だけに適用する案も検証。
- 明示 SIMD は 8 行 ILP が不十分かつ見込みがある場合のみ着手し、aarch64 NEON を優先（baseline 機能）。x86_64 は `is_x86_feature_detected!` で AVX2/SSE2 dispatch とスカラ fallback。
- 採用しない実験コードは残さず、数値と理由を記録する。

## 見積もり

2 SP

## 技術的考慮事項

- 依存関係: なし（新規クレート導入はしない。`wide`/`pulp` は追加依存になるため見送り）。
- ビット一致: 行ごとの加算順序を厳守。FMA や再結合 scan は使わない。SIMD では行レーンを独立に保つ。
- Apple Silicon は NEON baseline、SVE なし。Unix CI の x86_64 では AVX2 の有無を実行時に判定。
- 計測環境の負荷変動が大きいため、交互 A/B と commands 記録を必須にする。

## 実装者向け注記

### 現状コードの確認（着手前）
```bash
sed -n '630,900p' crates/doc-restoration/src/classical.rs
grep -n "4 \* (width + 1)\|const G: usize = 4\|fn dilate_max_f32_vhg" crates/doc-restoration/src/classical.rs
```

既存の 4 行 ILP は `box_blur_horizontal_impl` と `dilate_max_f32_vhg` の水平パスにある。PBI-61（定型重複整理）とファイルが重なるため、同時着手する場合は PBI-61 を先に完了するか、変更範囲を明確に分けること。

### 実装手順
1. マイクロベンチ（一時 example または `#[cfg(test)]` の ignored bench）で 4 行 vs 8 行を r 別に比較。一時ファイルはコミットしない。
2. `to_bits` 一致テストを追加。
3. 全体 `bench_a4` 交互 A/B と `/usr/bin/time -l` を計測。
4. 採否を決定し、採用時のみ既存実装へ反映。不採用時はコードを戻し結果メモへ記録。
5. SIMD 案に進む場合は PBI を分けるかスパイク時間内で完結させる。

### 落とし穴
- 8 行 ILP は prefix 配列が 8 * (width + 1) * 4B（約 40KB @1240）で L1 を圧迫し、r=1..3 ではかえって遅くなる可能性がある。
- ベンチで確保した一時 Vec のページフォールトを計測に含めないよう warmup を取る。
- SIMD の shift/load API は lane ごとの行を cross-row で扱うため、転置コストを含めた実測が必要。
- 採用条件を満たさないコードを残さない（evidence-driven）。

## Definition of Done

- [ ] マイクロベンチと全体 A/B の数値、採否理由を結果メモに記録
- [ ] 採用時は bit 一致テスト・SHA 一致・性能確認済み。不採用時はコード差分なし
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`make ci` がクリーン
- [ ] 台帳（pbi/README.md）と CHANGELOG を更新
