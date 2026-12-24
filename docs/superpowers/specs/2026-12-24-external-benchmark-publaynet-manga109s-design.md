# 外部ゼロショットベンチマーク（PubLayNet + Manga109-s）設計書

日付: 2026-12-24

## 1. 目的と位置づけ

`doc-restoration` v0.1.0 / v0.1.1 の公式モデル（PBI-37c）は、SIL OFL-1.1 の明朝・ゴシック 2 書体を中心とする合成データのみで学習されている。英語学術 PDF や日本語漫画の縦書き・ルビ・スクリーントーンに対する**未チューニングの素の挙動（ドメインギャップ）**を定量把握し、今後の改善ラウンドで回帰を追跡するため、外部データセット評価ハーネスを整備する。

- 学習・ハイパーパラメータ調整・モデル選定には使用しない（**完全ゼロショット基準**）。
- 取得した外部データセット画像や評価出力画像は、常に Git リポジトリ外（例: `/tmp/docres-external-bench/`）へ配置する。コード側でリポジトリ内出力を拒否する。

## 2. データセット選定と権利衛生

| データセット | 評価観点 | 権利・利用条件 | 扱い |
|---|---|---|---|
| TextZoom | 英字シーンテキスト 2x SR・OCR | 研究用配布 | 参考（見送り） |
| ICDAR 系 | シーン文字検出・認識 | タスク別規約 | 参考（見送り） |
| DocVQA | 文書理解 QA | 利用規約確認要 | 参考（見送り） |
| **PubLayNet** | 英語学術 PDF の段組・表・図版保護 | `CDLA-Permissive-1.0` + PubMed Central OA（商用利用可） | **採用（自動取得・実測ベースライン）** |
| **Manga109** | 日本語漫画 | 学術・非商用限定（`.ac.jp` / `.edu` 要） | **不使用（商用 R&D 不可）** |
| **Manga109-s** | 日本語縦書き・ルビ・濃網掛け・線画保護 | 承認済み `hal-utokyo/Manga109-s`（商用 R&D 可、非再配布、全頁掲載 20% 未満、帰属表示必須） | **採用（ローカル手動配置・要ライセンス確認フラグ）** |

## 3. ゼロショット評価プロトコル

1. **決定論的劣化（`degrade_for_zero_shot`）**:
   - 2x LR -> 2x SR の寸法一致のため、入力 RGB 画像を偶数サイズ（`w - w % 2`, `h - h % 2`）へ切り詰める。
   - 固定 seed で `GaussianBlur(0.65)` -> 薄インク化（`arr * 0.78 + 212.0 * 0.22`）-> 横方向照明ムラ（`0.94..1.0`）-> 単色ガウス雑音（`sigma=4.0`）-> メモリ内 JPEG（`quality=78`）を適用する。
   - 2x 入力 `degraded_lr` は `Image.BOX` で厳密 2x2 領域平均ダウンサンプリングを行う。
2. **評価対象（凍結 v0.1.0 モデル）**:
   - `identity`, `classical-1x`, `classical-2x`, `onnx-1x-aux-fp`, `onnx-1x-aux-tf`, `onnx-2x-fp`, `onnx-2x-tf`
   - ONNX モデルはリリース `doc-restoration` CLI 経由・SHA-256 検証付きで推論する。
3. **領域分離メトリクス（`score_page`）**:
   - 全頁: `psnr_db`, `ssim`, `invented_chroma_mae`（原画像が無彩色 `max-min <= 8` の画素における出力彩度平均）
   - 文字領域（PubLayNet: `text`/`title`/`list`、Manga109-s: `<text>`）: `text_psnr_db`, `text_ink_mae`（`clean_gray < 180`）, `text_bg_mae`（`clean_gray >= 210`）
   - 保護領域（PubLayNet: `table`/`figure`、Manga109-s: `<frame>` から `<text>` を除外）: `protected_psnr_db`, `protected_luma_delta`, `protected_chroma_mae`
   - 該当画素が 0 の指標は `None` を返し、平均計算から除外する。
   - 速度: 頁あたり処理時間中央値（`elapsed_ms`）。

## 4. 安全ガード

- `ensure_external_dir`: 出力先・取得先が `.git` を含むリポジトリ配下であれば `ExternalBenchError` で停止する。
- `load_manga109s_samples`: `--ack-manga109s-license` 未指定時は拒否し、巻あたり抽出頁数を 20% 未満に制限する。
- `report.md` にはローカルホームパスを含めない。
- `research/doc-restoration/` の標準テスト環境（stdlib + `numpy` + `pillow`、`python -W error -I`）に追加依存を持ち込まない。
