# PBI: `whiten` / `snap` 点演算パスの個別最適化

## ユーザーストーリー

CLI / GUI 利用者として、出力の最終段 `whiten.total`（4.15ms）、`snap.total`（2.67ms）、`blend.total`（1.94ms）の合計約 8.8ms を、出力ビットを変えずに短縮したい。なぜなら PBI-55 で 3 段の 1 パス融合は wall が悪化して不採用になったが、各パス単体の最適化余地は未検討のまま残っているから。

## 背景

- 2027-01-02 最終プロファイル（1x A4、median 59.45ms）: `whiten.pass` 4.15ms、`snap.pass` 2.67ms、`blend` 1.94ms。
- `whiten_paper_background` は点ごとに `rgb_luma`、`smoothstep`、3 チャンネルの正規化/リフト/丸めループを実行し、保護領域では早期 continue する。
- `snap_near_white_paper` は保護率と chroma/luma の条件分岐後、3 チャンネルを書き換える。大部分の画素で早期 continue するが、分岐と `f32::from` 変換が多い。
- 融合はレジスタ圧・分岐増で悪化した（PBI-55 の不採用記録）ため、各パスの単純さを保ったまま ILP・分岐削減・計算の hoist を検証する。

## ビジネス価値

- ノイズ内でも最終出力段の合計 8.8ms のうち 20% 以上を削れれば 1x wall を約 1-2ms 改善できる。
- 出力は bit 一致で固定し、不採用時も測定値を残す。
- whiten/snap は 1x/2x の両経路（2x は BilinearMap サンプリングも含む）で効く可能性がある。

## BDD受け入れシナリオ

```gherkin
Scenario: whiten/snap の変更が出力ビットを変えない
  Given 1x/2x の古典復元入力と Analyze 済みの保護・紙面プレーンがある
  When 最適化後の whiten / snap を実行する
  Then 全画素の RGB が旧実装の参照結果と完全一致する

Scenario: 保護領域と非保護領域の境界で早期 return が保たれる
  Given 保護率 0.001 近傍、chroma 0.06 近傍、luma 0.86/0.93 近傍を含むテスト画像がある
  When whiten / snap を実行する
  Then 旧実装と同じ画素が書き換え/非書き換えのままになり、to_bits と u8 出力が一致する

Scenario: ステージ計測と交互 A/B で改善が確認できる
  Given 同一環境の before/after バイナリがある
  When bench_a4 --runs 9 --stages と交互 A/B、/usr/bin/time -l を実行する
  Then 出力 SHA-256 一致、wall 改善、命令数・RSS 非悪化なら採用し、そうでなければ不採用記録を残す
```

## 受け入れ基準

- [ ] 旧実装の挙動を参照として固定する単体テストを追加（保護率・色差・輝度の境界値を含む 1x/2x）
- [ ] `whiten.pass` で 3 チャンネルループを明示変数化・定数 hoist・分岐予測を悪くしない形へ整理し、演算順序を変えない
- [ ] `snap.pass` で `u8 -> f32` 変換と条件評価を整理する案を試作（同一画素独立の 4 並列 ILP など、bit 一致を保つ範囲）
- [ ] 1x/2x の `bench_a4 --hash` SHA-256 が完全一致
- [ ] 交互 A/B（`--runs 9`, 4 ラウンド）と `/usr/bin/time -l` で whiten.total / snap.total / wall / instructions / RSS を比較
- [ ] 採用なら CHANGELOG と結果メモへ、不採用なら理由と実測値を台帳へ記録
- [ ] `cargo fmt` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` / `make ci` がクリーン

## テスト戦略（t_wadaスタイル）

### 単体テスト
- `paper.rs` の既存 `run_whiten` テストを拡張し、境界値画像で旧実装と新実装の u8 出力一致を固定する。
- 1x と 2x（BilinearMap 経路）の両方を含める。2x は `scale` 違いで `analysis.width != ow` を満たす小さな入力を用意する。
- `snap_near_white_paper` は `&mut RgbImage` を直接呼び、変化なし画素が不変であることも assert。

### 統合/E2E
- `bench_a4 --hash` 1x/2x、`restoration_e2e` 全件。

### 性能
- `bench_a4 --runs 9 --stages --only classical-1x`、`--only classical-2x`。
- 交互 A/B 4 ラウンド + `/usr/bin/time -l`。

## 実装アプローチ

- まず現行の `whiten_paper_background` と `snap_near_white_paper` を変更せず参照実装としてコピーし、比較テストを RED でなく既存挙動の固定として用意。
- 候補を 1 つずつ（単一変数）適用し、その都度 hash 一致と A/B を確認して台帳へ記録:
  1. `whiten.pass` の 3 チャンネルループを明示的な r/g/b 変数 + 共通計算へ展開し、不要な `orig` 配列・`slot.iter_mut().zip` を除く。
  2. 分岐の順序と早期 continue を維持したまま、行ループ内で不変な定数（`white_point`, `low_edge`, `smoothing` 係数）を hoist。
  3. `snap.pass` で 4 画素独立処理の ILP 化（ビット一致を保てる形のみ）を試し、効果がなければ破棄。
- 融合は再試行しない（PBI-55 の不採用理由と同じ悪化リスク）。

## 見積もり

2 SP

## 技術的考慮事項

- 依存関係: なし。PBI-55 の融合不採用記録を必ず読むこと。
- ビット一致: `round().clamp()` の適用順、`smoothstep` の演算順、`rgb_luma` の `/255.0` の位置を変えない。FMA 縮約を避ける。
- 2x では `BilinearMap::sample2` の係数が入るため、1x で最適化しても 2x の結果が変わる変更は分離する。
- whiten/snap は `Restorer` の公開出力に直結するため、必ず 1x/2x の SHA-256 を確認する。

## 実装者向け注記

### 現状コードの確認（着手前）
```bash
sed -n '580,760p' crates/doc-restoration/src/paper.rs
sed -n '180,260p' crates/doc-restoration/src/restorer.rs
```

`whiten_paper_background` / `snap_near_white_paper` は 2x 時に `BilinearMap` を生成し、1x では直接 index する。`fullres.pass` とは別 PBI（PBI-58）なので混ぜない。

### 実装手順
1. 境界値画像の参照一致テストを追加（現行実装で GREEN）。
2. 候補 1 を実装し `to_bits` 比較と `bench_a4 --hash` を確認。
3. 交互 A/B で whiten.pass / snap.pass と全体 wall・instructions を比較。
4. 採用候補のみ残し、不採用候補は結果メモに数値付きで記録。
5. `docs/eval/` に計測結果を追記し台帳更新。

### 落とし穴
- `whiten_paper_background` は `protect` の閾値 `allow <= 0.001` で早期 return する。分岐を branchless 化すると演算順や `-0.0` の符号が変わる可能性があるため、早期 return を維持する。
- `snap` は `max_c - min_c` を u8 で計算してから f32 化している。途中で f32 化すると値は同じでも丸め前の比較順が変わる可能性があるため型を維持する。
- テストは実行時間を抑えるため小さな画像（例: 64x48）で境界値を網羅し、E2E は既存のままにする。

## Definition of Done

- [ ] BDD シナリオが単体・E2E テストで固定されている
- [ ] 1x/2x の SHA-256 が完全一致
- [ ] 採用/不採用の計測結果を結果メモ・台帳・CHANGELOG に記録
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci` がクリーン
