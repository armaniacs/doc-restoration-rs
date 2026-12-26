# `pdfukei` 連携ガイド（`doc-restoration = "=0.3.0"`）

本書は、外部 Rust アプリケーション（特に `pdfukei` 0.10.0 以降）が、独立クレート `doc-restoration` を純 Rust・オフライン既定・モデルストア分離のまま安全に利用するための手順をまとめます。`pdfukei` 0.9.9 では導入しません。

対応実装例: [`crates/doc-restoration/examples/pdfukei_adapter.rs`](../crates/doc-restoration/examples/pdfukei_adapter.rs)

## 1. 依存関係（exact pin・純 Rust 維持）

`doc-restoration` は `pdfukei` / PDF / CLI / GUI に依存せず、既定 feature の `tract`（`tract-onnx = "=0.23.11"`）で純 Rust 推論を提供します。`orono-tiny` の連携方針と同様に、exact pin で依存を追加してください。

```toml
[dependencies]
doc-restoration = "=0.3.0"
```

- `ort` / `onnxruntime` / `opencv` などのネイティブ推論ランタイム feature は提供していません（既定・任意ともに純 Rust）。`pdfukei` の `tests/guards/architecture_guard.rs` と整合します。
- `download` feature は将来のオプトイン取得用プレースホルダ（現在 no-op）です。`pdfukei` 側では既定のまま（オフライン、暗黙通信なし）で利用してください。
- 最小構成（古典復元・マニフェスト検証のみ）が必要な場合は `default-features = false` を利用できます。

```toml
[dependencies]
doc-restoration = { version = "=0.3.0", default-features = false }
```

## 2. モデルストア分離と SHA-256 検証

学習済み ONNX モデルはクレート tarball および Git 管理に含めません。呼び出し側（`pdfukei`）が独自のモデルストア / キャッシュディレクトリを管理し、`ModelManifest::official()` に埋め込まれた固定メタデータ（サイズ・SHA-256・互換バージョン・固定 GitHub Release URL）を使って検証してください。

公式 v0.1.0 モデル一覧（ライセンス: `MIT OR Apache-2.0`）:

| model id | ファイル名 | 倍率 | tile / overlap | サイズ (B) | 推奨領域 | SHA-256 |
| --- | --- | --- | --- | ---: | --- | --- |
| `text-first-1x-aux-v0.1.0` | `doc-restoration-1x-auxmask-v0.1.0.onnx` | `X1` | `256 / 16` | `725538` | `full-page` | `dad50eb51f14df1abb795850140b6a7fddeffc5e716d44366444c398fc56995e` |
| `text-first-2x-t128-v0.1.0` | `doc-restoration-2x-textfirst-t128-v0.1.0.onnx` | `X2` | `128 / 16` | `567351` | `text-first` | `65cd0e2a8b2a9dcf2b853e21c089ce4304ea7fd6e5568fe0fd7cbb9a043401f3` |
| `text-first-2x-t256-v0.1.0` | `doc-restoration-2x-textfirst-t256-v0.1.0.onnx` | `X2` | `256 / 16` | `567379` | `text-first` | `8fb59ef0aea9ee87bfa1d8ffea1b00acfd18a04bc9e943ef6b512d810aede45d` |

配布 URL（リリース `v0.1.0` 公開後に有効化）:
- `https://github.com/armaniacs/doc-restoration-rs/releases/download/v0.1.0/<filename>`

オフライン検証ルール（ライブラリ実装済み）:
1. `ModelManifest::official()?` で内蔵マニフェスト（`schema_version = 1`）を検証する。
2. `entry.to_model_spec_in_dir(model_dir)?` を呼び出し、以下をネットワーク通信なしで検証する:
   - `min_crate_version <= env!("CARGO_PKG_VERSION")`
   - ファイル名のパストラバーサル拒否（`.onnx` のみ、`/`・`\`・`..` 不可）
   - 実ファイルの存在・サイズ完全一致・SHA-256 完全一致
3. 欠落・破損・改ざん・バージョン不一致時は `RestorationError::ModelLoadError` を明示返却する（パニックや暗黙ダウンロードを行わない）。
4. `to_model_spec_in_dir` / `to_model_spec_from_bytes` は検証済みバイト列を `ModelSource::VerifiedBytes` として返す。`Restorer` は初回解決時にモデルを 1 回だけ検証してセッションに固定し、以降のページでは再読込・再ハッシュせず、モデルと最適化プランを再利用する。同じ `Restorer` セッション中は元ファイルが差し替えられても検証済みバイト列を使い続ける（新規 `Restorer` では再検証する）。

## 3. 薄いアダプタ設計（推奨パターン）

`pdfukei` 側では推論ロジックや前処理・保護マスクを複製せず、共有アプリ層に薄いアダプタのみを置きます。

```rust
use std::path::Path;
use std::sync::Arc;
use doc_restoration::{
    ModelManifest, RegionPolicy, RestorationError, RestorationMethod, RestoreRequest,
    Restorer, RestorerConfig, TextRegionConfig,
};
use image::DynamicImage;

pub struct DocRestorationAdapter {
    restorer: Arc<Restorer>,
    request: RestoreRequest,
}

impl DocRestorationAdapter {
    pub fn load_official(
        model_dir: &Path,
        model_id: &str,
        full_page: bool,
    ) -> Result<Self, RestorationError> {
        let manifest = ModelManifest::official()?;
        let entry = manifest.get(model_id).ok_or_else(|| {
            RestorationError::ModelLoadError(format!("unknown model id: {model_id}"))
        })?;
        let spec = entry.to_model_spec_in_dir(model_dir)?;
        let restorer = Arc::new(Restorer::new(RestorerConfig {
            threads: 0,
            use_plan_cache: true,
            ..RestorerConfig::default()
        })?);
        restorer.warmup(&spec)?;
        let region = if full_page {
            RegionPolicy::FullPage
        } else {
            RegionPolicy::TextPrioritized(TextRegionConfig::default())
        };
        Ok(Self {
            restorer,
            // 既定は BackgroundPolicy::WhitenPaper。原紙の色を残す場合は
            // .with_background(BackgroundPolicy::KeepOriginal) を付ける。
            request: RestoreRequest::new(
                spec.scale,
                RestorationMethod::OnnxModel(spec),
                region,
            ),
        })
    }

    pub fn restore_pages(&self, pages: &[DynamicImage]) -> Vec<Result<DynamicImage, RestorationError>> {
        self.restorer
            .restore_batch(pages, &self.request, |_done, _total| {})
            .into_iter()
            .map(|r| r.map(|ok| ok.image))
            .collect()
    }
}
```

## 4. 領域ポリシー・倍率の推奨使い分け

- **文字中心 + 写真・濃網掛け混在のページ**: `RegionPolicy::TextPrioritized(TextRegionConfig::default())`（`estimate_halftone_guard` と `clamp_invented_chroma` が自動適用され、濃網掛けの黒潰れやモノクロ文字の色転びを防止）
- **強い照明ムラごと紙地を白く整えたいページ（1x）**: `text-first-1x-aux-v0.1.0` + `RegionPolicy::FullPage`
- **CLI / バッチ速度優先の 2x 超解像**: `text-first-2x-t128-v0.1.0`（GUI 互換 `tile_size = 256` が必要な場合のみ `text-first-2x-t256-v0.1.0`）
- **PDF 出力時の注意**: `ScaleMode::X2` で画素数が縦横 2 倍になる場合も、PDF の `MediaBox`（物理寸法 pt）は元ページ値を維持すること。
- **既定動作の保護**: `pdfukei` で復元オプションが未指定のときは、`doc-restoration` を呼び出さず既存出力 PDF との完全一致を維持すること。

## 5. PBI-26（`pdfukei` 0.10.0 以降）着手前チェックリスト

- [x] オーナーによる GitHub Release `v0.1.0` への 3 ONNX + `SHA256SUMS.txt` アップロード完了（[`docs/release-checklist.md`](release-checklist.md)）
- [x] オーナーによる crates.io への `doc-restoration = "=0.2.0"` publish 完了（GitHub Release `v0.2.0` 作成済み・公式モデル `v0.1.0` 互換）
- [ ] `pdfukei` 側で `doc-restoration = "=0.3.0"` を追加し、`orono_model_store.rs` と同型のモデルストアを実装
- [ ] `pdfukei` 側で `RUSTC_WRAPPER="" make ci`（`architecture_guard.rs` を含む）および GUI 変更時は `make e2e-app` が全緑
- [ ] 評価結果と制約の確認: [`docs/eval/2026-12-26-v0.3.0-eval-and-bench.md`](eval/2026-12-26-v0.3.0-eval-and-bench.md) / [`docs/eval/2026-12-25-v0.2.0-eval-and-bench.md`](eval/2026-12-25-v0.2.0-eval-and-bench.md) / [`docs/eval/2026-12-24-v0.1.0-eval-and-bench.md`](eval/2026-12-24-v0.1.0-eval-and-bench.md)
