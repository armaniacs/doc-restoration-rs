# Contributing to doc-restoration-rs

`doc-restoration-rs` へのコントリビューションを歓迎します。作業を始める前に [研究計画書](docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md) と [AGENTS.md](AGENTS.md) を確認してください。

## 開発方針

- **既定ビルドの純 Rust 維持**: デフォルト feature でネイティブ依存（C/C++、OpenCV、ONNX Runtime 等）を必要としない構成を保ちます。
- **PBI と TDD**: バックログは `pbi/` に管理しています。新機能・修正は BDD シナリオと自動テストを伴う縦切りで実装してください。
- **主成果を優先**: 独立 Rust ライブラリの公開と `pdfukei` からの利用を優先し、学会発表・論文等の任意発信で遅延させないでください。

## 品質チェック（コード実装後）

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## リポジトリに含めてはいけないもの

- モデル重みバイナリ（`.onnx`、`.safetensors`、`.pt`、`.pth` 等）
- 個人情報・機密情報・著作権処理されていない実スキャン PDF や画像
- 外部の過去問 PDF・抽出画像・問題文
- API キー、トークン、ローカル環境ファイル（`.env` 等）

バグ再現や精度報告で画像が必要な場合は、権利クリアな合成画像を使用してください。

## ライセンス

明示的に別段の記載がない限り、本リポジトリへ提出されたコントリビューションは `MIT OR Apache-2.0` のデュアルライセンスで提供されるものとします（Apache-2.0 第 5 条に準拠）。
