# PBI: `analysis.fullres.pass` の BilinearMap サンプリング最適化

## ユーザーストーリー

CLI / GUI 利用者として、紙面保護解析の `analysis.fullres.pass`（最終プロファイル 3.09ms、analysis 内で上位）を bit 一致を保ったまま短縮したい。なぜなら PBI-46 の恒久計測で見えるようになり、現状は画素ごとに `sample2` の x/y 係数参照・境界チェックを繰り返しているから。

## 背景

- 2027-01-02 最終ステージ内訳（`bench_a4 --stages --runs 9`, 1x A4）: `analysis.total 16.39ms` のうち `analysis.fullres.pass 3.09ms`。
- `fullres.pass` は coarse grid（cw x ch）から full-res（w x h）への `BilinearMap::sample2` を全画素 2 回（paper_surface_c と shaded_c）呼び、さらに p_color_dil / p_color_blur / ht_halo / halftone_guard を合成している。
- `BilinearMap` は `x0/x1/tx` と `y0/y1/ty` を事前計算しているが、`sample2` の各呼び出しで y 側の係数と 2 プレーンの参照を毎回行う。行ループ内で y 係数を固定し、x 係数を事前展開した専用行処理にすれば、bounds check や再計算を減らせる可能性がある。

## ビジネス価値

- 出力ビットを一切変えずに analysis の主要ステージを削減できる。目標は `analysis.fullres.pass` を 20% 以上（1x wall で約 0.5ms 以上）改善。
- 効果がなければ不採用として記録し、次の最適化候補の判断材料になる（evidence-driven）。

## BDD受け入れシナリオ

```gherkin
Scenario: 最適化後も fullres 合成結果が bit 一致する
  Given 任意の coarse-to-full サイズ（cw < w、cw == w、端数セルあり）のプレーンがある
  When 旧 sample2 ベースの参照実装と新しい行最適化実装を実行する
  Then 全画素の paper_surface と protect が to_bits() で完全一致する

Scenario: 並列/逐次で同じ結果になる
  Given 131x513 以上の入力を RowParallelGuard 有効/無効で処理する
  When fullres パスを実行する
  Then 両者の出力が bit 一致し、行分割の境界で差が出ない

Scenario: ステージ計測で改善が確認できる、または悪化なら不採用記録が残る
  Given 同一環境の before/after バイナリがある
  When bench_a4 --runs 9 --stages と交互 A/B、/usr/bin/time -l を実行する
  Then 改善時は採用し、命令数・RSS を悪化させず、悪化時は理由と数値を結果メモに残す
```

## 受け入れ基準

- [ ] `BilinearMap` に行ループ用のサンプリング API を追加するか、`paper.rs` の `fullres.pass` で y 係数（y0/y1/ty と行オフセット）を x ループ外へ hoist した実装を試作する
- [ ] 演算の順序（`a00 + (a10 - a00) * tx`、`top + (bot - top) * ty`）と `max`/`clamp` の適用順を変更しない
- [ ] 参照実装との `to_bits()` 比較テストを追加（複数サイズ・端数・dst==src・並列/逐次）
- [ ] `bench_a4 --hash` の 1x/2x 出力 SHA-256 が一致
- [ ] 交互 A/B と `/usr/bin/time -l` で wall / instructions / RSS を比較し、改善または明確な不採用理由を記録
- [ ] 不採用の場合はコードを戻し、計測値を台帳・結果メモに残す
- [ ] `cargo fmt` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` / `make ci` がクリーン

## テスト戦略（t_wadaスタイル）

### 単体テスト
- `interp.rs` に BilinearMap の行最適化関数と既存 `sample2` の一致テスト（`to_bits`）。
- `paper.rs` で `fullres.pass` 単体（または同等の参照計算）を複数解像度で比較。既存テスト `blurred_rgb_chroma_planes_matches_separate_stages_bits` と同様の bit 比較パターンを使う。

### E2E
- `bench_a4 --hash` 1x/2x と既存の `restoration_e2e` 全件。

### 性能
- `bench_a4 --only classical-1x --runs 9 --stages` で `analysis.fullres.pass` の中央値比較。
- 前後バイナリ交互 A/B 4 ラウンド、`/usr/bin/time -l` の instructions retired と maximum resident set size。

## 実装アプローチ

- **Outside-In**: `fullres.pass` の参照比較テストを先に書く（現行実装を参照に固定）-> 最適化実装へ差し替え RED/GREEN を確認。
- 案 A（推奨・小）: `BilinearMap` に `sample2_into_rows` 相当を追加し、行ごとに y 係数を 1 回だけ読み、列ごとの x 係数をローカル配列へコピーしてからループする。
- 案 B: `fullres.pass` 内で `map_row_bands2` のバンド内 x ループを行ループにし、`sample2` 呼び出しを手動インライン化する。
- 案 C: 係数を `u16` 固定小数化する案は演算結果が変わるため不採用（bit 一致契約外）。
- まず案 A を実装し、改善がノイズ内なら案 B も比較。どちらも採用条件は「hash 一致 + 交互 A/B で改善」。

## 見積もり

1 SP

## 技術的考慮事項

- 依存関係: なし。
- `BilinearMap` のフィールドは private のため、公開 API は `pub(crate)` に閉じる。
- `fullres.pass` は `map_row_bands2` で 64 行バンド並列。行単位最適化はバンド境界に依存しない点演算のため、並列/逐次の bit 一致は維持される。
- 計測は負荷変動があるため交互 A/B と命令数併記を必須とする。

## 実装者向け注記

### 現状コードの確認（着手前）
```bash
sed -n '40,180p' crates/doc-restoration/src/interp.rs
sed -n '540,610p' crates/doc-restoration/src/paper.rs
grep -n "analysis.fullres.pass" crates/doc-restoration/src/paper.rs
```

`BilinearMap::sample2` は既に `#[inline]` で、`fullres.pass` は `map_row_bands2(&mut paper_surface, &mut protect, w, |y0, band_s, band_p| ...)` の形。行ループ + x ループへ書き換え時は既存の `profile_scope!("analysis.fullres.pass", ...)` 名を維持する。

### 実装手順
1. 参照比較テストを追加（既存 `sample2` ベースの結果を固定）。
2. 案 A を実装してテスト GREEN。
3. `bench_a4 --stages` と交互 A/B・instructions を計測。
4. 改善が確認できなければ案 B を試し、両案とも悪化/同等なら元に戻して結果メモに不採用記録。

### 落とし穴
- `sample2` の 2 プレーン合成順や `max` の順序を変えない。
- `p_color_dil` と `p_color_blur` の読み出し・`combined >= 0.99` の条件分岐を惰性で変えない。
- 小さすぎる画像（cw==w 等）で `BilinearMap` の境界 clamp が変わらないよう、既存 `test_support` / 単体テストの端ケースを通す。

## Definition of Done

- [ ] BDD シナリオがテストで固定されている
- [ ] 出力 SHA-256 が 1x/2x で完全一致
- [ ] 計測結果（採用または不採用理由）を結果メモと台帳へ記録
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci` がクリーン
