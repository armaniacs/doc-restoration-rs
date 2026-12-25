# PBI-25 結果メモ: 独立 Rust ライブラリ `doc-restoration` v0.1.0 公開仕上げ

実施日: 2026-12-24

## 結論

PBI-37（PBI-37c）がオーナー実スキャン目視 `go` で完了したことを受け、独立リポジトリ `armaniacs/doc-restoration-rs` 内の純 Rust クレート `doc-restoration` v0.1.0 について、**公開準備（`cargo package --locked` / `cargo publish --dry-run --locked` 検証まで）を完了** した。

- 実 `cargo publish`、Git タグ作成、GitHub Release 作成・モデルアセットアップロードはオーナー確認後に手動実行する（[`docs/release-checklist.md`](../../docs/release-checklist.md)）。
- 別リポジトリ `pdfukei` の製品コードは変更していない。

## 成果物

1. **公式モデルマニフェスト API と内蔵 JSON**
   - `crates/doc-restoration/manifest.json`（スキーマ v1、v0.1.0 の 3 モデル、サイズ・SHA-256・`MIT OR Apache-2.0`・固定 GitHub Release URL・学習来歴）
   - `crates/doc-restoration/src/manifest.rs`（`ModelManifest` / `ModelEntry` / `MANIFEST_SCHEMA_VERSION` / `OFFICIAL_MANIFEST_JSON`）
   - 検証項目: スキーマ版、ID 一意性、`.onnx` 安全ファイル名（`/`・`\`・`..` 拒否）、タイル/overlap 範囲、opset、サイズ > 0、64 桁 hex SHA-256、HTTPS 固定 URL、semver 互換（`min_crate_version <= env!("CARGO_PKG_VERSION")`）
   - 暗黙のネットワーク通信なし（`to_model_spec_in_dir` / `to_model_spec_from_bytes` でサイズ・SHA-256 を検証）
   - `crates/doc-restoration/src/onnx.rs`: `compute_sha256_hex` を `--no-default-features` 時も利用可能に整理
2. **パッケージ衛生・法的ファイル同梱・ガード強化**
   - `crates/doc-restoration/Cargo.toml`: `semver = "1"`, `serde_json = "1"`, `documentation`, `exclude` 強化（`*.onnx`, `*.pt`, `*.pth`, `*.safetensors` を明示除外）
   - `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE` を `crates/doc-restoration/` へ同梱（`NOTICE` に別配布モデル来歴・SHA-256 を追記）
   - `crates/doc-restoration/tests/pure_rust_guard.rs`: unpack 済みパッケージ内でも動作するよう改善し、法的ファイル 3 点の一致確認と `ModelManifest::official()` 権利衛生テストを追加
3. **サンプル・ベンチ・オプトイン実モデル E2E**
   - `crates/doc-restoration/examples/pdfukei_adapter.rs`（`pdfukei` 非依存、`Arc<Restorer>` + `ModelManifest::official()` + `warmup` + `restore_batch`、`--demo-classical` 対応）
   - `crates/doc-restoration/examples/bench_a4.rs`（A4 150 DPI 合成ページ、`/usr/bin/time -l` 単独計測用 `--only`）
   - `crates/doc-restoration/tests/restoration_e2e.rs`: `DOCRES_TEST_MODEL_DIR` 指定時のみ公式 3 モデルを検証・推論する `bdd_opt_in_official_manifest_real_models_e2e` を追加、`--no-default-features` 時の `UnsupportedFeature` 期待値を整合
4. **ドキュメント・CI**
   - [`docs/pdfukei-integration.md`](../../docs/pdfukei-integration.md)（exact pin `doc-restoration = "=0.1.0"`・モデルストア分離・推奨アダプタ）
   - [`docs/eval/2026-12-24-v0.1.0-eval-and-bench.md`](../../docs/eval/2026-12-24-v0.1.0-eval-and-bench.md)（`val`、`--unseal-test`、A4 150 DPI ベンチ、制限）
   - [`docs/release-checklist.md`](../../docs/release-checklist.md)（オーナー手動公開手順）
   - `README.md`, `CHANGELOG.md`, `SECURITY.md`, `NOTICE` 更新
   - `.github/workflows/ci.yml`: Linux CI に `--no-default-features` テスト、`--examples`、`pdfukei_adapter --demo-classical`、`cargo package -p doc-restoration --list --locked` 監査（モデル重み/評価データ非同梱・法的ファイル/マニフェスト同梱）、`cargo package -p doc-restoration --locked` を追加

## ローカル検証結果（抜粋）

- オプトイン実モデル E2E（`DOCRES_TEST_MODEL_DIR=/tmp/docres-pbi37c/release-assets`）: **6/6 passed**（公式 3 モデル全件 `warmup` + `restore_image` 緑）
- `pdfukei_adapter --demo-classical`: 緑（`128x64 scale=X1`）
- `pdfukei_adapter --model-id text-first-2x-t128-v0.1.0`: 緑（`256x128 scale=X2`）
- `--no-default-features`: unit `28/28`, `pure_rust_guard` `4/4`, `restoration_e2e` `4/4`, doctest `1/1`, `--examples` 緑
- A4 150 DPI ベンチマーク（Apple M1, 16 GB, `--release`, `runs=3` 中央値）:
  - `classical-1x` (`1240x1754`): `242.97 ms` / RSS `99.55 MB`
  - `classical-2x` (`620x877 -> 1240x1754`): `157.34 ms` / RSS `98.16 MB`
  - `text-first-1x-aux-v0.1.0` (`1240x1754`): `2833.88 ms` (`fp`) / `2988.54 ms` (`tf`) / RSS `244.58～246.80 MB`
  - `text-first-2x-t128-v0.1.0` (`620x877 -> 1240x1754`): `919.17 ms` (`fp`) / `972.49 ms` (`tf`) / RSS `175.48～181.95 MB`
  - `text-first-2x-t256-v0.1.0` (`620x877 -> 1240x1754`): `1025.83 ms` (`tf`) / RSS `262.44 MB`
- コミット後のクリーンツリー検証（`make ci`、`cargo fmt/clippy/test --workspace`、`cargo package -p doc-restoration --list --locked`、`cargo package -p doc-restoration --locked`、`cargo publish -p doc-restoration --dry-run --locked`、3-OS CI）は PR 実行結果を参照。

## ステージング済み公式モデル（Git 外: `/tmp/docres-pbi37c/release-assets/`）

| ファイル名 | サイズ (B) | SHA-256 |
| --- | ---: | --- |
| `doc-restoration-1x-auxmask-v0.1.0.onnx` | 725,538 | `dad50eb51f14df1abb795850140b6a7fddeffc5e716d44366444c398fc56995e` |
| `doc-restoration-2x-textfirst-t128-v0.1.0.onnx` | 567,351 | `65cd0e2a8b2a9dcf2b853e21c089ce4304ea7fd6e5568fe0fd7cbb9a043401f3` |
| `doc-restoration-2x-textfirst-t256-v0.1.0.onnx` | 567,379 | `8fb59ef0aea9ee87bfa1d8ffea1b00acfd18a04bc9e943ef6b512d810aede45d` |

## PBI-26（`pdfukei` 0.10.0 以降）着手可否

- **READY（`doc-restoration = "=0.1.0"` crates.io 公開・GitHub Release `v0.1.0` 作成済み）**
- リポジトリ URL: `https://github.com/armaniacs/doc-restoration-rs`（リポジトリが `PRIVATE` の場合は、匿名 `curl` での Release アセット取得には `PUBLIC` 化が必要）
- 公開クレート名・exact pin: `doc-restoration = "=0.1.0"`（`pubtime`: `2026-12-23T22:45:20Z`）
- 参照ドキュメント: [`docs/pdfukei-integration.md`](../../docs/pdfukei-integration.md)
- 公開手順: [`docs/release-checklist.md`](../../docs/release-checklist.md)
- 注記: 別リポジトリ `pdfukei` 側の `RUSTC_WRAPPER="" make ci` 実行は本リポジトリ作業スコープ外のため未実施（`pdfukei` は変更していない）。

## `v0.1.0` 公開確認と `make release` 一発化（2026-12-24 追記）

- **crates.io 公開確認**: `index.crates.io` および `cargo search doc-restoration --limit 3` で `doc-restoration = "0.1.0"`（`yanked: false`, `rust_version: "1.80"`, `pubtime: 2026-12-23T22:45:20Z`）を確認。
- **GitHub Release 確認**: `gh release view v0.1.0` で 4 アセット（`doc-restoration-1x-auxmask-v0.1.0.onnx` `725538` B、`doc-restoration-2x-textfirst-t128-v0.1.0.onnx` `567351` B、`doc-restoration-2x-textfirst-t256-v0.1.0.onnx` `567379` B、`SHA256SUMS.txt` `329` B）の登録を確認。
- **一発リリース自動化**: `scripts/release.sh`（bash 3.2 互換・`python3` 標準ライブラリのみ・冪等）と `Makefile` ターゲット（`make release-check` / `make release` / `make package-check`）を追加し、今後のリリースを手作業不要化。
