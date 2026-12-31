# PBI: RGB 展開と box blur の融合（analysis.blurred_rgb の 3 パス削減）

> 状態: **不採用（実測悪化により棄却）**。詳細は [結果メモ](2026-12-31-48-backlog-rgb-blur-fusion-results.md)

## ユーザーストーリー

保守担当者として、`analysis.blurred_rgb`（1x で 6.0ms、analysis の 26%）の不要な中間プレーン往復を削減したい。なぜなら、3 チャンネルの unpack が 3 回のフルプレーン確保・書き込み・読み込みを行った直後に再度 horizontal box blur が同じ平面を読み直しており、メモリトラフィック律速のパイプラインで純粋な無駄になっているから。

## 背景（PBI-46 実測）

- 1x の `analysis.total` 22.67ms のうち `analysis.blurred_rgb` が 6.01ms で最大。現行 `blurred_rgb_planes` は
  1) R/G/B をそれぞれ `Vec<f32>` に unpack（3 パス）
  2) `box_blur_f32` x 3（各 horizontal + vertical、計 6 パス）
  の計 9 フルパス
- unpack の直後に horizontal blur が同じ平面を先頭から読み直すため、融合すれば 3 パス（約 26MB の読み書き）をなくせる見込み
- 相対 RICE: R=5, I=2, C=0.95, E=1.0 → **9.5**

## ビジネス価値

- 1x / 2x の両方（`analysis.blurred_rgb` は 1x 6.0ms / 2x 1.74ms）の wall 短縮
- 出力 bit 一致を単体テストで恒久的に固定する

## BDD受け入れシナリオ

```gherkin
Scenario: 融合実装は従来の unpack + box_blur とビット一致する
  Given 256 行を超える決定論的 RGB 画像がある
  When 半径 1, 2, 5 で blurred_rgb_planes を呼ぶ
  Then 各チャンネルの f32 出力は unpack して box_blur_f32 した参照実装と to_bits で完全一致する

Scenario: 復元出力は融合前後で完全一致する
  Given 古典 1x / 2x の合成 A4 ページがある
  When bench_a4 --hash で出力 SHA-256 を取る
  Then PBI-46/PBI-47 で記録した基準ハッシュと完全一致する
```

## 受け入れ基準

- [ ] `blurred_rgb_planes` が unpack 中間プレーンなしで直接 RGB から horizontal blur を計算し、vertical blur を共有ヘルパーに切り出す
- [ ] 単体テストで半径・バンド境界を含む bit 一致を固定
- [ ] `bench_a4 --hash` の 1x / 2x ハッシュが基準と完全一致
- [ ] `analysis.blurred_rgb` の短縮を `bench_a4 --stages` で確認（負荷状況と併記）
- [ ] 全検証コマンドがクリーン

## テスト戦略

### 単体テスト
- `classical::tests::blurred_rgb_planes_fused_matches_unpack_and_box_blur_bits`（257x300、r=1/2/5、f32::to_bits 完全一致）

### E2Eテスト
- `bench_a4 --hash` の 1x / 2x / threads=1 パリティ
- 既存の bit 一致・復元テスト全体

## 実装アプローチ

- `box_blur_f32` の vertical パスを `box_blur_vertical_f32` に抽出
- `blurred_rgb_planes`（radius > 0）はチャンネルごとに `map_row_bands` 内で raw RGB から直接 prefix sum を計算して horizontal 平面を作り、vertical は共有ヘルパーを呼ぶ
- prefix の加算順・`inv_width` 計算・`(prefix[hi]-prefix[lo])*inv_width[x]` の式を従来と同一に保つことで bit 一致を保証
- 半径 0 は従来の no-op 経路を維持

## 見積もり

1 SP

## Definition of Done

- [ ] BDD シナリオを単体テスト・ハッシュ確認で網羅
- [ ] 実測値と結果メモを記録し台帳更新・アーカイブ
