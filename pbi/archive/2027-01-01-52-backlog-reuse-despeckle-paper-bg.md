# PBI: despeckle と classical の紙地背景推定の重複削減（変化なし時に再利用）

## ユーザーストーリー

GUI プレビュー利用者・CLI バッチ利用者として、古典 1x/2x 復元のレイテンシをさらに下げたい。なぜなら、PBI-46 の実測で 1 回の復元の中で半径 12 の紙地背景推定が despeckle と classical の両方で独立に実行され（despeckle.bg12 4.84ms + classical.bg_estimate 4.59ms）、despeckle が画像を変更しないケースでは完全に同じ計算を二重にしているから。

## 背景（実測）

- PBI-46 の 1x ステージ内訳（合計 90.9ms）: `restorer.despeckle` 9.35ms のうち `despeckle.bg12` 4.84ms、`classical.total` 9.95ms のうち `classical.bg_estimate` 4.59ms
- さらに `planes.luma_halftone` 14.83ms のうち `planes.luma` 0.74ms は、despeckle が同じ入力から計算した lumas と同一（despeckle が画像を変更しない場合）
- despeckle は小さな孤立スペックが 0 件なら `small.is_empty()` で `img.clone()` を返すため、入力画像と出力画像は画素完全に同一になる
- 相対 RICE: R=5, I=3, C=0.95, E=1.0 → **14.25**

## ビジネス価値

- スペックなしのページで 1x あたり約 5ms（約 6%）、2x で約 1.5ms を削減できる見込み
- 出力は完全に bit 一致（同じ入力・同じ式・同じ順序）
- despeckle がスペックを除去した場合は再利用せず、従来どおり post-despeckle 画像から再計算する（安全側）

## BDD受け入れシナリオ

```gherkin
Scenario: 画像が変化しない despeckle は計算済みプレーンを返す
  Given 孤立スペックのない合成ページがある
  When despeckle_isolated_paper_specks_with_planes を実行する
  Then 画像は入力と完全一致し、半径 12 の紙地背景プレーンと輝度プレーンが Some で返る

Scenario: スペックを除去した despeckle は再利用用プレーンを返さない
  Given 孤立スペックを含む合成ページがある
  When despeckle_isolated_paper_specks_with_planes を実行する
  Then スペックは除去され、再利用用プレーンは None である

Scenario: 背景が再利用されても出力は完全一致する
  Given 標準プリセットの古典 1x/2x がある
  When bench_a4 --hash で出力 SHA-256 を取る
  Then 変更前の基準ハッシュと完全に一致する

Scenario: 半径の異なるプリセットでは再利用しない
  Given ClassicalPreset::Crisp（blur_radius 14）がある
  When 古典 1x を復元する
  Then 半径 12 の再利用背景は使わず、自前で半径 14 の背景を推定して出力が従来と一致する
```

## 受け入れ基準

- [x] `despeckle_isolated_paper_specks_with_planes` が、画像未変更時のみ lumas と半径 12 の paper_bg を返す（既存の `despeckle_isolated_paper_specks` は薄いラッパで互換維持）
- [x] `restore_classical_1x` / `restore_classical_2x` が任意の事前計算背景を受け取れる
- [x] `restorer.rs` は `cfg.blur_radius == 12` かつ despeckle 未変更時のみ再利用する
- [x] 単体テストで未変更時 Some / 変更時 None を固定し、`bench_a4 --hash` の 1x/2x/threads=1 が完全一致
- [x] 交互 A/B で wall の改善を実測し結果メモに記録
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci` がクリーン

## テスト戦略（t_wadaスタイル）

### 単体テスト
- `classical::tests::despeckle_returns_unchanged_planes_only_when_image_is_unchanged`
- 既存 `despeckle_removes_isolated_margin_specks_and_preserves_text_and_punctuation` 等を維持

### E2E/統合テスト
- `bench_a4 --hash` の 1x / 2x / threads=1 の SHA-256 一致
- 既存の bit 一致 E2E テスト群

## 実装アプローチ

1. `classical.rs` に `DespecklePlanes { lumas, paper_bg12 }` と `DespeckleResult { image, unchanged_planes: Option<DespecklePlanes> }` を追加
2. `despeckle_isolated_paper_specks_with_planes` を実装し、`small.is_empty()` の早期リターンで計算済みプレーンを返す
3. `restore_classical_1x` / `restore_classical_2x` に `precomputed_bg: Option<&[f32]>` を追加
4. `mask.rs` の `luma_and_halftone_planes` を `compute_luma_plane` + `halftone_guard_planes` に分解し、restorer は再利用 lumas があればそれを使う
5. `restorer.rs` で despeckle の戻り値を分解し、再利用可能なプレーンを後段へ渡す

## 見積もり

1 SP

## 技術的考慮事項

- 再利用条件は「despeckle が画像を変更しなかった」かつ「下流が同じ半径 12 の 1x グリッド背景を要求する」こと。2x 経路の `bg_1x` も 1x グリッド・半径 `cfg.blur_radius` なので同じ条件で再利用できる
- 再利用しない場合の実装・数値は一切変えない（bit 一致）

## Definition of Done

- [x] BDD シナリオをテストで固定
- [x] 実測値と結果メモを記録し、台帳更新・アーカイブ
