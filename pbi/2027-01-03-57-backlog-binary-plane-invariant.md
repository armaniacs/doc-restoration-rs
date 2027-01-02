# PBI: 二値プレーン不変条件の実行時検証と契約の明文化

## ユーザーストーリー

保守担当者として、二値プレーン（`{0,1}`）を受け取る内部 API に非二値の u8 プレーンを誤って渡した時に、黙って結果が変わるのではなく開発・テスト時に即気付きたい。なぜなら Checking Team レビューで、`dilate_binary_u8` は非ゼロを 1 に潰すため、将来 `u8` 濃度プレーンなどを渡すと f32 max と意味が変わり静かに出力が壊れると指摘されたから。

## 背景

- 2027-01-02 ラウンドで `halftone.guard_dilate`、`specks.dilate_r10`、`mask.dilate_core` / `mask.dilate_feather`、`ht_halo` を二値ビットセット dilate に切り替えた。
- `dilate_binary_u8(&[u8])`、`filter_isolated_binary_specks(&[u8])`、`box_blur_binary_u8_f32(&[u8])` は入力を「0/1」と文書で仮定するだけで、型・実行時検証のどちらでも強制していない。
- 現行呼び出し元はすべて `{0,1}` を守っているが、将来の変更で壊れやすい。既存の debug_assert 文化（`parallel.rs` の長さ検査など）に合わせた低コストな防御が必要。

## ビジネス価値

- 静かな画質劣化（データ破損）をテスト時の panic として早期検出できる。
- 既存のアルゴリズム・出力ビット一致・性能を変えずに契約を明示できる。
- 1 SP で完了し、二値最適化を使うすべての呼び出しに効く。

## BDD受け入れシナリオ

```gherkin
Scenario: 正しい二値入力は従来どおり動作する
  Given 0 と 1 だけからなる u8 プレーンがある
  When dilate_binary_u8 / filter_isolated_binary_specks / box_blur_binary_u8_f32 を実行する
  Then 実行時検証を通過し、従来と bit 一致する出力を返す

Scenario: 非二値入力をデバッグビルドで即座に検出する
  Given 値 2 を含む u8 プレーンがある
  When dilate_binary_u8 または filter_isolated_binary_specks に渡す
  Then debug_assertions 有効のテストでは panic し、契約違反の入力値と場所が分かる

Scenario: リリースビルドの性能と出力を変えない
  Given bench_a4 の古典 1x/2x 入力がある
  When release ビルドで実行し --hash を取る
  Then 出力 SHA-256 と命令数が導入前と同等以上に保たれる
```

## 受け入れ基準

- [ ] `dilate_binary_u8`、`filter_isolated_binary_specks`、`box_blur_binary_u8_f32` の先頭に `debug_assert!(全要素 <= 1)` 相当の検証を追加（ホットパスだが release では消える）
- [ ] 違反時に「二値プレーン {0,1} が必要」「どの関数か」が分かる assertion message を付ける
- [ ] `#[should_panic]` または `#[cfg(debug_assertions)]` 付き単体テストを追加（値 2 を含む入力を渡す）
- [ ] 既存のビット一致テスト（`dilate_binary_u8_matches_f32_max_and_threading` 等）がすべてパスする
- [ ] release ビルドの命令数と wall に回帰がない（`/usr/bin/time -l` と交互 A/B で確認）
- [ ] 関数 doc コメントに「入力は `{0,1}` 必須、非ゼロをビットとして扱う」契約を明記
- [ ] 型安全な newtype（`BinaryPlane`）を導入するかは実測・変更範囲を見て判断し、見送る場合は理由を結果メモに記録

## テスト戦略（t_wadaスタイル）

### 単体テスト
- `classical::tests`: 正しい二値入力で各関数が動くこと、値 2 を含む入力で debug ビルド panic すること（`#[should_panic(expected = "binary")]` など）。
- 既存の全画素 bit 一致テストを回帰として維持。

### 統合/E2E
- `bench_a4 --hash` の 1x/2x 一致（変更なし）。
- release ビルドで `/usr/bin/time -l` の instructions retired が増えないこと（debug_assert は消えるため同等）。

## 実装アプローチ

- **Outside-In**: まず非二値入力で panic するテストを書き RED を確認 -> 検証を追加して GREEN。
- 検証は共通 helper `fn debug_assert_binary(plane: &[u8], what: &str)` として `#[cfg(debug_assertions)]` 内で実装し、`iter().all(|&v| v <= 1)` を debug ビルドのみで実行する。
- 必要なら `cfg!(debug_assertions)` でリリースでは完全に除去されることを `cargo build --release` の命令数で確認。
- newtype 化は呼び出し境界が多いため、まず検証と文書化で契約を固定する。

## 見積もり

1 SP

## 技術的考慮事項

- 依存関係: なし。
- 性能: debug_assert は release で消える。debug ビルドのテスト実行時間が大きく増えないよう、既存の巨大テスト（65536 画素以上）でも走査は単純比較なので許容範囲。
- テストは `cargo test`（debug_assertions 有効）で実行される前提。`cargo test --release` では panic テストが通らないため `#[cfg(debug_assertions)]` でテスト自体をガードする。

## 実装者向け注記

### 現状コードの確認（着手前）
```bash
grep -rn "dilate_binary_u8\|filter_isolated_binary_specks\|box_blur_binary_u8_f32" crates/doc-restoration/src
```

呼び出し元はすべて 0/1 を書いていることを確認済み（`mask.seed` は u8 0/1、`label_components` の major_mask は 0/1、guard は bool から変換）。既存テスト `dilate_binary_u8_parallel_gate_and_vertical_bands_are_bit_exact` は二値ランダム入力で通る。

### 実装手順
1. `dilate_binary_u8` 用の数値 2 混入テストを追加し panic しない現状を RED として確認（`#[should_panic]` が失敗）。
2. 共通検証 helper を追加し、3 関数の入口で呼ぶ。
3. テストが GREEN、既存の bit 一致テストが GREEN であることを確認。
4. release ビルドで `bench_a4 --runs 2 --threads 1` の instructions を前後比較する。

### 落とし穴
- `filter_isolated_binary_specks` は `max_area == 0` や空次元で早期 return するため、検証は早期 return より前か後かを明確にする（不正入力を検出したいなら早期 return 前、ただし空スライスは検証を通過）。
- `box_blur_binary_u8_f32` は `radius == 0` で早期 return する。検証を入口に置くか、分岐ごとに置くかを統一する。
- テストを追加しても通常の `cargo test --release` で `#[should_panic]` が落ちないよう `cfg(debug_assertions)` を忘れない。

## Definition of Done

- [ ] BDD シナリオが単体・E2E テストで固定されている
- [ ] release ビルドの性能回帰がないことを記録
- [ ] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test -p doc-restoration --features profile`、`make ci` がクリーン
- [ ] 結果メモに変更点・計測・newtype 判断を記録
