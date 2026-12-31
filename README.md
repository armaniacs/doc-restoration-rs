# doc-restoration-rs

スキャンされた日本語文書（入試問題など、読めるが薄くぼやっとした文字を含む PDF・JPEG・PNG・WebP）を、**人間の目で見て本番の印刷物のようにくっきり近づける**ための、権利クリーンな文書復元・超解像ツール群です。独立 Rust ライブラリ `doc-restoration` に加え、仕上がりをその場で比較・判断できる **CLI と Tauri v2 デスクトップ GUI** を同梱します。

> 現在のステータス: **`v0.4.3` 公開済み（crates.io `doc-restoration = "=0.4.3"`・GitHub Release `v0.4.3` / 公式モデル `v0.1.0`）**。純 Rust ライブラリ `doc-restoration`（図版保護つき印刷向け紙地白化 `BackgroundPolicy::WhitenPaper` 既定）、CLI `doc-restoration-cli`、Tauri v2 目視評価 GUI `doc-restoration-gui`、および権利クリーンな 1x/2x 公式モデル（PBI-37c、実スキャン目視 `go` 承認済み）が揃っています。v0.4.0 で古典パイプラインを 1x -23.0% / 2x -54.7% に高速化し、v0.4.1 で GUI e2e smoke の負荷時タイムアウトを対策、v0.4.2 でステージ内訳の恒久計測（`profile` feature と `bench_a4 --stages` / `--hash`）と 1x 恒等 BilinearMap fast path を追加しました。v0.4.3 では CLI/GUI に WebP 入出力対応（`--webp-quality`、既定 90）を追加し、古典パイプラインをさらに高速化（dilate 小半径のベクトル化可能化と despeckle 背景推定の再利用、1x 中央値 98.4ms -> 80.5ms、出力は v0.4.2 と完全一致）しました。リリースは `make release-check` / `make release`（[docs/release-checklist.md](docs/release-checklist.md)）で一発実行できます。

## 目的と方針

- **人間目視主軸・OCR は副次的**: 目指すのは「本番の印刷物のようにくっきり・はっきりした文字」です。OCR 認識率の向上は副次的な恩恵と位置づけ、ラウンド 1 の OCR・字形忠実度（H3）・保護指標は、字形破綻や図版劣化を自動検知する安全ガードとして活用します
- **文字優先（Text-First）と図版保護**: 文字領域と非文字領域（写真・図版・網掛け・余白）をソフトマスクで分離してフェザー合成し、文字はくっきり整えつつ図版や写真の不自然な破綻を防ぎます。誤読の焼き付きリスクがあるテキスト条件付き生成・再描画は採用しません
- **1x 復元と 2x 超解像の両対応**: 同一解像度での鮮鋭化・濃淡復元（1x）と、低解像度スキャンの高精細化（2x 超解像）の両方を扱い、PDF 出力では 2x 時も元の物理ページ寸法（pt）を維持して実効解像度を 2 倍にします
- **CLI と GUI を同梱**: PDF・JPEG・PNG・WebP を読み込み、原本・古典処理・1x/2x モデル・文字優先/全頁一様をスライダー分割・並列表示・マスクオーバーレイ・物理座標同期ズームで直接見比べられる CLI（`doc-restoration-cli`）と Tauri v2 デスクトップ GUI（`doc-restoration-gui`）を同梱します
- **独立 Rust ライブラリと `pdfukei` 連携**: コア推論ライブラリ `crates/doc-restoration` は `pdfukei` や PDF/CLI/GUI に依存しない純 Rust クレート（`MIT OR Apache-2.0`、モデル重みは tarball 外・固定 URL/SHA-256）として公開します。`pdfukei` 側の製品統合（PBI-26）は [pdfukei リポジトリの PBI-26](https://github.com/armaniacs/pdfukei/blob/main/pbi/2026-12-20-26-backlog-pdfukei-learned-restoration-integration.md) で追跡し、**`pdfukei` 0.10.0 以降での利用を予定**します（0.9.9 には含めない）
- **論文・学会発表は任意**: 学会発表・論文・技術記事は主目的としません。利用可能な実装・評価基盤・ドキュメントを優先し、価値ある成果が得られた場合のみ任意で行います（PBI-27・ON HOLD）

## 構成（3 メンバ Cargo Workspace）

- `crates/doc-restoration`: 公開純 Rust ライブラリ（1x/2x 抽象、印刷物調古典処理、文字優先マスク・網掛け保護・フェザー合成、無彩色色転びクランプ、`ModelManifest` SHA-256 検証、`tract-onnx 0.23` 推論。`pdfukei`/PDF/CLI/GUI 非依存）
- `crates/doc-restoration-cli`: 共有アプリ層（純 Rust PDF/JPEG/PNG/WebP 入出力・オプション検証・進捗通知）＋ CLI バイナリ（`restore` / `compare` / `inspect`）
- `gui/src-tauri` + `gui/dist/`: Tauri v2 デスクトップ GUI（ゼロビルド Vanilla HTML/CSS/ES Modules、Node/npm 不使用）
- `research/doc-restoration/`: Python 研究コード・合成データ生成・学習・自動安全ガード評価（隔離維持）

## ドキュメント

- [人間目視主軸・文字優先・CLI/GUI 同梱 設計書（2026-12-23・現行正本）](docs/superpowers/specs/2026-12-23-human-centric-text-first-restoration-design.md)
- [`pdfukei` 連携ガイド（exact pin / モデルストア分離）](docs/pdfukei-integration.md)
- [v0.3.0 評価・ベンチマーク記録（A4 150 DPI 実測・内部改善）](docs/eval/2026-12-26-v0.3.0-eval-and-bench.md)
- [v0.2.0 評価・ベンチマーク記録（紙地白化・A4 150 DPI 実測）](docs/eval/2026-12-25-v0.2.0-eval-and-bench.md)
- [v0.1.0 評価・ベンチマーク記録（`--unseal-test` / A4 150 DPI 基準）](docs/eval/2026-12-24-v0.1.0-eval-and-bench.md)
- [v0.2.0-rc マルチスケール 2x 候補評価（v0.3.0 候補・未昇格）](docs/eval/2026-12-25-v0.2.0-rc-2x-multiscale-eval.md)
- [リリースチェックリスト（`make` 一発化）](docs/release-checklist.md)
- [紹介サイト（GitHub Pages）](https://armaniacs.github.io/doc-restoration-rs/)（`site/` を `.github/workflows/pages.yml` で公開）
- [PBI 台帳](pbi/README.md) / [研究ラウンド台帳](pbi/2026-12-20-00-backlog-license-clean-document-restoration-research.md)
- [研究開発計画（2026-12-20・ラウンド 1 記録）](docs/superpowers/specs/2026-12-20-license-clean-document-restoration-research-plan.md)
- [PBI-37 結果メモ（1x/2x 文字優先モデル・PBI-37b/c・目視 go）](pbi/archive/2026-12-23-37-backlog-print-like-1x-2x-text-first-model-results.md)
- [PBI-24 結果メモ（ラウンド 1 本評価）](pbi/archive/2026-12-20-24-backlog-document-restoration-full-evaluation-results.md)
- [調査メモ: 日本語文字超解像とRust実装調査](docs/research/日本語文字超解像とRust実装調査.md)（受領済みコメント。今後の調査の参考）
- [外部文献・ライセンス調査レポート（PBI-28）](docs/research/2026-12-20-external-literature-license-survey.md)

## Rust ライブラリ（`doc-restoration`）

### Cargo features

- `default = ["tract"]`: 純 Rust `tract-onnx = "=0.23.11"` によるタイル推論を有効化（`ort` / `onnxruntime` / OpenCV 非依存）
- `default-features = false`: 印刷物調古典復元・文字優先マスク・`ModelManifest` 検証のみ（ONNX 推論無効）
- `download`: 将来のオプトイン取得用プレースホルダ（現在 no-op。既定経路でネットワーク通信なし）

### ライブラリ API 例

```toml
[dependencies]
doc-restoration = "=0.3.0"
```

```rust
use doc_restoration::{
    BackgroundPolicy, ClassicalConfig, ModelManifest, RegionPolicy, RestorationMethod,
    RestoreRequest, Restorer, RestorerConfig, ScaleMode, TextRegionConfig,
};
use image::DynamicImage;

fn restore_example(img: &DynamicImage, model_dir: &std::path::Path) -> Result<DynamicImage, doc_restoration::RestorationError> {
    let restorer = Restorer::new(RestorerConfig::default())?;

    // 1. 古典復元（モデル不要・オフライン・既定で図版保護つき紙地白化）
    let _classical = restorer.restore_image(img, &RestoreRequest::new(
        ScaleMode::X2,
        RestorationMethod::Classical(ClassicalConfig::default()),
        RegionPolicy::TextPrioritized(TextRegionConfig::default()),
    ))?;

    // 2. 公式モデル（ローカルディレクトリ + SHA-256 検証・通信なし）
    let manifest = ModelManifest::official()?;
    let entry = manifest.get("text-first-2x-t128-v0.1.0").expect("official entry");
    let spec = entry.to_model_spec_in_dir(model_dir)?;
    restorer.warmup(&spec)?;
    let out = restorer.restore_image(img, &RestoreRequest::new(
        spec.scale,
        RestorationMethod::OnnxModel(spec),
        RegionPolicy::TextPrioritized(TextRegionConfig::default()),
    ).with_background(BackgroundPolicy::WhitenPaper))?;
    Ok(out.image)
}
```

`RestorationResult::used_mask` は実際にブレンドへ使われた文字マスク（`Option<GrayImage>`）を返します。`TextPrioritized` は使用マスク、`CustomMask` は渡したマスク、`FullPage` / `Original` / 安全フォールバック時は `None` です。CLI/GUI のプレビューもこの値を再利用するため、表示されるマスクと復元に使われたマスクが一致します。

ONNX モデルの検証は `Restorer` 内で初回解決時に 1 回だけ行われ、検証済みバイト列（`Arc<Vec<u8>>`）がセッションに固定されます。以降のページはファイルを再読込・再ハッシュせず、検証済みモデルと最適化プラン（`sha256` + `tile_size` + `scale` ごとに単一フライトで構築）を再利用します。同じ `Restorer` セッション中に元ファイルが差し替えられても検証済みバイト列を使い続けます（新しい `Restorer` では再検証されます）。`ModelManifest::to_model_spec_in_dir` / `to_model_spec_from_bytes` は検証済みバイト列を `ModelSource::VerifiedBytes` として返すため、`Restorer` 側で再読込・再ハッシュしません。

### 公式 v0.1.0 モデル資産（クレート tarball 外・別配布）

学習済み ONNX モデルは Git や crates.io tarball に含まれません。`crates/doc-restoration/manifest.json` に固定 URL・サイズ・SHA-256 を記録し、GitHub Release `v0.1.0` から別配布します（ライセンス: `MIT OR Apache-2.0`）。

| model id | ファイル名 | 倍率 | tile | サイズ (B) | 推奨領域 | A4 150 DPI 中央値 (M1) | max RSS |
| --- | --- | --- | ---: | ---: | --- | ---: | ---: |
| `text-first-1x-aux-v0.1.0` | `doc-restoration-1x-auxmask-v0.1.0.onnx` | `X1` | 256 | 725,538 | `full-page` | 3005.5 ms (`fp`) / 3137.8 ms (`tf`) | 308 MB |
| `text-first-2x-t128-v0.1.0` | `doc-restoration-2x-textfirst-t128-v0.1.0.onnx` | `X2` | 128 | 567,351 | `text-first` | 979.3 ms (`fp`) / 1085.7 ms (`tf`) | 198 MB |
| `text-first-2x-t256-v0.1.0` | `doc-restoration-2x-textfirst-t256-v0.1.0.onnx` | `X2` | 256 | 567,379 | `text-first` | 1112.7 ms (`tf`) | 286 MB |

上表は `v0.3.0` 既定（`BackgroundPolicy::WhitenPaper`）の Apple M1 / 16 GB RAM での実測値です（2 セッション平均、`warmup` 1 回 + `runs=3` 中央値）。詳細・再現コマンド・`v0.2.0` 比較・制限は [docs/eval/2026-12-26-v0.3.0-eval-and-bench.md](docs/eval/2026-12-26-v0.3.0-eval-and-bench.md)、[docs/eval/2026-12-25-v0.2.0-eval-and-bench.md](docs/eval/2026-12-25-v0.2.0-eval-and-bench.md) および [docs/eval/2026-12-24-v0.1.0-eval-and-bench.md](docs/eval/2026-12-24-v0.1.0-eval-and-bench.md) を参照してください。

### 既知の制限

- 合成学習データは SIL OFL-1.1 の明朝・ゴシック 2 書体中心です。手書き・装飾書体・極端な二重劣化では狙いどおりに復元できない場合があります。
- 極端な二重劣化（`second-order-full` 相当）では `。` の中抜き潰れ（`。->、`）などの字形変化リスクが残るため、重要文書は目視確認を前提としてください。
- 単頁タイル推論は現在呼び出しスレッド上で逐次実行されます（`RestorerConfig::threads` は `restore_batch` の頁間並列度を制御）。

## ロードマップ

### ラウンド 2（現行主シーケンス: 器を先に立ち上げ、目視ループで磨く）

1. **PBI-34**: Cargo Workspace と純 Rust コアライブラリ `doc-restoration` の先行構築（1x/2x・印刷物調古典・文字優先マスク＋フェザー合成・ローカル ONNX）
2. **PBI-35**: 純 Rust PDF/JPEG/PNG/WebP パイプラインと CLI（`restore` / `compare` / `inspect`、2x 物理寸法維持 PDF 再構成）
3. **PBI-36**: Tauri v2 目視評価デスクトップ GUI（D&D・A/B 分割/並列/マスク表示・物理同期ズーム・書き出し・配布基盤）
4. **PBI-37**: 印刷物品質・文字優先の 1x/2x モデル再設計・学習・人間目視評価（OCR/H3/保護指標は自動安全ガードとして併用）
   - 連携拡張: **PBI-31**（文字優先領域検出の高度化・縦書き経路）、**PBI-32**（権利クリーンな実プリント→実スキャン目視評価セット）
5. **PBI-25（公開仕上げ）**: 目視主判定＋安全ガード通過後の crates.io 公開・公式モデルマニフェスト・ベンチ・`pdfukei` 連携仕上げ
6. **PBI-26（`pdfukei` 側・`pdfukei` 0.10.0 以降）**: `pdfukei` の独立ライブラリ依存・統合
7. **任意**: **PBI-33**（推論バックエンド比較、低優先）、**PBI-27**（研究成果の発信、ON HOLD）

### 次期目標（次期モデル候補）

- 未昇格の `v0.2.0-rc` マルチスケール 2x 候補（[docs/eval/2026-12-25-v0.2.0-rc-2x-multiscale-eval.md](docs/eval/2026-12-25-v0.2.0-rc-2x-multiscale-eval.md)）の目視判定と、保護領域 PSNR・網掛け粒状感を両立させる再学習
- `hal-utokyo/Manga109-s` 承認取得後のゼロショット外部ベンチマーク実測（PBI-38 継続）

### ラウンド 1（完了・基盤資産として維持）

- **PBI-21**（合成ベンチマーク）、**PBI-22**（評価ハーネス）、**PBI-23**（軽量 1x 試作）、**PBI-24**（OCR 基準本評価・候補 `w24aug` 不採用）、**PBI-28**（外部文献・ライセンス一次調査）、**PBI-29**（二次劣化と sinc）、**PBI-30**（構造系補助損失アブレーション）

## 使い方（ソースビルド）

```sh
# CLI（純 Rust・WebView 非依存。既定で印刷向け紙地白化 ON、原紙の色を残す場合は --no-whiten-bg）
cargo run -p doc-restoration-cli -- inspect path/to/input.pdf
cargo run -p doc-restoration-cli -- restore path/to/input.pdf -o out-2x.pdf --scale 2x --method classical --region text-first
cargo run -p doc-restoration-cli -- restore path/to/input.pdf -o out-kept.pdf --scale 2x --method classical --region text-first --no-whiten-bg
cargo run -p doc-restoration-cli -- restore path/to/input.webp -o out.webp --webp-quality 90 --scale 1x --method classical --region text-first
cargo run -p doc-restoration-cli -- compare path/to/input.pdf -o compare-out --methods original,classical --scale 1x

# デスクトップ GUI（Tauri v2・ゼロビルド gui/dist/）
cargo run -p doc-restoration-gui
./scripts/build-macos-app.sh   # macOS .app バンドル（dist/doc-restoration.app）

# リリース（事前検査・パッケージ監査・タグ・GitHub Release・crates.io publish）
make release-check ASSETS_DIR=/path/to/release-assets
make release ASSETS_DIR=/path/to/release-assets   # クレートのみ更新時は ASSETS_DIR 不要
```

### OS 対応と未署名バイナリの初回起動手順

| OS | 状態 | 備考 |
| --- | --- | --- |
| macOS（Apple Silicon / arm64） | macOS 11 以降（内蔵 WKWebView） | 未署名ビルドは Gatekeeper が警告します |
| Windows（x86_64） | Windows 10/11（64-bit）+ WebView2 | 未署名ビルドは SmartScreen が警告します |
| Linux | ソースビルド | CLI は純 Rust。GUI ビルドのみ `webkit2gtk-4.1` / `gtk3` 開発パッケージが必要 |

- **macOS（Sequoia 15 以降）**: 初回起動でブロックされた場合は **システム設定 → プライバシーとセキュリティ** の下部にある **「このまま開く」** を押し、認証して **「開く」** を選択します。「壊れているため開けません」と出る場合は `xattr -dr com.apple.quarantine /Applications/doc-restoration.app` を実行してください。
- **Windows**: SmartScreen 警告が出たら **「詳細情報」** → **「実行」** を選択します。
- 有料のコード署名・公証は現時点のスコープ外です。

## 制約

- 既定の `cargo build` / `cargo test` は `workspace.default-members`（`doc-restoration` と `doc-restoration-cli`）で純 Rust `tract` 推論を維持し、Tauri WebView 依存は `gui/src-tauri` へ、`ort` 等のネイティブ推論ランタイムは任意 feature へ分離します（`pdfukei` からは無効のままにします）
- モデル重み・ONNX バイナリ・実スキャン PDF・個人情報・権利不明データをコミットしません。モデル資産は固定 URL・SHA-256・権利クリアなライセンスで別途配布し、既定経路で外部通信しません
- 外部の過去問 PDF・抽出画像・問題文・権利不明フォント/画像は使用しません
- ライセンスは `MIT OR Apache-2.0` です

## 参考

- [orono-tiny-rs](https://github.com/armaniacs/orono-tiny-rs)（独立 Rust クレート公開・`pdfukei` 統合の先例）

## ライセンス

明示的に別段の記載がない限り、本リポジトリは `MIT OR Apache-2.0` のデュアルライセンスです（[LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)）。
