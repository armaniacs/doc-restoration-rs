# PBI: ステージ内訳の恒久計測と analysis/classical 内訳の分解

## ユーザーストーリー

保守担当者として、古典パイプラインの各ステージ所要時間を再ビルド不要・恒久的なハーネスで計測したい。なぜなら、残存ボトルネック（analysis rest 約 12ms、classical 本体 約 10ms）の内訳が不透明なままでは、次の最適化を勘で選ぶことになり、効果のない実装や退行を招くから。

## 背景

- 関連: [PBI-45 なぜなぜ分析 30x3 ラウンド 2](2026-12-29-45-backlog-why-why-analysis-30x3-round2.md)
- 次ラウンド RICE 評価（相対 RICE: R=影響範囲 1-5, I=1-3, C=0-1, E=SP）:
  - 本 PBI: R=5, I=3, C=1.0, E=0.5 → **30.0（順位 1、他候補を解禁する依存）**
  - BilinearMap 再利用 + ht_core bool 直接演算: 8.0
  - dilate r4-r7 閾値最適化 + 明示 SIMD 水平 max 試作: 3.0
  - scratch pool 安全設計評価: 1.0
- 現状 `bench_a4` は wall 時間と min/median/max のみを JSON 出力する。`analysis rest` と `classical` 本体は計時プローブを一時挿入したスナップショットでしか測れず、コミット前削除の運用だったため恒久化されていない
- ベースライン（2026-12-31 実測、負荷平均 ~15-19 の高負荷環境のため参考値）: 1x 中央値 91.3〜111.6ms（最小 89.6ms）、2x 61.3ms、threads=1 1x 296.8ms、ピーク RSS 163.8MB

## ビジネス価値

- 次ラウンド以降の最適化判断を、実測されたステージ内訳に基づいて行えるようにする
- feature ゲート（既定 OFF）なので本番性能・バイナリサイズへの影響はゼロ、既定ビルドは純 Rust のまま
- JSON 出力で差分比較・結果メモへの転記が再現可能になる

## BDD受け入れシナリオ

```gherkin
Scenario: profile feature 有効時のみステージ計測が記録される
  Given "profile" feature を有効にしてビルドする
  When 古典 1x の restore_image を実行して take() する
  Then analysis・classical・mask・halftone などの名前付きステージ記録が得られる
  And take() の2回目は空である

Scenario: 既定ビルドでは計測コードがコンパイルされない
  Given 既定 feature でビルドする
  When bench_a4 --stages を --features profile なしで実行する
  Then 明確なエラーで profile feature が必要であることを案内する

Scenario: analysis と classical の内訳が bench_a4 の JSON に出力される
  Given "profile" feature を有効にして bench_a4 をビルドする
  When bench_a4 --only classical-1x --runs 5 --stages を実行する
  Then 出力 JSON に stages_ms オブジェクトが含まれる
  And analysis.* と classical.* のサブステージが含まれる

Scenario: 計測は出力と決定性を変えない
  Given profile feature の有無に関わらず
  When 同じ入力で 1x/2x を復元する
  Then 出力画素は完全に一致し、既存の bit 一致テストがパスする
```

## 受け入れ基準

- [x] `profile` feature 有効時、restorer の主要ステージ（despeckle / planes / halftone / mask / classical / analysis / whiten / blend / snap）と、analysis・classical の内部サブステージが記録される
- [x] `bench_a4 --stages` がステージ別中央値（ms）を JSON に出力する。profile feature なしの場合は分かりやすいエラーを返す
- [x] 既定ビルド（feature なし）に計測コードの実行時オーバーヘッドがない
- [x] `analysis rest` と `classical` 本体の支配的な内訳を結果メモに記録する
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`cargo test --features profile`、`make ci` がすべてクリーン
- [x] `bench_a4` の既定出力と比較して profile feature 有効時の中央値悪化が 2% 未満であることを確認する

## テスト戦略（t_wadaスタイル）

### E2Eテスト
- 既存 `row_parallel_output_is_bit_identical_to_sequential` と `batch_with_row_parallel_matches_single_threaded_bit_for_bit` を回帰として使う（profile feature 有効時にも実行）
- `bench_a4 --features profile --stages` の実行結果を手動検証し、結果メモに JSON を記録

### 統合テスト
- profile feature 有効時の `scope`/`take` の記録・ドレインを単体テストで固定
- ステージ名が単純化されず、analysis/classical のサブステージが欠落しないことを bench 出力で確認

### 単体テスト
- `profile::tests::scope_records_named_durations_and_take_drains`
- `bench_a4` の引数パースは既存のまま（`--stages` のみ追加）

## 実装アプローチ

- `profile` Cargo feature（既定 OFF）を追加し、thread-local に `StageRecord { name, elapsed }` を記録する `crate::profile` モジュールを追加
- `profile_scope!("name", expr)` マクロで式の実行時間を計測。feature 無効時は `$expr` のみに展開されゼロコスト
- 低レベル関数内は集約名（`dilate.horiz` / `dilate.vert` / `box_blur.horiz` / `box_blur.vert`）で水平・垂直パスの寄与を分離する
- `bench_a4` に `--stages` を追加し、run ごとに `profile::take()` をステージ名で合算、複数 run の中央値を `stages_ms` として JSON 出力
- criterion は追加せず、既存の固定入力 `bench_a4` を拡張する（依存追加・ビルド時間増を避け、同一ハーネスで wall と内訳を比較可能にする）

## 見積もり

1 SP

## 技術的考慮事項

- 純 Rust 維持、依存クレート追加なし
- ステージ計測はメインスレッド上の関数境界のみ。rayon バンド内部は計測しない
- 記録名は静的 `&'static str` とし、実行時の文字列確保を避ける
- 計測用 feature は公開 API に `doc_restoration::profile` を追加するが、feature 有効時のみ露出する

## Definition of Done

- [x] 全 BDD シナリオがテスト・手動検証で確認されている
- [x] 実測値と内訳が結果メモ（`2026-12-31-46-backlog-permanent-stage-profiling-results.md`）に記録されている
- [x] `cargo fmt` / `clippy -D warnings` / `cargo test --workspace` / `cargo test --features profile` / `make ci` がクリーン
- [x] 台帳（`pbi/README.md`）の状態更新とアーカイブ
