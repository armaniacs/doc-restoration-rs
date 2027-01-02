# PBI: 4 行 ILP と並列コンビネータの定型重複整理

## ユーザーストーリー

保守担当者として、水平 box blur / VHG の 4 行 ILP 定型と `parallel.rs` の並列コンビネータ群の重複を整理し、バンド規則や端数処理の変更時に更新漏れが起きにくい状態にしたい。なぜなら Checking Team レビューで、`map_row_bands2/3` と `for_row_bands_fixed/fixed2` のスライス分割・`y0` 計算・assert がコピーで増え、4 行 ILP も `4` / `G` のマジックナンバーと端数ループが 2 箇所に重複していると指摘されたから。

## 背景

- PBI-54 / PBI-55 で `map_row_bands3`、`for_row_bands_fixed2` を追加し、`box_blur_horizontal_impl` と `dilate_max_f32_vhg` の水平パスに 4 行 ILP を実装した。
- `parallel.rs` のテスト（2027-01-02 追加分）で並列/逐次一致は固定されたが、実装は関数ごとに同型コードが並ぶ。
- 挙動・出力ビット・性能を変えずに整理する純粋なリファクタ PBI。1 SP で独立完了できる。

## ビジネス価値

- バンド境界（64 / 256 行）の規則変更時に 1 箇所の修正で済み、bit 一致破りの混入リスクを下げる。
- 4 行 ILP の端数処理とテストの対応が読み取りやすくなり、PBI-60（8 行 ILP スパイク）や今後の SIMD 試作の土台になる。
- 出力・性能を変えないことをテストと計測で保証する。

## BDD受け入れシナリオ

```gherkin
Scenario: 並列コンビネータの整理後も逐次と並列の出力が一致する
  Given 3 プレーンまたは 2 プレーンのテストデータがある
  When 整理後の map_row_bands3 / for_row_bands_fixed2 を RowParallelGuard 有効/無効で実行する
  Then 両者の全要素が一致し、既存の長さ不一致 panic テストも通る

Scenario: 4 行 ILP の定数共有後も出力が bit 一致する
  Given 幅・高さ・半径の境界ケースを含むテスト平面がある
  When box blur 水平パスと VHG 水平パスを実行する
  Then 全画素が整理前の to_bits() と一致し、端数行の処理も同じである

Scenario: リファクタは性能を悪化させない
  Given 同一環境の before/after バイナリがある
  When bench_a4 の交互 A/B と /usr/bin/time -l を実行する
  Then wall と instructions retired が劣化しない
```

## 受け入れ基準

- [ ] `parallel.rs` の `map_row_bands2` / `map_row_bands3` と `for_row_bands_fixed` / `for_row_bands_fixed2` の共通部分を、マクロまたは内部ヘルパ（バンド分割・長さ assert・`y0` 計算）へ寄せる。公開 `pub(crate)` シグネチャは維持
- [ ] `box_blur_horizontal_impl` と `dilate_max_f32_vhg` の 4 行グループ定数を共有定数（例: `const ROW_ILP: usize = 4;`）にし、端数フォールバックの対応をコメントで明示（または共通ヘルパ化は性能計測の上で判断）
- [ ] 既存の `map_row_bands3_parallel_matches_sequential_across_bands`、`for_row_bands_fixed2_parallel_matches_sequential_on_fixed_grid`、長さ不一致 `#[should_panic]` テストがすべて通る
- [ ] `box_blur_horizontal_f32_handles_edges_narrow_widths_and_degenerate_inputs`、`dilate_max_f32_matches_brute_force_on_boundary_shapes` など既存 bit 一致テストが通る
- [ ] `bench_a4 --hash` の 1x/2x SHA-256 が一致し、交互 A/B・instructions で回帰がない
- [ ] `cargo fmt` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` / `make ci` がクリーン

## テスト戦略（t_wadaスタイル）

### 単体テスト
- `parallel.rs` の既存 4 テスト（並列一致 2 + 長さ不一致 panic 2）を回帰として維持。
- リファクタで追加した共通ヘルパに新規分岐が生じる場合のみ、境界ケース（1 バンド、端数バンド、3 プレーン長一致）を追加。
- `classical.rs` の bit 一致・境界テストをそのまま実行。

### E2E
- `bench_a4 --hash` 1x/2x、`restoration_e2e` 全件。

### 性能
- `bench_a4 --runs 9 --only classical-1x` 交互 4 ラウンド + `/usr/bin/time -l`（threads=1、--runs 2）。
- リファクタでクロージャ追加によるインライン化阻害がないか `--stages` で `box_blur.horiz` / `dilate.horiz` を確認。

## 実装アプローチ

- **Red-Green-Refactor の Refactor ステップ**として実施。先に既存テストと hash を green に保つ。
- `parallel.rs` は 2 出力/3 出力の zip をマクロ化するのが最小変更。マクロ内で `assert!` の長さ・stride 検査を共通化し、`for_row_bands_fixed*` の逐次フォールバックも同様。
- 4 行 ILP は挙動を変えない範囲で定数共有・コメント整理を優先。共通ヘルパ化は関数呼び出し・borrow の影響で性能が落ちる可能性があるため、計測してから判断する。

## 見積もり

1 SP

## 技術的考慮事項

- 依存関係: なし。
- 出力ビット・並列決定性の契約を壊さない（`parallel.rs` 冒頭の説明を維持）。
- マクロ化で panic メッセージや `#[should_panic]` の期待文字列が変わらないようテストと整合させる。
- 計測は同一環境の交互 A/B を必須にする。

## 実装者向け注記

### 現状コードの確認（着手前）
```bash
sed -n '60,340p' crates/doc-restoration/src/parallel.rs
grep -n "map_row_bands2\|map_row_bands3\|for_row_bands_fixed" crates/doc-restoration/src/*.rs
grep -n "4 \* (width + 1)\|const G: usize = 4" crates/doc-restoration/src/classical.rs
```

`parallel.rs` には既に並列/逐次一致と長さ不一致の単体テストがある（`map_row_bands3_parallel_matches_sequential_across_bands` 等）。`box_blur_horizontal_impl` は `prefixes = vec![0.0; 4 * (width + 1)]` と `y_off + 4 <= rows`、`dilate_max_f32_vhg` は `const G: usize = 4` を使う。

### 実装手順
1. ベースラインの `cargo test` と `bench_a4 --hash`、instructions を取得。
2. `parallel.rs` の共通マクロ/ヘルパへ寄せる（シグネチャ・assert メッセージ・`y0` 規則は不変）。
3. 4 行 ILP の `ROW_ILP` 定数共有と端数処理コメント整理（挙動変更なし）。
4. テスト・hash・交互 A/B を確認。性能悪化があればヘルパ化部分を戻す。
5. 結果メモに計測値と変更内容を記録。

### 落とし穴
- `map_row_bands2` は既存呼び出し元（`paper.rs`）で長さ不一致の debug_assert のまま。ここを `assert!` 化すると release 時のみ panic 挙動が変わるため、意図を確認して統一する。
- マクロ内で `$out_a.par_chunks_mut(...)` の型推論が効かなくなる場合は trait bound を明示する。
- `for_row_bands_fixed*` は逐次モードでも固定バンド格子を歩く契約。マクロ化で `div_ceil` の端数処理を変えない。

## Definition of Done

- [ ] BDD シナリオがテスト・計測で固定されている
- [ ] 出力 SHA-256 と命令数に回帰なし
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci` がクリーン
- [ ] 結果メモと台帳を更新
