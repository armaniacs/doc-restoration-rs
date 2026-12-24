# GitHub Pages 評価記事・ブラウザ画像比較デモ・GUI 案内 設計書

日付: 2026-12-24

## 1. 目的と範囲

`doc-restoration-rs` の公開 GitHub Pages（`https://armaniacs.github.io/doc-restoration-rs/`）を、`pdfukei/ocr-performance.html` と同型の分かりやすい 3 ページ構成へ拡張する。

1. `site/index.html`: プロジェクト概要・主要導線（比較デモ / 評価記事 / crates.io / GitHub）
2. `site/demo.html`（+ `site/demo.js`）: GUI を使わずブラウザ上で成果を体感できる静的インタラクティブ画像比較デモと、手元の PDF / JPEG / PNG を確認するためのデスクトップ GUI / CLI 案内（権利クリーン合成ページを開いた実 UI スクリーンショット付き）
3. `site/eval.html`: `docs/eval/2026-12-24-v0.1.0-eval-and-bench.md` をもとにした技術評価記事（左固定目次・KPI カード 4 枚・純 CSS 横棒グラフ・変遷タイムライン・トレードオフと制限・今後の外部ベンチマーク PubLayNet / Manga109-s 方針）

対象外（別 PR・PBI-38 として後続実装）:
- PubLayNet および Manga109-s のゼロショット評価ハーネス実装と実測（完了後に `site/eval.html` 第 5 節へ実測表を反映）

## 2. デザインとレイアウト

- 既存の和紙・朱色トーン（`--paper: #f4f1e9`, `--ink: #23201b`, `--muted: #6b655a`, `--accent: #8c2f1f`, `--rule: #d9d3c4`, `--card: #fbf9f3`, `Shippori Mincho` + `Zen Kaku Gothic New`）を維持する。
- 評価記事ページは `pdfukei/ocr-performance.html` の型を踏襲し、以下を純 CSS で実装する（外部 JS ライブラリ・Node/npm ビルドは不使用）:
  - `.guide-layout`: 左 220px 固定目次（`<= 860px` で 1 カラムへ折り返し）+ 記事本文
  - `.perf-metrics-grid`: 冒頭 4 枚の KPI カード（`0.92 秒/頁`, `2.83 秒/頁`, `1.0000`, `567 KB`）
  - `.perf-chart` / `.perf-bar-row`: CSS カスタムプロパティ `--w` による横棒グラフ（処理時間中央値・ピーク RSS）
  - `.perf-timeline` / `.perf-version`: ラウンド 1（`w24aug` 不採用）から `v0.1.1` 公開までの経緯

## 3. ブラウザ画像比較デモ設計

- **データセット（権利クリーン合成のみ）**: 実スキャン・過去問・外部著作権画像は一切使用せず、SIL OFL-1.1 フォント（`BIZ UDPGothic Regular` / `BIZ UDPMincho Regular`）由来の合成 3 シーンを `scripts/generate-site-assets.py` で生成する。
  1. `ruby-photo`: 薄文字・小文字ルビ・明朝体 + カラー図版（`val-0003` 由来）
  2. `illum-shadow`: 強照明ムラ・紙地影 + 高ノイズ（`val-0008` 由来、`full-page` と `text-first` の違いを強調）
  3. `halftone-map`: 細画・句点「。」・表枠線 + 濃網掛け図版・白抜き記号（PBI-37c の `estimate_halftone_guard` と `clamp_invented_chroma` を可視化）
- **比較バリアント（各シーン 7 種）**: `original`, `classical-1x`, `classical-2x`, `onnx-1x-fp`, `onnx-1x-tf`, `onnx-2x-tf`, `onnx-2x-fp`
- **画像形式と容量予算**: テキスト輪郭の読みやすさと容量のバランスをとるため WebP（`quality=92, method=4`）で `site/assets/demo/` へ保存し、`site/assets/` 全体を 4 MB 以下に収める。クレート tarball には含めない。
- **操作性（`site/demo.js`、外部依存ゼロ）**:
  - シーン切替タブ、比較 A / B 自由選択セレクト、A/B 入替ボタン
  - スライダー分割（`clip-path: inset(0 0 0 var(--split))`）: マウス・タッチドラッグおよびキーボード（左右矢印、`Shift` で大きく移動、`role="slider"`）対応
  - ズーム（`全体 100%` / `200%` / `400%`）とドラッグパン。A/B 両レイヤーへ同一の `transform` を適用して分割位置のズレを防ぎ、200% 以上では `image-rendering: pixelated` で画素輪郭を明示する
  - シーンごとの「注目プリセット」ボタン（一発で推奨 A/B・座標・倍率へ移動）
- **GUI スクリーンショット**: `gui/dist/index.html` に合成画像モック IPC を注入し、Playwright で撮影した `site/assets/gui-screenshot.webp` を掲載する。

## 4. 検証と品質ゲート

- `scripts/check-site.py`: `site/*.html` の UTF-8 / HTML パース、ローカルリンク・画像参照の存在確認、`site/assets/demo/scenes.json` 整合性、アセット合計サイズ上限（4 MB）、ホームパス非混入を検査。
- `node --check site/demo.js`、`make ci`（CP932 文書検査含む）、Playwright ヘッドレスによるコンソールエラー 0・操作確認・デスクトップ/モバイル画面確認を必須化。
- `.github/workflows/ci.yml` と `Makefile` にサイト検査を組み込み、回帰を自動検知する。
