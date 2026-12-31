# リリースチェックリスト（`make` 一発化）

`scripts/release.sh` と `Makefile` により、事前検査・パッケージ監査・タグ作成/push・GitHub Release 作成/アセットアップロード・crates.io publish を **1 コマンド** で冪等に実行できます。

`v0.1.0`（2026-12-24）・`v0.1.1`（2026-12-24）・`v0.2.0`（2026-12-25）・`v0.3.0`（2026-12-26）・`v0.4.0`（2026-12-29）・`v0.4.1`（2026-12-30）・`v0.4.2`（2026-12-31）・`v0.4.3`（2027-01-01）を公開済みです。公式 ONNX モデル 3 本 + `SHA256SUMS.txt` は GitHub Release `v0.1.0` に同梱され、`v0.4.3` まで互換維持しています。

## 1. 標準手順（今後のリリース）

### モデル更新を伴うリリース

```sh
# 1. ドライラン検証（タグ・Release・crates.io を変更しない）
make release-check ASSETS_DIR=/path/to/release-assets

# 2. 本番リリース（事前検査 -> タグ -> GitHub Release -> crates.io publish）
make release ASSETS_DIR=/path/to/release-assets
```

### クレートのみのパッチリリース（モデル更新なし）

```sh
make release-check
make release
```

### パッケージ内容監査のみ

```sh
make package-check
```

## 2. 主なオプション（Make 変数）

| 変数 | 説明 |
| --- | --- |
| `ASSETS_DIR` | `crates/doc-restoration/manifest.json` に記載の ONNX モデル配置ディレクトリ（サイズ・SHA-256 検証、`SHA256SUMS.txt` 自動生成） |
| `RELEASE_NOTES` | GitHub Release の説明文（未指定時は `--generate-notes`） |
| `SKIP_GH=1` | GitHub Release 作成・アップロード・検証をスキップ |
| `SKIP_CRATES=1` | crates.io チェック・publish をスキップ |
| `ALLOW_BRANCH=1` | `main` 以外での実行を許可（PR ブランチでのドライラン検証用） |
| `ALLOW_DIRTY=1` | 未コミット変更ありでの実行を許可（`make release-check` 専用） |

## 3. リリーススクリプトの安全ガード・冪等性

- 実行前に `cargo fmt --check`・`cargo clippy --all-targets -- -D warnings`・`cargo test`・`cargo test --doc`・CP932 文書検査・`cargo package --list --locked`（重み/評価データ非同梱・法的ファイル/マニフェスト同梱）・`cargo package --locked`・`cargo publish --dry-run --locked` を必須化します。
- 本番 `make release` ではクリーンな `main` かつ `HEAD == origin/main` を要求します。
- 既存タグ（`HEAD` と同一コミット確認）、既存 GitHub Release アセット（不足分のみアップロード）、crates.io 公開済みバージョンはすべてスキップされるため、途中失敗後の再実行が安全です。
- 公開後検証は `gh release view` / `gh release download` を使用するため、`PRIVATE` リポジトリでも動作します。

## 4. 公開状況と注意点

- crates.io:
  - `doc-restoration = "0.1.0"`（公開済み、2026-12-23T22:45:20Z）
  - `doc-restoration = "0.1.1"`（公開済み、2026-12-24）
  - `doc-restoration = "0.2.0"`（公開済み、2026-12-25。図版保護つき印刷向け紙地白化 `BackgroundPolicy::WhitenPaper` 既定）
  - `doc-restoration = "0.3.0"`（公開済み、2026-12-26。実使用マスク公開 `used_mask`・文書セッション・GUI キャッシュ刷新・ONNX 検証セッション固定）
  - `doc-restoration = "0.4.0"`（公開済み、2026-12-29。古典パイプライン 1x -23.0% / 2x -54.7%）
  - `doc-restoration = "0.4.1"`（公開済み、2026-12-30。GUI e2e smoke の負荷時タイムアウト対策）
  - `doc-restoration = "0.4.2"`（公開済み、2026-12-31。`profile` feature と `bench_a4 --stages` / `--hash`、1x 恒等 BilinearMap fast path。出力は v0.4.1 と画素完全一致）
  - `doc-restoration = "0.4.3"`（公開済み、2027-01-01。CLI/GUI の WebP 入出力・`--webp-quality` と古典パイプライン高速化 PBI-51/52。出力は v0.4.2 と画素完全一致）
- GitHub Release（リポジトリは `PUBLIC` 公開済み）:
  - `https://github.com/armaniacs/doc-restoration-rs/releases/tag/v0.4.3`（クレートのみ更新・公式モデル互換）
  - `https://github.com/armaniacs/doc-restoration-rs/releases/tag/v0.4.2`（クレートのみ更新・公式モデル互換）
  - `https://github.com/armaniacs/doc-restoration-rs/releases/tag/v0.4.1`（クレートのみ更新・公式モデル互換）
  - `https://github.com/armaniacs/doc-restoration-rs/releases/tag/v0.4.0`（クレートのみ更新・公式モデル互換）
  - `https://github.com/armaniacs/doc-restoration-rs/releases/tag/v0.3.0`（クレートのみ更新・公式モデル互換）
  - `https://github.com/armaniacs/doc-restoration-rs/releases/tag/v0.2.0`（クレートのみ更新・公式モデル互換）
  - `https://github.com/armaniacs/doc-restoration-rs/releases/tag/v0.1.0`（公式モデル 3 本 + `SHA256SUMS.txt`）
    - `doc-restoration-1x-auxmask-v0.1.0.onnx` (`725538` B)
    - `doc-restoration-2x-textfirst-t128-v0.1.0.onnx` (`567351` B)
    - `doc-restoration-2x-textfirst-t256-v0.1.0.onnx` (`567379` B)
    - `SHA256SUMS.txt` (`329` B)
- **補足**: `PRIVATE` リポジトリの場合は認証なしの `curl` で GitHub Release アセットを取得できませんが、本リポジトリは `PUBLIC` のため匿名取得が可能です（`gh` 認証経由でも取得可能）。

## 5. Trusted Publishing の設定（推奨）

- crates.io のクレート設定画面で、GitHub リポジトリ `armaniacs/doc-restoration-rs` のリリースワークフロー向けに Trusted Publishing を登録する
- 以降のバージョン公開は手動トークンを置かずに OIDC 経由で行う

## 6. `pdfukei` 側（PBI-26、0.10.0 以降）への引き継ぎ

- `crates/doc-restoration/manifest.json` と [`docs/pdfukei-integration.md`](pdfukei-integration.md) を参照し、`pdfukei` に `doc-restoration = "=0.3.0"` を追加して統合を進める
- 公開後のモデル資産 URL（または認証済み `gh` 取得）で SHA-256 検証が通ることを確認してから `pdfukei` の PR をマージする
