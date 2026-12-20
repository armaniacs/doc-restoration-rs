# PBI-23 結果メモ: 軽量モデルの学習・ONNX 変換・tract ゲート

## 結論
- **go/no-go: 品質ゲートは未達のため no-go（現状のまま PBI-25 へ渡さない）。** tract 互換と速度のゲートは通過した。CER と保護指標は改善したが、ハルシネーションの代理指標が identity より悪化している。
- 次の手: 認識器由来の補助損失とストローク損失（PBI-30）、モデル容量の引き上げ（速度の余裕を使う）、学習ステップの延長。PBI-24 では、この結果と失敗の知見をそのまま記録する。
- 以下はすべて単一 seed・単一実行の予備評価で、val の各ファミリ 20 ページ。信頼区間は無く、差の有意性は未検証。

## 実装したもの
- `docres/model.py`（depthwise-separable U-Net、80,819 パラメータ）、`train.py`、`export.py`、`infer.py`、`tiling.py`、`data.py`、`tract-harness/`（Rust、`tract-onnx = "=0.23.11"`）、`configs/`。
- 学習は train と val だけを読む。`load_pairs` は test を拒否し、テストで「test のファイルが読まれない」ことを確認した。
- 学習データは合成の train split のみ。外部の事前学習重み、外部データは使っていない（`meta.json` に `pretrained_weights: none` を記録）。

## 再現
```sh
# データ（manifest SHA-256: 7d259bf4359abc6ae3215ad07bd30e90b6ddd21d8e5e7dffa9536b73e2ee6b53）
python -m docres generate --out D --fonts-dir F --seed 1 --train 240 --val 40 --test 40 --size 620 877
# 学習（Apple M1、MPS、約 17 分）
python -m docres.train --config configs/pilot-w16.json     --dataset D --out run-w16      # 測光オーグメンテーションなし
python -m docres.train --config configs/pilot-w16-aug.json --dataset D --out run-w16aug   # あり
python -m docres.export --checkpoint run-w16aug/ckpt_best.pt --out model.onnx --tile 256
python -m docres restore D --onnx model.onnx --harness H --out restored --split val
python -m docres evaluate D --out report --split val --method identity --method unsharp \
  --method-dir w16aug=restored --ocr-command "python tools/pdfukei_ocr.py" \
  --ocr-engine pdfukei-orono-tiny --ocr-model tiny --ocr-version "pdfukei 0.9.7"
```
環境: Python 3.12.11、torch 2.15.0、Pillow 11.3.0、NumPy 2.3.1、pdfukei 0.9.7（orono-tiny）。ONNX（w16aug）の SHA-256 は `ae870014da8f2f3f7a36567ca192c37aa51e7621a72f1d64a840e13c18cb992c`。

## tract ゲート
- opset 17、入力 `[1,3,256,256]`、出力 `[1,3,256,256]`、動的形状なし。演算子は Add、Clip、Conv、DepthToSpace、Relu のみ（BatchNorm は畳み込みに畳み込まれる）。
- `tract-onnx 0.23.11` でロード、最適化、推論に成功し、出力はすべて有限。PyTorch の出力との最大差は 1e-3 未満（タイル合成後、テストで確認）。
- `ort` などのネイティブ実行基盤は使っていない。

## 速度とメモリ（A4 相当 1240 x 1754、150 DPI、48 タイル、`--release`、単一ストリーム）
- タイルあたり 約 31 ms（ウォーム中央値）、タイル推論の合計 約 1.5 秒、前処理 約 14 ms、後処理 約 80 ms。頁あたり **約 1.6 秒**（3 回の実測で 1.56 から 1.64 秒）。目標の 2 から 3 秒、stretch の 2.0 秒を満たす。
- ハーネスプロセスのピーク RSS は 約 210 MB（`/usr/bin/time -l`）。
- 入力は乱数画像で、モデルの重みは速度に影響しない。ページの読み書き（PNG の入出力）と Python 起動は含まない。
- 300 DPI はタイル数が約 4 倍なので約 6.5 秒と見積もられ、3 秒を超える。実測していない。タイル戦略か幅の調整が必要。

## val 予備評価（PBI-22 指標、OCR は pdfukei 0.9.7 の orono-tiny）
macro（ファミリの単純平均）。ファミリは illum-noise と second-order-mid。

| 手法 | CER | WER(行) | 挿入/1000 | 置換/1000 | カウンタ保持 | ダクテン等保持 | 色相差(度) | 彩度差 | PSNR | SSIM |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| identity | 0.1196 | 0.398 | 15.8 | 28.9 | 0.955 | 0.629 | 5.57 | 0.028 | 20.67 | 0.698 |
| unsharp | 0.1259 | 0.429 | 19.4 | 41.7 | 0.929 | 0.669 | 17.5 | 0.057 | 20.17 | 0.526 |
| w16（測光なし） | 0.1326 | 0.492 | 20.3 | 84.6 | 0.991 | 0.616 | - | - | 22.62 | 0.837 |
| w16aug（測光あり） | **0.1027** | **0.369** | 18.2 | 64.8 | 0.991 | 0.677 | 3.87 | 0.021 | 24.42 | 0.955 |

ファミリ別の CER（identity / unsharp / w16 / w16aug）:
- illum-noise: 0.0532 / 0.0837 / 0.1166 / 0.0556
- second-order-mid: 0.1860 / 0.1682 / 0.1485 / 0.1497

second-order-mid の挿入・置換・欠落（/1000 文字）: identity 12.5 / 43.4 / 130.1、w16aug 17.2 / 111.1 / 21.4。

## 判定
| 観点 | 結果 |
| --- | --- |
| tract-onnx 0.23.11 互換 | 達成 |
| 150 DPI の頁時間（目標 2 から 3 秒） | 達成（約 1.6 秒）。300 DPI は未達の見込み |
| CER/WER の改善 | 達成（CER は identity 比で macro 14% 減）。ただし second-order-mid のみ。illum-noise は同等 |
| 保護指標の非劣化 | 達成（輝度・色相・彩度とも identity 以上） |
| ハルシネーション代理指標の非劣化 | **未達**（挿入+置換 83 に対し identity 45 per 1000） |
| カウンタ/ダクテン保持 | 改善（0.955 から 0.991、0.629 から 0.677） |

second-order-mid では、欠落が 130 から 21 に減った一方で置換が 43 から 111 に増えた。OCR が従来は読めなかった字を読むようになり、その一部が誤読になった分と、復元で字形が変わって誤読した分を、この代理指標では区別できない。字形の捏造かどうかは、行単位の目視か PBI-30 の字形系指標で別途確認が必要。

## 観察と失敗例
- 測光オーグメンテーションなしの w16 は、val の illum-noise（照明の傾き＋ノイズ）で崩れた。灰色の背景に対して文字の周囲に暗い縁取りが出て、CER が 0.053 から 0.117 に悪化し、置換が 14 から 71 になった。train に照明ムラが無かったことによる分布外の失敗。
- 入力側だけに照明の傾き（最大 0.2）とノイズ（最大 10）を加える測光オーグメンテーションで解消した。**この設定は val の illum-noise ファミリ（照明 0.1 から 0.35、ノイズ 4 から 20）と範囲の一部が重なる。** そのため w16aug の illum-noise の数値は、純粋な held-out の汎化の証拠とは言えない。オーグメンテーションの採否は val を見て決めたので、val はこの判断については独立でない。test は封印したままで、PBI-24 の本評価で確認する。
- unsharp は second-order-mid で CER を下げたが、illum-noise で悪化し、色相差が 5.6 度から 17.5 度に増えた。単一の古典フィルタでは両ファミリを同時に改善できない。
- 学習は損失が下がりにくく、val PSNR は学習の大半で入力とほぼ同じだった。モデルが 8 万パラメータと小さいこと、写真風領域の乱数カラーブロックが復元不能で損失を支配している可能性がある（後者は未検証）。

## oracle と PBI-15 `--enhance-text` との比較（OCR は pdfukei 0.9.9 の orono-tiny、全手法を同一版で再測定）
上の表は 0.9.7 の値で、版をまたいだ比較はしない。以下は 0.9.9 で全手法を同時に測り直した値（macro、val 各ファミリ 20 ページ、単一 seed）。

| 手法 | CER | second-order-mid の CER | illum-noise の CER | 挿入/1000 | 置換/1000 |
| --- | --- | --- | --- | --- | --- |
| identity | 0.1199 | 0.186 | 0.0538 | 15.5 | 29.2 |
| unsharp | 0.125 | - | - | - | - |
| enhance-0.3 | 0.1157 | - | - | - | - |
| enhance-0.5 | 0.1154 | - | - | - | - |
| enhance-0.8 | 0.1136 | 0.1729 | 0.0544 | - | - |
| oracle-clean（HR 画像そのもの） | 0.0483 | 0.0481 | 0.0484 | 17.9 | 13.1 |
| w16aug | 0.1015 | 0.1509 | 0.052 | 19.7 | 61.3 |

- oracle-clean は劣化前の画像を OCR にかけた値で、この OCR で到達できる下限（約 0.048）。second-order-mid で identity と oracle の差は 0.138 で、w16aug はそのうち約 25% を埋めた。
- PBI-15 の `--enhance-text`（強さ 0.3 から 0.8、`--clean-dpi 150`）は identity から 0.4 から 1.6 ポイントの改善にとどまり、w16aug より弱い。強さを上げるほど単調に改善したが、0.8 より上は未測定。
- oracle の挿入+置換は 31 per 1000 文字で、これが代理指標の床。identity は 45、w16aug は 81。厳格ゲート（挿入+置換が identity 以下）は未達のまま。

### 行単位の回帰分析（`tools/regression_lines.py`、identity を基準に w16aug を比較）
基準が正しく候補が誤りの行を回帰、その逆を修正とする。

| ファミリ | 行数 | 修正 | 回帰 | 両方誤り | 両方正解 |
| --- | --- | --- | --- | --- | --- |
| illum-noise | 116 | 10 | 8 | 9 | 89 |
| second-order-mid | 116 | 13 | 11 | 40 | 52 |

- 完全一致の行数では、修正と回帰がほぼ同数で、純増はわずか（illum-noise は 2 行、second-order-mid も 2 行）。CER の改善は、完全一致に届かない行の誤り文字数が減ったことによる部分が大きい。
- 回帰した行の誤りは、字形が似た別字への置換（孤と弧、宇と字、直と真、夷と真、酵と薄）と、句点が小さな丸に読まれるものが目立つ。復元で字形が変わり、OCR が別の字を読んだ例で、置換が identity より増えた主因と考えられる。ただし、これは回帰した上位 5 行の目視であり、全体の分類ではない。
- したがって「置換の増加は OCR の誤読の増加ではなく、復元が字形を変えた結果を含む」可能性が高い。ハルシネーションのゲートを通すには、字形を保つ損失（PBI-30）か、置換を抑える設計が必要。

## 制限
- 規模: 学習 6000 ステップ、パッチ 128、バッチ 16。単一 seed。val は各ファミリ 20 ページ、train は 240 ページ。
- モデルは約 8 万パラメータで、PBI の目安（1 から 5M）より小さい。速度を優先した設計で、品質は容量で制約されている可能性が高い。
- 評価 OCR は 1 種類（orono-tiny）のみ。NDLOCR-Lite などでの確認は未実施。
- 実スキャンでの評価は無い（PBI-32）。合成と実写のギャップは未測定。
- `--enhance-text` との比較は pdfukei 0.9.9 で実施済み（上の節）。ただし強さは 0.3 から 0.8 のみで、PDF を介するため 150 DPI で再ラスタライズしている。
- 300 DPI の速度は未計測。

## PBI-25 への引き継ぎ（暫定）
no-go のため確定しない。引き継ぐ場合の入出力は、静的形状 `[1,3,256,256]` の f32、値域 0 から 1、RGB、タイル 256 と重なり 16、線形ブレンド合成。ONNX の SHA-256、設定、ライセンス（`MIT OR Apache-2.0`）は `.audit.json` に出力される。
