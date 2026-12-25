# PBI-32 結果メモ: 権利クリーンな小規模実写評価セット

日付: 2026-12-24

## 実施内容

- 台帳監査・位置合わせ・評価ハーネスを `research/doc-restoration/docres/real_capture.py` に実装（stdlib + `numpy` + `pillow` のみ、`python -W error` 警告ゼロ）。
  - `ensure_real_capture_dir`: リポジトリ外または `.gitignore` 対象の `eval-local/` のみ許可し、追跡対象ディレクトリを拒否。
  - `audit_real_capture_ledger`: スキーマ `docres.real_capture_ledger.v1`、必須項目、権利表明（`rights_attestation`）、パストラバーサル、全ファイルの SHA-256 完全一致を検証。
  - `align_capture_to_gt`: GT 寸法リサイズ + 整数並進探索（`max_shift` 既定 8 px）で位置合わせ。
  - `evaluate_real_capture_set`: 合成 `test` とは別表で `report.json` / `report.md` を出力。
- 手順書: [research/doc-restoration/docs/real-capture-protocol.md](../../research/doc-restoration/docs/real-capture-protocol.md)
- CLI: `docres real-capture audit|eval` を `research/doc-restoration/docres/cli.py` に配線。
- オフラインテスト: `research/doc-restoration/tests/test_real_capture.py`（スキーマ・SHA-256 不一致・配置制限・並進位置合わせ・ダミー E2E・CLI 引数パース）を追加し、`make ci`（計 246 テスト）で通過を確認。

## 実写データセット計測状況

- **N/A（手動印刷・スキャン未実施）**: 物理印刷・スキャン・スマートフォン撮影はオーナーの手作業を要するため、本ラウンドではハーネス・手順書・ダミー E2E 検証までを完了とした。
- 自前 OFL ページを印刷・取り込み後は、`eval-local/real-capture/ledger.json` を作成して以下で監査・評価できる。
  - `docres real-capture audit --data-dir eval-local/real-capture`
  - `docres real-capture eval --data-dir eval-local/real-capture --out /tmp/docres-real-capture-report --cli ... --models-dir ...`
- 実写画像は一切 Git に含まれていない。
