# 権利クリーン小規模実写評価セット 作成・監査・評価手順（PBI-32）

## 1. 目的と禁止事項

- 合成データ生成器（SIL OFL-1.1 フォント）で作成した自前ページを自分で印刷し、複数条件で取り込んだ小規模実写評価セットを管理する。
- 外部の過去問・市販書籍・個人情報・第三者著作物は一切含めない。
- 実写画像本体は **リポジトリ外** または `.gitignore` 対象の **`eval-local/`** 配下にのみ配置する。Git へは絶対にコミットしない。

## 2. 推奨取り込み条件（目標: 20 頁以上・3 条件以上）

1. 低 DPI フラットベッドスキャン（例: 150 DPI / JPEG）
2. スマートフォン撮影（自然光・斜め傾きあり）
3. コピー機経由の再スキャン（薄インク・紙地ムラ）

## 3. 台帳フォーマット（`ledger.json`）

```json
{
  "schema": "docres.real_capture_ledger.v1",
  "entries": [
    {
      "capture_id": "cap-0001",
      "source_page_id": "val-0003",
      "device_type": "flatbed-150dpi",
      "dpi": 150,
      "lighting": "scanner-led",
      "skew_deg": 0.4,
      "compression": "jpeg-q85",
      "captured_date": "2026-12-25",
      "rights_attestation": "Self-generated SIL OFL-1.1 synthetic page printed and scanned by repository owner; no third-party content or personal data.",
      "clean_gt_relpath": "gt/val-0003.png",
      "clean_gt_sha256": "<64-hex>",
      "capture_relpath": "captures/cap-0001.jpg",
      "capture_sha256": "<64-hex>"
    }
  ]
}
```

## 4. 監査・評価コマンド

```sh
# 1. 台帳スキーマ・配置場所・SHA-256 監査
PYTHONPATH=research/doc-restoration uv run --no-project --with numpy --with pillow \
  python -m docres.cli real-capture audit --data-dir eval-local/real-capture

# 2. 合成 test とは別表で評価
PYTHONPATH=research/doc-restoration uv run --no-project --with numpy --with pillow \
  python -m docres.cli real-capture eval \
  --data-dir eval-local/real-capture \
  --out /tmp/docres-real-capture-report \
  --cli /path/to/doc-restoration \
  --models-dir /path/to/v0.1.0-release-assets
```

## 5. 位置合わせの限界

`align_capture_to_gt` は GT 寸法へのリサイズと整数並進探索（`max_shift=8` px 既定）のみを行う。スマートフォン撮影で大きな射影歪みや回転がある場合は、事前に手動または透視補正してから台帳に登録すること。
