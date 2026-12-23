# v0.1.0 リリースチェックリスト（オーナー手動手順）

本リポジトリのエージェント作業は、`cargo package --locked` および `cargo publish --dry-run --locked` の検証完了までで停止しています。以下の公開操作は **オーナー確認のうえ手動で実行** してください。

## 1. 事前確認

- `main` ブランチが最新かつ CI（Linux / macOS / Windows）が全緑であること
- crates.io でクレート名 `doc-restoration` の空き・所有権を確認すること
  ```sh
  cargo search doc-restoration --limit 5
  ```
- ローカルにステージング済みのモデル資産のチェックサムを再確認すること
  ```sh
  cd /tmp/docres-pbi37c/release-assets
  shasum -a 256 -c SHA256SUMS.txt
  ```
  期待ファイル:
  - `doc-restoration-1x-auxmask-v0.1.0.onnx` (`725538` B)
  - `doc-restoration-2x-textfirst-t128-v0.1.0.onnx` (`567351` B)
  - `doc-restoration-2x-textfirst-t256-v0.1.0.onnx` (`567379` B)
  - `SHA256SUMS.txt`

## 2. タグ作成と GitHub Release `v0.1.0` のモデル資産アップロード

`crates/doc-restoration/manifest.json` のダウンロード URL は `v0.1.0` リリースを指しています。crates.io publish 前後に必ずアセットをアップロードし、URL 到達性とハッシュを確認してください。

```sh
git checkout main
git pull --ff-only
git tag -a v0.1.0 -m "doc-restoration v0.1.0"
git push origin v0.1.0

gh release create v0.1.0 \
  --title "doc-restoration v0.1.0" \
  --notes "Initial release of pure-Rust doc-restoration library and v0.1.0 official text-first 1x/2x ONNX models (MIT OR Apache-2.0)." \
  /tmp/docres-pbi37c/release-assets/doc-restoration-1x-auxmask-v0.1.0.onnx \
  /tmp/docres-pbi37c/release-assets/doc-restoration-2x-textfirst-t128-v0.1.0.onnx \
  /tmp/docres-pbi37c/release-assets/doc-restoration-2x-textfirst-t256-v0.1.0.onnx \
  /tmp/docres-pbi37c/release-assets/SHA256SUMS.txt
```

公開後の URL 到達性とハッシュ検証例:

```sh
curl -fsSL https://github.com/armaniacs/doc-restoration-rs/releases/download/v0.1.0/SHA256SUMS.txt
```

## 3. crates.io 初回 publish

```sh
RUSTC_WRAPPER="" cargo package -p doc-restoration --list --locked
RUSTC_WRAPPER="" cargo publish -p doc-restoration --dry-run --locked
# 内容確認後、実際に公開:
RUSTC_WRAPPER="" cargo publish -p doc-restoration --locked
```

## 4. Trusted Publishing の設定（推奨）

- crates.io のクレート設定画面で、GitHub リポジトリ `armaniacs/doc-restoration-rs` のリリースワークフロー向けに Trusted Publishing を登録する
- 以降のバージョン公開は手動トークンを置かずに OIDC 経由で行う

## 5. `pdfukei` 側（PBI-26、0.10.0 以降）への引き継ぎ

- `crates/doc-restoration/manifest.json` と [`docs/pdfukei-integration.md`](pdfukei-integration.md) を参照し、`pdfukei` に `doc-restoration = "=0.1.0"` を追加して統合を進める
- 公開後のモデル資産 URL から取得して SHA-256 検証が通ることを確認してから `pdfukei` の PR をマージする
