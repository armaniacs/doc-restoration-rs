# PBI: 複数フィクスチャの golden SHA-256 パリティ回帰テスト

## ユーザーストーリー

保守担当者として、古典 1x/2x 復元の出力が意図せず変わったことを CI で即検出したい。なぜなら Checking Team レビューで「bit 一致の根拠が合成 A4 1 枚の手動 `--hash` と eval 記録に依存し、主要公開経路の golden テストがない」と指摘されたから。

## 背景

- 2027-01-02 ラウンドで 1x/2x/800x600 の SHA-256 一致を `docs/eval/` に記録したが、自動テストではない。
- 既存 E2E は「並列 vs 逐次」の一致を検証するが、変更前後で出力が変わらないことは手動確認に依存している。
- 公開 API 経由（`Restorer::restore_image`）で、固定生成の決定論的フィクスチャに対する golden SHA-256 を固定すれば、将来の最適化が silently 出力を変えた時に CI で検出できる。

## ビジネス価値

- bit 一致契約を人の注意力ではなく CI で強制できる。
- 変更が意図的（出力仕様変更）な場合は golden の更新理由を明示させる運用になる。
- 1 SP で導入でき、既存の手動検証を自動化に置き換えられる。

## BDD受け入れシナリオ

```gherkin
Scenario: 古典 1x の golden 出力が安定している
  Given 決定論的に生成した複数サイズのテスト文書画像がある
  When 公開 API で Classical 1x（TextPrioritized + WhitenPaper）を実行する
  Then 出力 RGB の SHA-256 が記録済み golden 値と一致する

Scenario: 古典 2x と並列/逐次で同じ golden 出力になる
  Given 同じテスト文書画像がある
  When Classical 2x を threads=0 と threads=1 で実行する
  Then それぞれの出力 SHA-256 が記録済み golden 値と一致し、両者は互いに一致する

Scenario: golden の不一致がテスト失敗として現れる
  Given golden 値が 1 文字改変されたテストフィクスチャ表がある
  When 回帰テストを実行する
  Then テストは非ゼロで失敗し、不一致のサイズと期待値/実測値を表示する
```

## 受け入れ基準

- [x] `crates/doc-restoration/tests/` に固定フィクスチャ生成と SHA-256 golden 比較の統合テストを追加（少なくとも 1x と 2x、2 サイズ以上、320x300 など既存 E2E と重複しない小サイズを含む）
- [x] threads=0 と threads=1 の両方で golden 一致を検証する
- [x] 不一致時にフィクスチャ名・期待 SHA-256・実測 SHA-256 を assertion message に含める
- [x] golden の初回値は 2027-01-02 ラウンドの変更後実装で取得し、導入前実装でも同じ値になることを記録する
- [x] テスト実行時間が過度に増えない（doc-restoration パッケージの dev opt-level=2 で数秒以内）
- [x] `cargo fmt` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` がクリーン
- [x] フィクスチャ仕様と golden 更新手順をテストファイル冒頭または結果メモに記載

## テスト戦略（t_wadaスタイル）

### 統合テスト（主）
- 固定の線画/テキスト/網掛け/カラーパッチを含む決定論的画像をメモリ上で生成し、`Restorer::restore_image` の結果を SHA-256 化する。
- 1x は `ClassicalConfig::default()` + `RegionPolicy::TextPrioritized(TextRegionConfig::default())` + `BackgroundPolicy::WhitenPaper`、2x も同様に固定設定で実行。
- 2 サイズ以上（例: 160x120 と 320x300）を回し、1x/2x・threads=0/1 の 4 系統以上を固定する。

### 単体テスト
- golden 不一致時のメッセージ生成ヘルパー（任意）。

### E2E
- 既存の CLI E2E は回帰として維持し、更新が不要であることを確認する。

## 実装アプローチ

- **Outside-In**: まず golden テストを追加して現行実装で green を確認し、意図的な 1 画素変更（一時的）で red になることを確認してから元に戻す（負の証明）。
- **Red-Green-Refactor**: テスト追加 -> 実装なしで通ることを確認（現行出力が正）-> helper 抽出で読みやすくする。
- フィクスチャ生成は `image::RgbImage` を決定的な算術パターンで描く（乱数は固定 seed の xorshift など環境非依存）。
- SHA-256 は `sha2` 依存（既存 dev/依存? 本体 dependency にある）を使う。

## 見積もり

1 SP

## 技術的考慮事項

- 依存関係: なし（`sha2` は既存依存）。
- 実行環境差: CSR/色変換・スレッド数に依存しないよう threads=1/0 の両方を固定値として持つ。CPU アーキテクチャ差で f32 演算結果が変わらない前提は現行の bit 一致テストと同様だが、CI が既存 E2E を通過している環境に限定する。
- golden は「出力仕様の変更」時のみ意図的に更新し、PR に理由と差分を記載する。
- 大きな画像でテスト時間を増やさない。既存 `restoration_e2e` の 320x300 と役割を分け、golden は 1x/2x の最終出力契約に絞る。

## 実装者向け注記

### 現状コードの確認（着手前）
```bash
grep -rn "row_parallel_output_is_bit_identical_to_sequential\|output_sha256\|Sha256" crates/doc-restoration/
sed -n '1,180p' crates/doc-restoration/tests/restoration_e2e.rs
```

既存 `restoration_e2e.rs` に並列/逐次一致テストがあるが、事前記録した SHA-256 との比較はない。重複を避け、golden 専用のテストファイルを追加すること。

### 実装手順
1. 固定フィクスチャ生成関数と SHA-256 hex 化 helper を統合テストに書く。
2. 2 サイズ x 1x/2x の出力 SHA を現行実装で取得して golden 表に固定（変更前実装の `bench_a4` と同等であることを `docs/eval/` の既知値で確認）。
3. threads=0/1 の一致を assert する。
4. golden を故意に 1 文字変えて失敗することを確認し、元に戻す（負の証明）。
5. `docs/eval/2027-01-02-classical-perf-round3.md` へテスト追加の参照を追記する。

### 落とし穴
- `RgbImage::new` の未初期化領域を作らないこと（全画素を決定的に埋める）。
- `GrayImage` のデフォルト mask を誤用せず、必ず `TextPrioritized` の実算出経路を通す。
- CPU 差で出る可能性を避けるため、テスト画像は極端な非正規化値や NaN を生む演算を含めない。

## Definition of Done

- [x] BDD シナリオが統合テストとして実装されパスする
- [x] 負の証明（golden 改変で失敗）を確認済み
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`make ci` がクリーン
- [x] 結果メモに実行時間と golden 値、更新手順を記録

## 結果

- 実装: `crates/doc-restoration/tests/parity_golden.rs`（新規、フィクスチャ 2 サイズ x 1x/2x x threads=0/1）
- 結果メモ: [2027-01-03-56-backlog-golden-parity-matrix-results.md](archive/2027-01-03-56-backlog-golden-parity-matrix-results.md)
- golden 初回値は PR #43 マージ後 main `79b1753` で取得し、変更前実装 `202b1be` でも同一値であることを一時 worktree で確認した。
- 負の証明: golden 1 文字改変でテストが FAILED になり、fixture 名・サイズ・期待値・実測値が表示されることを確認して元に戻した。
- 注意: `docs/eval/2027-01-02-classical-perf-round3.md` への参照追記は所有ファイル外のため coordinator が同期する。
