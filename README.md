# doc-restoration-rs

権利クリーンな日本語文書復元・超解像モデルと、その独立 Rust クレート実装（仮称 `doc-restoration`）のための研究開発リポジトリです。

> 現在のステータス: **初期計画・PBI・調査メモ・外部文献ライセンス調査（PBI-28）登録済み（実装未着手）**。PBI-21〜25・PBI-28〜33 と任意 PBI-27 をこのリポジトリで進めます。モデル推論クレート・学習済み重み・評価ハーネスはまだ実装されていません。

## 目的

- 権利明確な合成日本語文書データのみを使い、軽量・CPU 実用（既定の純 Rust `tract` 推論、150 DPI 片面 2〜3 秒/頁を目安）な文書復元モデルを研究開発する
- 研究成果を、`orono-tiny-rs` と同型の **独立した Rust 向けライブラリ**（`MIT OR Apache-2.0`、モデル資産は tarball 外・固定 URL/SHA-256）として公開する
- 公開クレートを `pdfukei` が exact pin 依存として利用できるようにする。`pdfukei` 側の製品統合（PBI-26）は [pdfukei リポジトリの PBI-26](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-26-backlog-pdfukei-learned-restoration-integration.md) で追跡し、**`pdfukei` 0.10.0 以降での利用を予定**する（0.9.9 には含めない）
- 学会発表・論文・技術記事は主目的としません。利用可能な実装・評価基盤・ドキュメントを公開することを優先し、価値ある成果が得られた場合のみ任意で行います（PBI-27・ON HOLD）

## ドキュメント

- [紹介サイト（GitHub Pages）](https://armaniacs.github.io/doc-restoration-rs/)（`site/` を `.github/workflows/pages.yml` で公開）
- [研究開発計画](docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)
- [PBI 台帳](pbi/README.md) / [研究ラウンド台帳](pbi/2026-12-20-00-backlog-license-clean-document-restoration-research.md)
- [調査メモ: 日本語文字超解像とRust実装調査](docs/research/日本語文字超解像とRust実装調査.md)（受領済みコメント。今後の調査の参考）
- [外部文献・ライセンス調査レポート（PBI-28）](docs/research/2026-12-20-external-literature-license-survey.md)

## 想定する実行順

1. **PBI-21**: 権利明確な合成日本語文書ベンチマーク生成器とライセンス台帳
2. **PBI-22**: 文書復元の評価ハーネスと PBI-15 古典ベースライン計測
3. **PBI-23**: 権利クリーン軽量モデルの学習・ONNX 変換・`tract-onnx` CPU ゲート
4. **PBI-24**: 本評価・アブレーション・保護/人手評価・再現成果物
5. **PBI-25（主成果）**: 独立 Rust ライブラリ `doc-restoration` の公開（クレート名・リポジトリ名は仮称）
6. **PBI-26（pdfukei 側・`pdfukei` 0.10.0 以降）**: `pdfukei` の独立ライブラリ依存・統合
7. **PBI-27（任意・ON HOLD）**: 研究成果の発信（学会発表／技術記事／論文ドラフト）

## 制約

- モデル重み・ONNX バイナリ・実スキャン PDF・個人情報・権利不明データをコミットしないでください。モデル資産は固定 URL・SHA-256・権利クリアなライセンスで別途配布します
- 既定ビルドは純 Rust `tract` feature を維持し、`ort` 等のネイティブランタイムは既定 OFF・`pdfukei` からは無効のままにします
- ライセンスは `MIT OR Apache-2.0` です
- 外部の過去問 PDF・抽出画像・問題文・権利不明フォント/画像は使用しません

## 参考

- [orono-tiny-rs](https://github.com/armaniacs/orono-tiny-rs)（独立 Rust クレート公開・`pdfukei` 統合の先例）

## ライセンス

明示的に別段の記載がない限り、本リポジトリは `MIT OR Apache-2.0` のデュアルライセンスです（[LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)）。
