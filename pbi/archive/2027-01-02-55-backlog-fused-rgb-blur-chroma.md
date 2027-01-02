# PBI: RGB blur 垂直パスと chroma 点演算の融合

## ユーザーストーリー

紙面保護解析を使う利用者として、`analysis` ステージのレイテンシとピークメモリを下げたい。なぜなら `blurred_rgb_planes` は R/G/B の 3 フル解像度プレーンを生成し、直後の `chroma_pointwise` がそれらを読み直して 2 プレーンを書いており、1240x1754 で約 6ms と 26MB の中間プレーンが無駄になっていたから。さらに二重ガードの `ht_halo` 用に全解像度の二値 f32 プレーンを経由していた。

## BDD 受け入れシナリオ

```gherkin
Scenario: 融合した blur + chroma は分離実装と bit 一致する
  Given 乱数 RGB 画像がある
  When blurred_rgb_chroma_planes を実行する
  Then chroma と p_color の全画素が blurred_rgb_planes + 点演算の結果と bit 単位で一致する

Scenario: 古典パイプラインの出力は変わらない
  Given bench_a4 の古典 1x/2x 入力がある
  When --hash を取る
  Then 導入前の SHA-256 と完全一致する

Scenario: 融合は分離実装より速い
  Given 同一環境で変更前後バイナリがある
  When 交互に bench_a4 を実行する
  Then 中央値が改善する
```

## 受け入れ基準

- [x] 3 チャンネルの箱 blur の垂直 sliding window を、既存の固定 256 行バンド境界のまま融合し、`chroma` と `p_color` を直接出力する
- [x] 3 チャンネルの unpack を 1 パス（`map_row_bands3`）に統合
- [x] `halftone_guard` の二値性を利用し、`ht_core` f32 プレーン生成を廃止。`ht_halo` はビットセット dilate + 二値 u8 box blur で計算
- [x] `blurred_rgb_chroma_planes_matches_separate_stages_bits` を追加
- [x] 交互 A/B で wall 改善（約 -5%）、peak RSS 約 -26MB を確認

## 見積もり

2 SP
