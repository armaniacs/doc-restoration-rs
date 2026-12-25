# AGENTS.md

`doc-restoration-rs` リポジトリで作業する AI エージェントおよび開発者向けの運用規約です。構成・公開方針は `../orono-tiny-rs`（`armaniacs/orono-tiny-rs`）を参考にしています。

## プロジェクト概要

- **目的**: ぼやっとした日本語文書スキャン（PDF・JPEG・PNG）を人間の目で見て本番の印刷物のようにくっきり近づけるための、権利クリーンな文字優先 1x/2x 文書復元・超解像ツール群。独立 Rust ライブラリ `doc-restoration` に加え、目視確認・比較・書き出し用の CLI（`doc-restoration-cli`）と Tauri v2 デスクトップ GUI（`doc-restoration-gui`）を同梱する（公開先: `https://github.com/armaniacs/doc-restoration-rs`）。OCR 認識率向上は副次効果であり、既存 OCR/H3/保護指標は自動安全ガードとして併用する
- **現行設計書**: `docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md`
- **Workspace 構成（予定）**: `crates/doc-restoration`（公開純 Rust ライブラリ、`pdfukei`/PDF/CLI/GUI 非依存）、`crates/doc-restoration-cli`（共有アプリ層＋CLI）、`gui/src-tauri` + `gui/dist/`（Tauri v2 ゼロビルド GUI）、`research/doc-restoration/`（Python 研究コード隔離）
- **ラウンド 1 研究開発計画（履歴）**: `docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md`
- **バックログ**: `pbi/README.md` および `pbi/YYYY-MM-DD-NN-<type>-<slug>.md`（完了済み PBI と結果メモ `-results.md` のアーカイブ先は `pbi/archive/`）。ラウンド台帳は `pbi/2026-12-20-00-backlog-license-clean-document-restoration-research.md`
- **調査メモ**: `docs/research/日本語文字超解像とRust実装調査.md`（今後の調査の参考）
- **`pdfukei` 側の製品統合**: PBI-26 は [pdfukei リポジトリ](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-26-backlog-pdfukei-learned-restoration-integration.md) で追跡する。本リポジトリの公開クレートは `pdfukei` に依存しない。`pdfukei` での利用は **0.10.0 以降**を予定し、0.9.9 では導入しない

## 絶対に守る制約

1. **既定ビルドは純 Rust を維持する**
   - `cargo build` / `cargo test`（デフォルト feature）は `workspace.default-members`（`crates/doc-restoration`, `crates/doc-restoration-cli`）を対象とし、C/C++・OpenCV・ONNX Runtime・WebView 等のネイティブ依存なしで通ること。
   - `gui/src-tauri`（`doc-restoration-gui`）は Tauri v2 + ゼロビルド `gui/dist/`（Vanilla HTML/CSS/ES Modules、Node/npm 不使用）として Workspace メンバに分離し、`default-members` には含めない。
   - ネイティブ推論依存（`ort` など）やネットワーク機能（`download`）は必ず Cargo feature で任意化する。
   - `tract-onnx 0.23` 系を既定の純 Rust 推論基盤とする（`pdfukei` が `pure-onnx-ocr` 経由で既に使っており、依存ツリーを増やさないため）。`tract-linalg` はビルド時に C コンパイラで SIMD カーネルを生成するが、C++ ランタイム・ONNX Runtime 非依存であることを「純 Rust」の定義とする。`rten` 等は演算子・速度の比較対象（PBI-33）で、必要なら任意 feature として追加してよい。`download` 等の任意 feature でも OpenSSL 等のシステム TLS 依存は避ける。
2. **モデル重み・実データ・秘密情報をコミットしない**
   - `.onnx`、`.safetensors`、`.pt`、`.pth`、モデル重み、実務 PDF、個人データを含むスキャン画像、API キー、トークンを git 管理下へ置かない。
   - 評価用の実スキャン画像は `eval-local/`（`.gitignore` 対象）またはリポジトリ外にのみ配置する。
   - 学習済みモデルはクレート tarball に同梱せず、固定 URL・SHA-256 マニフェスト・権利クリアなライセンスで別途配布する。
3. **ライセンス・権利衛生を守る**
   - 本リポジトリのライセンスは `MIT OR Apache-2.0`。商用利用に支障のある依存クレートや GPL/AGPL コードを入れない。
   - 外部の過去問 PDF・抽出画像・問題文・個人情報・権利不明フォント/画像/モデルを使用しない。
   - 合成データ・フォント（OFL 等）・依存クレート・モデル資産のライセンスと来歴を台帳化し、出典・帰属を `NOTICE` に記録する。
4. **事実と推測を混ぜない**
   - モデルのテンソル仕様、演算子対応、精度・速度の数値、ライセンス条件は必ず実測・一次情報で裏取りし、未検証事項を「対応済み」「保証済み」と主張しない。
   - 結果数値は再現可能な設定・seed・環境・結果 JSON と紐づける。
5. **公開操作を無断で行わない**
   - ユーザーの明示的な指示なしに `git push`、crates.io publish、GitHub リポジトリ作成/公開、タグ付けを行わない。

## 開発プロセス

- **PBI 駆動 + Outside-In TDD**: 着手前に `pbi/README.md` と対象 PBI の BDD シナリオ・受け入れ基準・実装者向け注記を確認し、Red → Green → Refactor のサイクルで進める。
- **主成果**: 第一に人間が目視比較・判断できる独立 Rust ライブラリ `doc-restoration`＋CLI（`doc-restoration-cli`）＋Tauri v2 GUI（`doc-restoration-gui`）の構築（PBI-34〜36）、1x/2x 文字優先モデル改善（PBI-37）、crates.io 公開仕上げ（PBI-25）、および `pdfukei` からの利用（PBI-26、`pdfukei` 0.10.0 以降）。学会発表・論文（PBI-27）は任意・ON HOLD であり、実装公開を遅延させない。
- **研究コードの隔離**: データ生成器・評価ハーネス・学習/ONNX 変換は `research/doc-restoration/` 等に整理し、研究用 Python 依存をクレートの依存へ混入させない。生成物・重み・大容量ログはリポジトリ外へ出力する。
- **コミット規律**: 対象ファイルを個別に `git add` し、意図が分かる Conventional Commits メッセージを作成する。
- **長時間ジョブの進捗報告**: バックグラウンド処理や時間のかかる処理（学習、評価、ビルド等）は、10 分ごとに進捗を報告する。報告には、ジョブ開始時刻、報告時刻、完了予定時刻（推定）を必ず含める。

## 想定検証コマンド（実装後）

```sh
# 現行 CI（Python 研究テスト + CP932 文字種検査）
make ci

# 既定（純 Rust）のビルド・テスト・リント（PBI-34 以降 Cargo 実装後）
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test

# 公開ライブラリの feature 組み合わせ確認
cargo check -p doc-restoration --no-default-features
cargo check -p doc-restoration --features download

# GUI を含む全体検証（PBI-36 以降）
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
node --check gui/dist/app.js
./scripts/e2e-gui.sh
```

研究用のテストコマンドは各 PBI の結果メモに記録します。製品側の統合検証は `pdfukei` リポジトリで `RUSTC_WRAPPER="" make ci` / `make e2e-app` を実行します。
