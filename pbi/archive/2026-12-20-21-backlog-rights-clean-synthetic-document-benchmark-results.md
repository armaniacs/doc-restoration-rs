# PBI-21 結果メモ: 合成日本語文書ベンチマーク生成器

## 実装状況
- 実装: `research/doc-restoration/`（`docres` パッケージ、README、テスト）。製品コードは変更していない。
- 検証: `make ci` が緑（研究用テストと docs の文字コード検査）。フォント実体が必要なテスト（23 件）は `make test-full DOCRES_FONTS_DIR=...` で実行し、全件パスした。
- 同一 seed の 2 回生成で、PNG・PDF・JSON・manifest がバイト一致することをテストと手動の `diff -r` で確認した。監査コマンドは正常データで 0、外部画像・改ざん・ライセンス欠落・未登録フォントの注入で非ゼロになる。

## 受け入れ基準との差分
- フォントは BIZ UDPGothic Regular のみ（固定 commit の URL と SHA-256）。Noto Serif JP などの追加は未実施。
- 表レイアウトは未対応（図版キャプションのみ）。
- 劣化は単段 4 ファミリ。二次劣化と sinc は PBI-29。
- `RUSTC_WRAPPER="" make ci` は、Cargo を持たない現状では研究テストと docs 検査の範囲で緑。Cargo 導入後は cargo の検査を `ci` に追加する。
- 決定論性の保証範囲は、同一の Python・Pillow・NumPy の組み合わせ。環境をまたぐ一致は未検証。

## 次の着手可否
PBI-22（実装済み・実測待ち）、PBI-29、PBI-32 に着手可能。
