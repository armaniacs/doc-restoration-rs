# PBI: 水平スキャンの行 ILP と画素ループの除算除去

## ユーザーストーリー

CLI / GUI の利用者として、box blur と dilate の水平パスおよび点演算のレイテンシを下げたい。なぜなら PBI-46 で `box_blur.horiz`（約 10ms）と `dilate.horiz`（約 12ms）が上位を占め、水平 prefix sum / VHG prefix-suffix が行ごとの直列 FP 依存チェーンになっていたから。また `mask.seed` / `analysis.fullres.pass` / `whiten` / `snap` / `feather_blend` / `clamp_invented_chroma` の画素ループ内で `i % w` と `i / w` を毎回計算していた。

## BDD 受け入れシナリオ

```gherkin
Scenario: 4 行 ILP は逐次参照と bit 一致する
  Given 任意の f32 平面がある
  When box_blur_f32 と dilate_max_f32 を並列/逐次で実行する
  Then 全ての出力値が変更前の実装と bit 単位で一致する

Scenario: 除算・剰余の除去は出力を変えない
  Given bench_a4 の古典 1x/2x 入力がある
  When 復元を実行し --hash を取る
  Then 導入前の SHA-256 と完全一致する

Scenario: 単一スレッドでも高速化する
  Given threads=1 で bench_a4 を実行する
  When 変更前後を交互計測する
  Then 中央値が改善する
```

## 受け入れ基準

- [x] `box_blur_horizontal_impl` で 4 行の独立した prefix chain をインターリーブし、加算順序は行ごとに維持
- [x] VHG 水平パスで 4 行の suffix / prefix / combine をまとめて処理（比較順序は行ごとに維持）
- [x] 画素ループ内の除算・剰余を、行ループ + x ループ、または行ごとの係数事前計算へ置換
- [x] 既存の bit 一致テストと `bench_a4 --hash` が一致
- [x] 交互 A/B と命令数で効果を確認

## 見積もり

2 SP
