# 人間目視主軸・文字優先の日本語文書復元・超解像 設計書（CLI・GUI 同梱）

作成日: 2026-12-23
ステータス: 設計合意済み・PBI 起票済み（実装未着手）
関連文書:
- ラウンド 1 研究開発計画（履歴）: [2026-12-20-license-clean-document-restoration-research-plan.md](2026-12-20-license-clean-document-restoration-research-plan.md)
- PBI 台帳: [pbi/README.md](../../../pbi/README.md) / [ラウンド台帳](../../../pbi/2026-12-20-00-backlog-license-clean-document-restoration-research.md)
- ラウンド 1 本評価結果: [PBI-24 結果メモ](../../../pbi/archive/2026-12-20-24-backlog-document-restoration-full-evaluation-results.md)
- 対象 PBI:
  - [PBI-34 Cargo Workspace と純 Rust コアライブラリ先行構築](../../../pbi/archive/2026-12-23-34-backlog-workspace-core-text-first-restoration-lib.md)
  - [PBI-35 純 Rust PDF/JPEG/PNG パイプラインと CLI](../../../pbi/archive/2026-12-23-35-backlog-pure-rust-pdf-image-cli.md)
  - [PBI-36 Tauri v2 目視評価デスクトップ GUI](../../../pbi/archive/2026-12-23-36-backlog-tauri-visual-evaluation-gui.md)
  - [PBI-37 印刷物品質・文字優先の 1x/2x モデル再設計・学習・目視評価](../../../pbi/archive/2026-12-23-37-backlog-print-like-1x-2x-text-first-model.md)
  - [PBI-31 領域限定適用と縦書き経路の検証](../../../pbi/archive/2026-12-20-31-backlog-region-limited-and-vertical-text-path.md)
  - [PBI-32 権利クリーンな小規模実写評価セット](../../../pbi/archive/2026-12-20-32-backlog-rights-clean-real-capture-eval-set.md)
  - [PBI-25 独立 Rust ライブラリ公開仕上げ](../../../pbi/archive/2026-12-20-25-backlog-independent-rust-restoration-library.md)

---

## 1. 背景と原点回帰

本プロジェクトの本来の動機は、入試問題などをスキャンして作られた PDF（読めないほどではないが、薄くぼやっとした文字を含む資料）を、**人間の目で見て「本番の印刷物のようにくっきり・はっきりした状態」へ近づけること**である。

ラウンド 1（PBI-21〜24、PBI-28〜30）では、権利クリーンな合成日本語文書ベンチマーク、評価ハーネス、軽量 U-Net 試作モデル、`tract-onnx 0.23.11` による CPU 推論ハーネス、字形忠実度および文字遷移の分析ツールを構築した。これは重要な土台である一方、以下の 2 点で原点から離れていた。

1. **評価軸の偏り**: OCR の CER/WER および OCR 由来のハルシネーション指標を採否の主ゲートに置いたため、人間が「印刷物として見やすくなったか」を判断する基準が後回しになった。結果として PBI-24 では候補 `w24aug` が OCR ゲート未達で不採用となり、Rust ライブラリ化（PBI-25）が HOLD となった。
2. **目視確認の道具の不在**: 手元の実スキャン PDF や JPEG/PNG を読み込んで、原本・古典処理・学習モデルの違いを拡大比較できる CLI および GUI が存在しない。

本設計書では、主目的を「人間が見て印刷物のようにくっきりした仕上がり」へ戻し、**先に純 Rust ライブラリ・CLI・GUI の器を立ち上げ、手元の PDF/画像で目視比較しながら 1x/2x の文字優先モデルを改善する**方針を定める。

---

## 2. 目的・評価基準・スコープ

### 2.1 主目的と評価基準の切り分け

| 区分 | 内容 | 位置づけ |
| --- | --- | --- |
| 主目的（人間目視） | 文字の輪郭のキレ、黒の締まり、細い画・濁点・ルビ・数式記号の判別しやすさ、紙地の清潔さ、図版・写真・網掛けの不自然さのなさ、誤字の捏造がないこと | **採否の主判定** |
| 副次効果・自動安全ガード | OCR 認識率（CER/WER）、字形忠実度（テンプレート照合 H3）、色・輝度・彩度の保護指標 | 副次的な恩恵かつ、**字形破綻や図版劣化を自動検知する回帰ガード** |

OCR の認識率向上は歓迎すべき副次効果であるが、OCR スコアの良否だけで人間にとっての見やすさを却下または採用しない。一方で、別字への変化や図版・色の著しい破壊を機械的に検出するため、ラウンド 1 の評価・監査ツール群（`research/doc-restoration/`）は引き続き活用する。

### 2.2 対象解像度・入力形式

- **スケール**: **1x（同一解像度での鮮鋭化・濃淡復元）** と **2x 超解像（低解像度スキャンの高精細化）** の両方をファーストクラス対象とする。CLI および GUI で 1x と 2x の仕上がりを直接切り替え・比較できる。
- **入力形式**: PDF、JPEG、PNG。
- **出力形式**: PDF 入力時は PDF（または現在ページの PNG/JPEG）、JPEG/PNG 入力時は PNG（既定・無劣化）または JPEG（品質指定可）。

### 2.3 非目標・不変の制約

- **既定ビルドの純 Rust 維持**: 既定の `cargo build` / `cargo test` は C++ ランタイム・ONNX Runtime・WebView・OpenCV 等のネイティブ依存なしで通ること。`tract-onnx 0.23` 系を既定の純 Rust 推論基盤とする（`tract-linalg` のビルド時 SIMD 生成を除く非 C++ ランタイム定義は `AGENTS.md` に準拠）。
- **モデル重み・実データ・秘密情報の非コミット**: `.onnx`、`.safetensors`、`.pt`、`.pth`、実務・入試 PDF、個人データを含むスキャン画像、API キー、トークンを git 管理下に置かない。評価用の実スキャン画像は `eval-local/`（`.gitignore` 対象）またはリポジトリ外にのみ配置する。
- **ライセンス・権利衛生**: 本リポジトリは `MIT OR Apache-2.0`。GPL/AGPL コードや権利不明フォント/画像/モデルを持ち込まない。
- **完全ローカル動作**: 既定経路で外部通信を行わない。手元の PDF や画像が外部サービスへ送信されることはない。
- **公開操作の分離**: ユーザーの明示的な指示なしに `git push`、crates.io publish、タグ付け、リリース公開を行わない。

---

## 3. 文字優先（Text-First / Region-Aware）設計

入試問題ページは、本文・設問・ルビ・数式・表の文字領域と、写真・挿絵・グラフ・地図・網掛けといった非文字領域が混在する。一般画像向けの超解像や過度なシャープ化を全頁へ一律適用すると、文字がにじむ一方で写真や網掛けにリンギング・バンディング・不自然な硬さが出る。したがって、文字を優先し図版を守る設計を最初から中核に組み込む。

### 3.1 4 つのアプローチに対する採用方針

| パターン | 概要 | 本設計での扱い | 理由 |
| --- | --- | --- | --- |
| ① 推論時の領域ルーティング＋フェザー合成 | 文字領域と非文字領域をソフトマスク（`0.0〜1.0`）で分離し、文字領域に文字優先の復元/超解像、非文字領域に保護/穏健パスを適用して境界を滑らかに合成 | **採用（中核）** | 純 Rust CPU で扱いやすく、破綻時の切り戻し・原因切り分け（全頁モードとの比較・マスク可視化）が容易 |
| ② 学習時の文字重み付け損失（Text-aware Loss） | 学習時に文字画素・輪郭・ストロークへ高い重みを与え、画線の途切れや細りを抑制 | **採用（PBI-37）** | 単一モデル内で完結し推論コストを増やさない。PBI-21 の合成データが既に文字・保護マスクを持つ |
| ③ マルチタスク補助テキストマスク予測ヘッド | 中間特徴から文字/非文字マスクを補助予測し、特徴表現へ還元 | **軽量検証（PBI-37）** | 推論速度予算内で収まる場合のみ採用判断する。効果とコストを実測で比較する |
| ④ テキスト条件付き生成・フォント再描画 | OCR 出力や文字列事前知識を条件に字形を生成・再描画 | **非採用** | 低解像度側の誤読が「もっともらしい別漢字・誤数字」として焼き付くリスクがあり、入試問題では許容できない |

本プロジェクトは **入力画像に実在する画線を鮮明化する非捏造方針** を守る（既存の PBI-13 可視再描画 no-go 方針とも整合する）。

### 3.2 領域ルーティングの具体設計

- **ソフトマスク表現**: 画素ごとに文字らしさを `0.0`（非文字）から `1.0`（文字）で表すグレースケールマスクを生成する。初期実装（PBI-34）では外部モデル不要・純 Rust の軽量アルゴリズム（局所コントラスト・ストロークエッジ密度・色度・連結成分特性等）で推定し、`RegionPolicy::CustomMask(GrayImage)` によって将来の軽量検出モデルや `pdfukei` レイアウト検出結果へ差し替え可能にする。
- **文字領域パス**: 1x/2x の文字優先学習モデル、または文字向け古典処理（背景白化・インク濃化・エッジ保持鮮鋭化）を適用し、ストロークとコントラストを印刷物レベルへ引き上げる。
- **非文字領域パス**: 過シャープ化・リンギング・バンディングを避ける。1x では原画像を基本保護し（必要に応じ穏やかな紙地トーン整合のみ）、2x では自然な補間（bicubic/Lanczos 等）または一般画像向けの穏健パスを使う。
- **境界シーム対策**: マスク境界はガウスぼかし等によるフェザリングを施し、文字側重みと非文字側重みの和が常に `1.0` になる線形ブレンドで合成する。あわせて紙地の背景トーンを揃え、切り貼り感が出ないようにする。
- **検出漏れフォールバックと診断**:
  - 極小ルビ・記号・薄文字の見逃しを前提とし、全面非文字判定や極端な低信頼のページでは原画像保持または安全な古典フォールバックへ倒し、メタデータと UI ステータスにその旨を表示する。
  - CLI および GUI から **「文字優先（`text-first`）」と「全頁一様（`full-page`）」** を切り替え・直接比較できる。さらに GUI では **文字マスクの半透明オーバーレイ表示** を備え、図版が守られているか・極小ルビが漏れていないかを人間の目で確認できる。

---

## 4. 3 メンバ Cargo Workspace とライブラリ API 設計

公開ライブラリ `doc-restoration` の依存境界を明確に保つため、3 メンバの Cargo Workspace 構成を採用する。

```text
doc-restoration-rs/
  Cargo.toml                      # workspace (default-members = [doc-restoration, doc-restoration-cli])
  crates/
    doc-restoration/              # 公開純 Rust ライブラリ（pdfukei 非依存、PDF/CLI/GUI 依存ゼロ）
    doc-restoration-cli/          # lib.rs（PDF/JPEG/PNG 共有アプリ層）+ main.rs（CLI バイナリ）
  gui/
    dist/                         # ゼロビルド Vanilla HTML/CSS/ES Modules（Node/npm 不使用）
    src-tauri/                    # doc-restoration-gui（Tauri v2 の薄い IPC 層）
  research/doc-restoration/       # Python 研究コード・学習・合成データ・自動評価（隔離維持）
```

- 既定の `cargo build` / `cargo test` は `default-members`（`doc-restoration` と `doc-restoration-cli`）のみを対象とし、WebView やネイティブランタイムに依存しない純 Rust ビルドを維持する。
- GUI を含む全体確認は `cargo build -p doc-restoration-gui` および `cargo test --workspace` で行う。
- CLI と GUI の間でオプション検証・ファイル入出力・復元パイプライン・進捗計算を重複させない。すべて `crates/doc-restoration-cli` の `lib.rs` に集約し、`main.rs` と `gui/src-tauri/src/main.rs` は薄い入出力変換層に徹する。

### 4.1 公開ライブラリ `crates/doc-restoration`

`pdfukei` および PDF/CLI/GUI 依存を一切持たない。`orono-tiny-rs` と同様に、将来の `pdfukei` 0.10.0 以降からはこのクレートのみを exact pin で依存できる。

主要な公開インターフェース:

- `ScaleMode`: `X1`（同一解像度復元） / `X2`（2x 超解像）
- `RestorationMethod`:
  - `Original`（比較用の無処理パス。`X2` 指定時は補間ベースライン）
  - `Classical(ClassicalConfig)`（印刷物調の背景白化・インク濃化・エッジ保持鮮鋭化。学習済みモデル重みが未配置でも即座に CLI/GUI で目視比較可能）
  - `OnnxModel(ModelSpec)`（ローカル `.onnx` パス、モデルディレクトリ、またはメモリ上バイト列＋任意 SHA-256 検証、`tract-onnx 0.23` タイル推論、1x/2x 両対応）
- `RegionPolicy`:
  - `TextPrioritized(TextRegionConfig)`（純 Rust 軽量ソフトマスク推定＋フェザー合成）
  - `FullPage`（ページ全体へ一様適用。比較・フォールバック用）
  - `CustomMask(GrayImage)`（外部から文字マスクを注入する拡張点）
- `RestorerConfig`: スレッド予算、タイルサイズ、オーバーラップ幅、plan cache 有無、画素上限。
- `Restorer`（`Send + Sync`）:
  - `warmup`: 推論プランの事前最適化（任意）
  - `restore_image(&self, img: &DynamicImage, req: &RestoreRequest) -> Result<RestorationResult, RestorationError>`
  - `restore_batch`: 複数頁の並列/順次処理（進捗コールバック対応）
  - `estimate_text_mask(&self, img: &DynamicImage, cfg: &TextRegionConfig) -> Result<GrayImage, RestorationError>`（GUI マスク可視化および診断用）
- `RestorationResult`: 復元画像、`scale`、実処理時間、フォールバック発生有無、使用マスク統計（文字画素比率など）。

モデル資産の配布方針は従来通り非同梱とする。開発・目視検証向けの「ローカル ONNX ファイル直接指定」と、公式配布向けの「固定 URL・SHA-256 マニフェスト検証」の両方をサポートし、既定ビルド・テスト経路ではネットワークアクセスを行わない。

---

## 5. 純 Rust PDF / JPEG / PNG パイプラインと CLI

共有アプリ層と CLI バイナリは `crates/doc-restoration-cli` に配置する。

### 5.1 入出力パイプライン

- **JPEG / PNG 入力**: `image` クレートで直接読み込む。出力は PNG（既定・無劣化）または JPEG（品質指定可）。
- **PDF 入力（純 Rust 完結）**: 外部コマンド（`pdftoppm` 等）への依存を避け、`.app` / `.exe` 単体で完結させるため、以下の 2 経路を組み合わせる。
  1. **画像主体スキャン PDF の直接抽出**: ページが単一の埋め込みスキャン画像で構成される場合、不要な再サンプリングを避けて元画像を直接抽出する。
  2. **汎用純 Rust レンダリング**: 複数画像・ベクタ文字・図形・回転・注釈等を含む複合 PDF は、MIT/Apache-2.0 の純 Rust PDF レンダラ（候補例: `hayro` 等）で指定 DPI（既定 150 DPI）へ展開する。採用クレートは **PBI-35 着手時の初期スパイクでライセンス・描画精度・依存ツリー・ビルド可否を実測して確定**する（本設計書作成時点では未選定・未検証）。
- **PDF 出力**: `lopdf` 等を用いて復元済みページ画像を PDF として再構成する。**2x 超解像時も元の物理ページ寸法（A4 等の pt サイズ）を維持し、埋め込み画素数と実効 DPI を 2 倍にする**。これにより、印刷時に拡大崩れせず実寸でくっきり仕上がる。

### 5.2 CLI サブコマンド（最小・直感構成）

- `doc-restoration restore <input> -o <output> [--scale 1x|2x] [--method classical|onnx] [--model <path>] [--region text-first|full-page] [--pages 1-5] [--dpi 150] [--jpeg-quality 90]`
- `doc-restoration compare <input> -o <dir> --methods original,classical,onnx:<path> [--scale 1x|2x] [--region text-first|full-page] [--pages 1-5] [--dpi 150]`（方式別の出力 PNG と並列比較画像を生成）
- `doc-restoration inspect <input>`（PDF ページ数・物理寸法 pt・埋め込み画像解像度・推定 DPI の確認）

すべてのオプション検証・ページ範囲解析・出力パス解決は `crates/doc-restoration-cli/src/lib.rs` の型付き構造体（`AppOptions::validate()` 等）に置き、GUI と同一ロジックを共有する。

---

## 6. 目視評価デスクトップ GUI 設計（MVP スコープ）

`doc-restoration-gui` は `pdfukei` と同型の **Tauri v2 + ゼロビルド Vanilla HTML/CSS/ES Modules（`gui/dist/`）** 構成とする。`node_modules` / Vite / Webpack は導入しない。

### 6.1 MVP スコープ

初期リリースでは **「読み込む → 目で比べる → 書き出す」** の 3 体験に集中する。ブラインド A/B 採点ログの保存やフォルダ一括バッチ処理は初期スコープ外とし、必要になった時点で別 PBI として切り出す。

```text
+-----------------------------------------------------------------------+
| [開く (PDF/PNG/JPEG)]  ページ: [<] 1 / 12 [>]  表示: [分割|並列] [マスク] |
|  ズーム: [全体|100%|200%|400%]   A: [原本 v]  vs  B: [ONNX 2x v]       |
+---------------------------------------------------+-------------------+
|                                                   | 設定・書き出し     |
|                                                   | 方式: 古典 / ONNX  |
|        Before (A)   |   After (B)                 | モデル: [参照...]  |
|        (同期ズーム・パン / スライダー分割)           | 倍率: (o)1x ( )2x |
|                                                   | 領域: 文字優先/全頁|
|                                                   | 処理時間: 1.8s/頁  |
|                                                   | [この頁を保存]     |
|                                                   | [全頁を書き出し]   |
+---------------------------------------------------+-------------------+
| ステータス / 進捗バー / 完了時に Finder・Explorer で表示                 |
+-----------------------------------------------------------------------+
```

### 6.2 主要機能

- **入力**: PDF / JPEG / PNG のドラッグ＆ドロップおよびファイル選択ダイアログ、ページ送り（前頁・次頁・番号指定）。
- **A / B 自由比較**: 既定は `A = 原本` 対 `B = 復元結果`。`古典 1x 対 ONNX 2x` や `文字優先 対 全頁一様` など任意の組み合わせを比較可能。
- **物理座標を揃えた同期ズーム＆パン**: 1x と 2x の画像を比較する際も、同一の物理ページ座標・同一の見かけ倍率（全体 / 100% / 200% / 400%）で連動拡大・パンできる。明朝体の細画・濁点・ルビを公平に比較するための必須要件である。
- **3 つの確認モード**:
  1. **スライダー分割（Split）**: 同一文字・挿絵の上を境界線でなぞって差分を即座に確認。
  2. **並列表示（Side-by-Side）**: ページ全体のコントラスト・紙地の白さ・印刷物らしさを俯瞰。
  3. **文字優先マスク表示（Mask Overlay）**: 文字として優先処理した領域を半透明表示し、図版保護と検出漏れを目で確認。
- **書き出し**: 現在ページ（PNG/JPEG）または PDF 全ページ（復元済み PDF）を保存し、処理中は進捗イベント（`doc-restoration://progress`）で現在頁/総頁・経過時間を表示。完了後は OS ファイラ（macOS は `open -R`、Windows は `explorer /select,`）で出力ファイルを表示する。

### 6.3 非同期処理・キャッシュ・配布基盤

- **UI 非ブロック**: PDF 展開・復元推論・マスク生成・書き出しはすべて `tauri::async_runtime::spawn_blocking` で実行する。
- **有界キャッシュ**: 展開済みページ画像と直近プレビューは上限付きメモリキャッシュで保持し、方式切替やページ往復を軽快にしつつ、高解像度（300 DPI の 2x 等）でのメモリ膨張を防ぐ。
- **クロスプラットフォーム配布規約（`pdfukei` 流）**:
  - `gui/dist/styles.css` 冒頭に `[hidden] { display: none !important; }` を定義する。
  - `gui/src-tauri/src/main.rs` 冒頭に `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` を入れる。
  - アプリバージョンは `get_app_version` コマンドで `env!("CARGO_PKG_VERSION")` を動的に取得する。
  - アイコン（`icon.png` / `icon.icns` / `icon.ico`）は Python 標準ライブラリのみで生成する（`scripts/generate-icon.py`）。
  - macOS `.app` バンドル（`scripts/build-macos-app.sh`）と検証スクリプト（`scripts/e2e-gui.sh`）、3-OS CI、未署名バイナリの初回起動手順（macOS Gatekeeper / Windows SmartScreen）を整備する。有料のコード署名・公証は本設計のスコープ外とする。

---

## 7. エラー処理と安全境界

`thiserror` を用いて構造化エラーを定義し、ライブラリ・CLI・GUI 間で意味を揃える。

| エラー種別 | 主な発生条件 | 振る舞い |
| --- | --- | --- |
| `InvalidInput` | 存在しないパス、未対応拡張子、不正ページ範囲・倍率・設定 | 明示メッセージで終了し、出力を作らない |
| `UnsupportedPdf` | 暗号化 PDF、破損ストリーム、未対応色空間・圧縮 | 理由を明示して失敗し、クラッシュしない |
| `ModelLoadError` | モデル欠落、SHA-256 不一致、非対応演算子、期待入出力形状や倍率との不一致 | 暗黙ダウンロードを行わず即座にエラーを返す |
| `ImageTooLarge` | 入力または 2x 展開後の画素数・推定メモリが上限超過 | OOM やフリーズを防ぐため処理前に拒否する |
| `IoError` | 読み書き失敗、権限不足、ディスク容量不足 | 一時ファイルを破棄し、壊れた出力を残さない |
| `Cancelled` | ユーザーによる処理キャンセル | 一時ファイルを破棄し、UI を操作可能状態に戻す |

- **アトミック書き出し**: ファイル保存は一時ファイルへ完了させた後に置換し、途中失敗・キャンセル時に不完全なファイルを残さない。
- **フォールバックの明示**: 文字領域が空・極端に少ないページ（白紙・全面写真等）では安全側（非文字パスまたは原画像保持）に倒し、CLI ログおよび GUI ステータスに明記する。

---

## 8. テスト・検証戦略（Outside-In TDD）

- **コアライブラリ（`crates/doc-restoration`）**:
  - 印刷物調古典 1x/2x の入出力寸法・画素値域・決定論性テスト。
  - 文字優先ソフトマスク推定とフェザー合成（重み和 = 1.0、保護領域の非破壊、全面図版時のフォールバック）テスト。
  - `tract-onnx 0.23` による合成極小 1x/2x ONNX モデルの推論ラウンドトリップ（重い実モデルは環境変数 opt-in）。
  - SHA-256 不一致・過大サイズ・不正設定での明示エラーテスト。
- **PDF / CLI（`crates/doc-restoration-cli`）**:
  - 合成スキャン PDF（単一画像・複合）・JPEG・PNG に対する `inspect` / `restore` / `compare` の E2E テスト。
  - **2x 出力 PDF の物理ページ寸法（pt）が不変で、埋め込み画像の画素数が 2 倍になっていること**の自動検証。
  - 暗号化・破損 PDF と途中失敗時の不完全ファイル非残留テスト。
- **GUI（`gui/src-tauri` + `scripts/e2e-gui.sh`）**:
  - IPC オプション変換・バリデーション・出力パス解決の Rust 単体テスト。
  - `node --check gui/dist/app.js`、`bash -n scripts/*.sh`。
  - macOS 環境での `.app` バンドル組み立て・`plutil -lint`・バイナリ/アイコン検証。
- **全体ガード**:
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test`（既定純 Rust 確認）、`cargo test --workspace`、`Cargo.lock` のネイティブ推論ランタイム非混入ガード。
  - 既存の `make ci`（Python 研究テスト + `scripts/check-docs-charset.py` CP932 検査）を継続維持する。

---

## 9. 進め方と PBI ロードマップ

### 9.1 ラウンド 1（完了・基盤資産として維持）

- PBI-21（合成ベンチマーク）、PBI-22（評価ハーネス）、PBI-23（軽量 1x 試作）、PBI-24（OCR 基準 test 本評価・候補 `w24aug` 不採用）、PBI-28（外部文献・ライセンス一次調査）、PBI-29（二次劣化と sinc）、PBI-30（構造系補助損失アブレーション）。
- これらは履歴・再現資産および自動安全ガード（OCR・字形忠実度 H3・保護指標）としてそのまま活用する。

### 9.2 ラウンド 2（現行主シーケンス）

**`PBI-34` → `PBI-35` → `PBI-36` → `PBI-37`（連携: `PBI-31` / `PBI-32`）→ `PBI-25` → `PBI-26`**

1. **PBI-34**: Cargo Workspace と純 Rust コアライブラリ `doc-restoration` の先行構築（1x/2x 抽象、印刷物調古典ベースライン、純 Rust 文字優先マスク＋フェザー合成、`tract-onnx` ローカルモデル読込）。
2. **PBI-35**: 純 Rust PDF/JPEG/PNG パイプラインと CLI（`doc-restoration-cli`: 共有アプリ層、`restore`/`compare`/`inspect`、2x 物理寸法維持 PDF 再構成）。
3. **PBI-36**: Tauri v2 目視評価デスクトップ GUI（`doc-restoration-gui`: D&D・ページ送り・A/B 分割/並列/マスク表示/物理同期ズーム・書き出し・配布基盤）。
4. **PBI-37**: 印刷物品質・文字優先の 1x/2x モデル再設計・学習・人間目視評価（薄インク/にじみ/明朝・ゴシック/ルビ/数式、文字重み付け損失＋補助マスクヘッド検証、CLI/GUI 目視主判定＋OCR/H3/保護指標の自動安全ガード）。
5. **連携拡張**: PBI-31（文字優先領域検出の高度化・縦書き経路）、PBI-32（権利クリーンな実プリント→実スキャン目視評価セット）。
6. **PBI-25（公開仕上げ）**: PBI-37 の目視主判定と安全ガードを通過した公式モデルのマニフェスト固定、ベンチ、crates.io 公開、`pdfukei` 連携ドキュメント仕上げ。
7. **PBI-26（`pdfukei` 0.10.0 以降）**: `pdfukei` 側からの exact pin 依存統合。
8. **任意**: PBI-27（発信、ON HOLD）、PBI-33（推論バックエンド比較、低優先）。
