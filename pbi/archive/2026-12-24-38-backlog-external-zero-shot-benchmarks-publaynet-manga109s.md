# PBI: 外部ゼロショットベンチマーク整備（PubLayNet + Manga109-s）

## ユーザーストーリー
`doc-restoration-rs` の開発者・利用者として、合成データとは異なる実世界文書（英語学術 PDF の PubLayNet と、日本語縦書き・濃網掛けの Manga109-s）に対して未チューニングの `v0.1.0` 公式モデルがどう振る舞うか測れる評価基盤とベースライン記録がほしい、なぜなら合成データ上の良さだけではドメイン外の劣化や色転び・図版変化を見落とすから。

## 優先度
- ラウンド 2 拡張 / 外部ベンチ（PBI-25 公開後の継続品質観測）
- RICE 目安: 4.00（Reach=8 / Impact=2.0 / Confidence=0.75 / Effort=3.0）
- 設計書: [2026-12-24-external-benchmark-publaynet-manga109s-design.md](../../docs/superpowers/specs/2026-12-24-external-benchmark-publaynet-manga109s-design.md)

## ビジネス価値
- 合成 2 書体で学習したモデルの強みと限界を、権利クリーンな外部公開ベンチマークで客観的に可視化する。
- 将来のモデル改善ラウンドで、テキスト復元と表・図版・網掛け保護のトレードオフを同一手順で回帰検証できる。
- 測定方法: `docres external-bench` による領域分離指標（`text_*` / `protected_*` / `invented_chroma_mae`）および処理時間中央値。

## BDD受け入れシナリオ

```gherkin
Scenario: 外部データセットをリポジトリ外へ安全に取得・評価できる
  Given PubLayNet validation データの取得先または出力先にリポジトリ配下のパスを指定した
  When  docres external-bench を実行する
  Then  ExternalBenchError で停止し、Git 管理下に外部画像が書き込まれない

Scenario: Manga109-s はライセンス確認フラグなしでは読み込まない
  Given ローカルに配置した Manga109-s ディレクトリがある
  When  --ack-manga109s-license を付けずに eval-manga109s を実行する
  Then  商用 R&D 条件と非再配布・20% 未満制約を案内してエラー停止する

Scenario: 無彩色領域への色転びと領域別の復元誤差を分離計測できる
  Given 文字領域と保護領域が既知のクリーン画像と復元画像がある
  When  score_page を実行する
  Then  text と protected（text 除外）の指標が別々に算出され、無彩色上の人工彩色が invented_chroma_mae に反映される

Scenario: PubLayNet validation 20 頁のゼロショットベースラインが記録・公開される
  Given 凍結された公式 v0.1.0 モデルとリリース CLI がある
  When  リポジトリ外の PubLayNet validation 20 頁に対して 7 方式を評価する
  Then  結果レポート（docs/eval/）と GitHub Pages（site/eval.html 第 5 節）へ実測表と制限が反映される
```

## 受け入れ基準
- [x] `research/doc-restoration/docres/external_bench.py` を実装し、stdlib + `numpy` + `pillow` のみ・`python -W error` 警告ゼロで動作する
- [x] `research/doc-restoration/docres/cli.py` に `external-bench`（`fetch-publaynet`, `eval-publaynet`, `eval-manga109s`）を追加する
- [x] オフライン単体テスト `research/doc-restoration/tests/test_external_bench.py` が `make ci` で通過する
- [x] リポジトリ外の PubLayNet `validation` 20 頁で公式 `v0.1.0` 7 方式のゼロショットベースラインを実測する
- [x] `docs/eval/2026-12-24-external-zero-shot-publaynet-v0.1.0.md`・結果メモ・`site/eval.html` 第 5 節を更新し、外部画像とホームパスを一切混入させない
- [x] Manga109-s の承認取得後に 1 コマンドでローカル評価できる手順を文書化する（実データ計測はオーナー承認取得後に実施）

## テスト戦略（t_wadaスタイル）
- 単体テスト: リポジトリ内出力拒否、Manga109-s ライセンスゲート、COCO 形式変換（list/dict 両対応）、XML 読み込みと `<frame>` からの `<text>` 除外、奇数サイズの偶数切り詰めと決定論的劣化、`invented_chroma_mae` 検出
- 統合テスト: スタブ restorer を用いた `evaluate_external_benchmark` 端到端実行と `report.json` / `report.md` 出力、CLI 引数パース
- 実測検証: リポジトリ外の PubLayNet `validation` 20 頁でリリース `doc-restoration` CLI による 7 方式実行

## 見積もり
3 SP

## 技術的考慮事項
- 研究用 Python コードに隔離し、Rust クレート依存・公開 tarball には影響させない。
- `Manga109`（学術非商用限定）は絶対に使用せず、`hal-utokyo/Manga109-s`（要承認・商用 R&D 可）のみを対象とする。
- PubLayNet の署名付き画像 URL は短時間で期限切れになるため、行 JSON 取得直後に画像をダウンロードする。
