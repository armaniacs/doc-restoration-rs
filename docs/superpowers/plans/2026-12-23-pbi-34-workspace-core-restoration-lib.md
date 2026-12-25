# PBI-34: Cargo Workspace と純 Rust コアライブラリ `doc-restoration` 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** ルート Cargo Workspace と純 Rust コアライブラリ `crates/doc-restoration`（1x/2x 抽象、印刷物調古典復元、純 Rust 軽量文字優先マスク＋フェザー合成、`tract-onnx 0.23.11` タイル推論、純 Rust ガード）を構築し、PBI-35（PDF/CLI）および PBI-36（GUI）の基盤を完成させる。

**Architecture:** ルート `Cargo.toml` に `default-members = ["crates/doc-restoration"]` を設定して既定ビルドの純 Rust 境界を固定し、`crates/doc-restoration` を `error` / `types` / `classical` / `mask` / `tiling` / `onnx` / `restorer` の単一責務モジュールへ分割する。学習済み重みや `.onnx` バイナリをコミットせず、テスト内で最小の ONNX opset 17 プロトコルバッファ（1x `Identity`、2x `Concat` + `DepthToSpace`）を動的生成して `tract-onnx` 推論と SHA-256 検証をオフライン完結で自動テストする。

**Tech Stack:** Rust (edition 2021, workspace resolver 2), `image 0.25` (`png`, `jpeg`), `tract-onnx = "=0.23.11"` (default feature `tract`), `rayon 1.12`, `sha2 0.10`, `serde` / `serde_json`, `thiserror 2`.

---

## ファイル構成マップ

- Create: `Cargo.toml` ― ルート Cargo Workspace manifest（`members = ["crates/doc-restoration"]`, `default-members = ["crates/doc-restoration"]`, `resolver = "2"`）
- Modify: `.gitignore` ― `Cargo.lock` の無視指定を解除し、再現性と `--locked` 検証・純 Rust ロックファイルガードを可能にする
- Create: `crates/doc-restoration/Cargo.toml` ― `MIT OR Apache-2.0`、`default = ["tract"]`、`tract = ["dep:tract-onnx"]`、`pdfukei`/PDF/CLI/GUI 依存ゼロ
- Create: `crates/doc-restoration/src/error.rs` ― `RestorationError`（`thiserror` 構造化エラー）
- Create: `crates/doc-restoration/src/types.rs` ― 公開設定・要求・結果型と全 `validate()`
- Create: `crates/doc-restoration/src/classical.rs` ― `upscale_original_2x`・印刷物調古典 1x/2x 復元
- Create: `crates/doc-restoration/src/mask.rs` ― 純 Rust 軽量文字優先ソフトマスク推定・フェザー合成（重み和 1.0・全面図版フォールバック）
- Create: `crates/doc-restoration/src/tiling.rs` ― `TileCorner`・1x/2x 対応オーバーラップタイル分割/結合（`research/doc-restoration/docres/tiling.py` 仕様準拠）
- Create: `crates/doc-restoration/src/onnx.rs` ― SHA-256 検証・`tract-onnx 0.23.11` ロード/最適化/プランキャッシュ/静的形状タイル推論＋`--no-default-features` スタブ
- Create: `crates/doc-restoration/src/restorer.rs` ― `Restorer`（`Send + Sync`、`warmup`、`estimate_text_mask`、`restore_image`、`restore_batch`）
- Create: `crates/doc-restoration/src/lib.rs` ― 公開 API 再エクスポート＋doctest
- Create: `crates/doc-restoration/tests/pure_rust_guard.rs` ― `Cargo.lock` のネイティブ推論ランタイム非混入と `Cargo.toml` 依存境界の自動ガード
- Create: `crates/doc-restoration/tests/restoration_e2e.rs` ― PBI-34 全 BDD シナリオ E2E テスト（最小 ONNX opset 17 生成ヘルパ同梱）
- Create: `pbi/archive/2026-12-23-34-backlog-workspace-core-text-first-restoration-lib-results.md` ― 結果メモ
- Modify: `pbi/README.md`, `pbi/2026-12-20-00-backlog-license-clean-document-restoration-research.md` ― PBI-34 完了状態更新

注意: 初回 `cargo test` で crates.io から依存クレートを取得する際のみネットワーク（またはローカル Cargo キャッシュ）が必要になる。取得後はオフラインで完結する。`research/doc-restoration/tract-harness/` は既存研究資産として変更しない。

---

### Task 1: Cargo Workspace 初期化・型/エラー定義・純 Rust ガード

**Files:**
- Create: `Cargo.toml`
- Modify: `.gitignore:1-5`
- Create: `crates/doc-restoration/Cargo.toml`
- Create: `crates/doc-restoration/src/error.rs`
- Create: `crates/doc-restoration/src/types.rs`
- Create: `crates/doc-restoration/src/lib.rs`
- Create: `crates/doc-restoration/tests/pure_rust_guard.rs`

- [ ] **Step 1: ルート `Cargo.toml`・`.gitignore` 修正・`crates/doc-restoration/Cargo.toml` を作成**

`Cargo.toml`:

```toml
[workspace]
resolver = "2"
members = [
    "crates/doc-restoration",
]
default-members = [
    "crates/doc-restoration",
]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "MIT OR Apache-2.0"
repository = "https://github.com/armaniacs/doc-restoration-rs"
rust-version = "1.80"
```

`.gitignore` の先頭から `Cargo.lock` 行を削除して変更後を以下にする:

```gitignore
# Rust build artifacts
/target/

# Local model weights and caches (never commit binary weights)
```

`crates/doc-restoration/Cargo.toml`:

```toml
[package]
name = "doc-restoration"
version.workspace = true
edition.workspace = true
license.workspace = true
repository.workspace = true
rust-version.workspace = true
description = "Pure-Rust text-first 1x/2x document restoration and super-resolution library"
readme = "../../README.md"
keywords = ["image", "restoration", "super-resolution", "onnx", "document"]
categories = ["multimedia::images", "computer-vision"]
exclude = [
    "/models/**",
    "/eval-local/**",
    "/private/**",
]

[features]
default = ["tract"]
tract = ["dep:tract-onnx"]
download = []

[dependencies]
image = { version = "0.25", default-features = false, features = ["png", "jpeg"] }
rayon = "1.12"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sha2 = "0.10"
thiserror = "2"
tract-onnx = { version = "=0.23.11", optional = true }
```

- [ ] **Step 2: 失敗する単体テスト（`types.rs`）と統合ガード（`tests/pure_rust_guard.rs`）を書く**

`crates/doc-restoration/tests/pure_rust_guard.rs`:

```rust
use std::fs;
use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn cargo_lock_contains_no_native_inference_runtimes() {
    let lock_path = workspace_root().join("Cargo.lock");
    let content = fs::read_to_string(&lock_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", lock_path.display()));
    let forbidden = [
        "name = \"ort\"",
        "name = \"ort-sys\"",
        "name = \"onnxruntime\"",
        "name = \"onnxruntime-sys\"",
        "name = \"opencv\"",
        "name = \"pdfium-render\"",
    ];
    for needle in forbidden {
        assert!(
            !content.contains(needle),
            "forbidden dependency found in Cargo.lock: {needle}"
        );
    }
}

#[test]
fn core_crate_has_no_pdf_cli_gui_or_pdfukei_dependencies() {
    let manifest_path = workspace_root().join("crates/doc-restoration/Cargo.toml");
    let content = fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));
    let forbidden = ["pdfukei", "lopdf", "hayro", "clap", "tauri", "pdfium"];
    for needle in forbidden {
        assert!(
            !content.contains(needle),
            "forbidden crate reference found in core Cargo.toml: {needle}"
        );
    }
}
```

`crates/doc-restoration/src/error.rs`:

```rust
use thiserror::Error;

/// Structured errors returned by the `doc-restoration` library.
#[derive(Debug, Error)]
pub enum RestorationError {
    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("model load error: {0}")]
    ModelLoadError(String),

    #[error(
        "image too large: {width}x{height} ({pixels} pixels exceeds limit {max_pixels})"
    )]
    ImageTooLarge {
        width: u32,
        height: u32,
        pixels: u64,
        max_pixels: u64,
    },

    #[error("unsupported feature: {0}")]
    UnsupportedFeature(String),

    #[error("inference error: {0}")]
    InferenceError(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("operation cancelled")]
    Cancelled,
}
```

`crates/doc-restoration/src/types.rs`（テストを含む）:

```rust
use std::path::PathBuf;
use std::time::Duration;

use image::{DynamicImage, GrayImage};
use serde::{Deserialize, Serialize};

use crate::error::RestorationError;

/// Target spatial scale factor for restoration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScaleMode {
    /// Same-resolution restoration (1x).
    X1,
    /// 2x super-resolution.
    X2,
}

impl ScaleMode {
    /// Returns the integer upscale factor (`1` or `2`).
    pub const fn factor(self) -> usize {
        match self {
            ScaleMode::X1 => 1,
            ScaleMode::X2 => 2,
        }
    }
}

/// Parameters for print-like deterministic classical restoration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassicalConfig {
    /// Strength of local paper background whitening (`0.0..=1.0`).
    pub whiten_strength: f32,
    /// Strength of ink darkening curve (`0.0..=1.0`).
    pub darken_strength: f32,
    /// Edge-preserving unsharp mask amount (`0.0..=3.0`).
    pub sharpen_amount: f32,
    /// Luma delta deadzone to suppress flat paper noise amplification (`0.0..=0.5`).
    pub noise_deadzone: f32,
    /// Local box-blur radius for background estimation (`1..=64`).
    pub blur_radius: usize,
}

impl Default for ClassicalConfig {
    fn default() -> Self {
        Self {
            whiten_strength: 0.45,
            darken_strength: 0.55,
            sharpen_amount: 0.75,
            noise_deadzone: 0.03,
            blur_radius: 8,
        }
    }
}

impl ClassicalConfig {
    pub fn validate(&self) -> Result<(), RestorationError> {
        check_range("whiten_strength", self.whiten_strength, 0.0, 1.0)?;
        check_range("darken_strength", self.darken_strength, 0.0, 1.0)?;
        check_range("sharpen_amount", self.sharpen_amount, 0.0, 3.0)?;
        check_range("noise_deadzone", self.noise_deadzone, 0.0, 0.5)?;
        if !(1..=64).contains(&self.blur_radius) {
            return Err(RestorationError::InvalidInput(format!(
                "blur_radius must be in 1..=64, got {}",
                self.blur_radius
            )));
        }
        Ok(())
    }
}

/// Source location for a local ONNX model.
#[derive(Debug, Clone)]
pub enum ModelSource {
    /// Path to a `.onnx` file or a directory containing `model.onnx`.
    Path(PathBuf),
    /// In-memory ONNX bytes.
    Bytes(Vec<u8>),
}

/// Specification of a local ONNX restoration/super-resolution model.
#[derive(Debug, Clone)]
pub struct ModelSpec {
    pub source: ModelSource,
    /// Optional expected lowercase/uppercase hex SHA-256 digest (64 hex chars).
    pub expected_sha256: Option<String>,
    /// Declared scale factor of the model (`X1` or `X2`).
    pub scale: ScaleMode,
    /// Static spatial tile size expected by the ONNX graph (`>= 8`).
    pub tile_size: usize,
    /// Overlap width in input pixels (`0 <= overlap < tile_size / 2`).
    pub overlap: usize,
}

impl ModelSpec {
    pub fn from_path(path: impl Into<PathBuf>, scale: ScaleMode) -> Self {
        Self {
            source: ModelSource::Path(path.into()),
            expected_sha256: None,
            scale,
            tile_size: 256,
            overlap: 16,
        }
    }

    pub fn from_bytes(bytes: Vec<u8>, scale: ScaleMode) -> Self {
        Self {
            source: ModelSource::Bytes(bytes),
            expected_sha256: None,
            scale,
            tile_size: 256,
            overlap: 16,
        }
    }

    pub fn validate(&self) -> Result<(), RestorationError> {
        if self.tile_size < 8 {
            return Err(RestorationError::InvalidInput(format!(
                "tile_size must be >= 8, got {}",
                self.tile_size
            )));
        }
        if self.overlap >= self.tile_size / 2 {
            return Err(RestorationError::InvalidInput(format!(
                "overlap ({}) must be < tile_size / 2 ({})",
                self.overlap,
                self.tile_size / 2
            )));
        }
        if let Some(ref digest) = self.expected_sha256 {
            if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(RestorationError::ModelLoadError(
                    "expected_sha256 must be a 64-character hexadecimal string".to_string(),
                ));
            }
        }
        Ok(())
    }
}

/// Restoration algorithm selection.
#[derive(Debug, Clone)]
pub enum RestorationMethod {
    /// Pass-through comparison baseline (interpolates on `X2`).
    Original,
    /// Deterministic print-like classical enhancement.
    Classical(ClassicalConfig),
    /// Pure-Rust `tract-onnx` tiled neural restoration.
    OnnxModel(ModelSpec),
}

/// Parameters for the pure-Rust lightweight text soft-mask estimator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRegionConfig {
    /// Minimum local darkness below surrounding background (`0.01..=0.5`).
    pub contrast_threshold: f32,
    /// Minimum Sobel gradient magnitude to mark a pixel as stroke-like (`0.01..=0.8`).
    pub edge_threshold: f32,
    /// Saturation threshold above which pixels are protected as photo/color graphics (`0.02..=1.0`).
    pub chroma_threshold: f32,
    /// Max-filter dilation radius around detected ink pixels (`0..=16`).
    pub dilate_radius: usize,
    /// Box-blur feathering radius on mask boundaries (`0..=16`).
    pub feather_radius: usize,
    /// Below this ratio of text pixels (`>= 0.5`), trigger safe fallback (`0.0..=0.5`).
    pub min_text_ratio: f32,
}

impl Default for TextRegionConfig {
    fn default() -> Self {
        Self {
            contrast_threshold: 0.08,
            edge_threshold: 0.10,
            chroma_threshold: 0.18,
            dilate_radius: 2,
            feather_radius: 3,
            min_text_ratio: 0.002,
        }
    }
}

impl TextRegionConfig {
    pub fn validate(&self) -> Result<(), RestorationError> {
        check_range("contrast_threshold", self.contrast_threshold, 0.01, 0.5)?;
        check_range("edge_threshold", self.edge_threshold, 0.01, 0.8)?;
        check_range("chroma_threshold", self.chroma_threshold, 0.02, 1.0)?;
        check_range("min_text_ratio", self.min_text_ratio, 0.0, 0.5)?;
        if self.dilate_radius > 16 {
            return Err(RestorationError::InvalidInput(format!(
                "dilate_radius must be <= 16, got {}",
                self.dilate_radius
            )));
        }
        if self.feather_radius > 16 {
            return Err(RestorationError::InvalidInput(format!(
                "feather_radius must be <= 16, got {}",
                self.feather_radius
            )));
        }
        Ok(())
    }
}

/// How restoration is spatially routed between text and non-text regions.
#[derive(Debug, Clone)]
pub enum RegionPolicy {
    /// Estimate a text soft mask and feather-blend text vs protected background.
    TextPrioritized(TextRegionConfig),
    /// Apply restoration uniformly over the full page.
    FullPage,
    /// Use a caller-supplied grayscale soft mask (`0` = protect, `255` = restore).
    CustomMask(GrayImage),
}

/// Runtime configuration for `Restorer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestorerConfig {
    /// Thread budget (`0` lets rayon choose automatically).
    pub threads: usize,
    /// Cache optimized `tract-onnx` plans across calls.
    pub use_plan_cache: bool,
    /// Maximum allowed input pixel count (`width * height`).
    pub max_input_pixels: u64,
}

impl Default for RestorerConfig {
    fn default() -> Self {
        Self {
            threads: 0,
            use_plan_cache: true,
            max_input_pixels: 25_000_000,
        }
    }
}

impl RestorerConfig {
    pub fn validate(&self) -> Result<(), RestorationError> {
        if self.max_input_pixels == 0 {
            return Err(RestorationError::InvalidInput(
                "max_input_pixels must be >= 1".to_string(),
            ));
        }
        Ok(())
    }
}

/// Request parameters for a single restoration call.
#[derive(Debug, Clone)]
pub struct RestoreRequest {
    pub scale: ScaleMode,
    pub method: RestorationMethod,
    pub region: RegionPolicy,
}

/// Summary statistics for the soft text mask used during blending.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MaskStats {
    /// Mean normalized weight across all pixels (`0.0..=1.0`).
    pub mean_weight: f32,
    /// Fraction of pixels with weight >= 0.5 (`0.0..=1.0`).
    pub text_pixel_ratio: f32,
    /// True when too few text pixels were detected and safe fallback engaged.
    pub fallback_triggered: bool,
}

/// Output image and diagnostics produced by `Restorer::restore_image`.
#[derive(Debug, Clone)]
pub struct RestorationResult {
    pub image: DynamicImage,
    pub scale: ScaleMode,
    pub elapsed: Duration,
    pub mask_stats: Option<MaskStats>,
    pub fallback_triggered: bool,
    pub fallback_reason: Option<String>,
}

fn check_range(name: &str, value: f32, min: f32, max: f32) -> Result<(), RestorationError> {
    if !value.is_finite() || value < min || value > max {
        return Err(RestorationError::InvalidInput(format!(
            "{name} must be finite and in {min}..={max}, got {value}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_mode_factors_match() {
        assert_eq!(ScaleMode::X1.factor(), 1);
        assert_eq!(ScaleMode::X2.factor(), 2);
    }

    #[test]
    fn default_configs_are_valid() {
        assert!(ClassicalConfig::default().validate().is_ok());
        assert!(TextRegionConfig::default().validate().is_ok());
        assert!(RestorerConfig::default().validate().is_ok());
    }

    #[test]
    fn classical_config_rejects_out_of_range_and_non_finite() {
        let mut cfg = ClassicalConfig::default();
        cfg.whiten_strength = 1.1;
        assert!(cfg.validate().is_err());

        cfg = ClassicalConfig::default();
        cfg.sharpen_amount = f32::NAN;
        assert!(cfg.validate().is_err());

        cfg = ClassicalConfig::default();
        cfg.blur_radius = 0;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn model_spec_validates_tile_overlap_and_sha256() {
        let mut spec = ModelSpec::from_bytes(vec![1, 2, 3], ScaleMode::X1);
        assert!(spec.validate().is_ok());

        spec.tile_size = 7;
        assert!(spec.validate().is_err());

        spec.tile_size = 16;
        spec.overlap = 8;
        assert!(spec.validate().is_err());

        spec.overlap = 4;
        spec.expected_sha256 = Some("not-hex".to_string());
        assert!(spec.validate().is_err());

        spec.expected_sha256 = Some("a".repeat(64));
        assert!(spec.validate().is_ok());
    }

    #[test]
    fn text_region_and_restorer_configs_reject_invalid_values() {
        let mut tcfg = TextRegionConfig::default();
        tcfg.dilate_radius = 17;
        assert!(tcfg.validate().is_err());

        let rcfg = RestorerConfig {
            max_input_pixels: 0,
            ..RestorerConfig::default()
        };
        assert!(rcfg.validate().is_err());
    }
}
```

`crates/doc-restoration/src/lib.rs`（Task 1 の初期骨格）:

```rust
pub mod error;
pub mod types;

pub use error::RestorationError;
pub use types::{
    ClassicalConfig, MaskStats, ModelSource, ModelSpec, RegionPolicy, RestorationMethod,
    RestorationResult, RestoreRequest, RestorerConfig, ScaleMode, TextRegionConfig,
};
```

- [ ] **Step 3: テストを実行して通過を確認**

Run: `cargo test`
Expected: PASS（`types::tests` 5 件と `pure_rust_guard` 2 件が OK、`Cargo.lock` が生成される）

- [ ] **Step 4: コミット**

```bash
git add Cargo.toml Cargo.lock .gitignore crates/doc-restoration/Cargo.toml crates/doc-restoration/src/error.rs crates/doc-restoration/src/types.rs crates/doc-restoration/src/lib.rs crates/doc-restoration/tests/pure_rust_guard.rs
git commit -m "feat: Cargo Workspace と doc-restoration 公開型・純 Rust ガードを追加"
```

---

### Task 2: 印刷物調古典復元（1x/2x）と Original 2x ベースライン

**Files:**
- Create: `crates/doc-restoration/src/classical.rs`
- Modify: `crates/doc-restoration/src/lib.rs`

- [ ] **Step 1: `classical.rs` をテスト先行で作成（まず関数スタブなしの Red テストだけ書く）**

`crates/doc-restoration/src/classical.rs`:

```rust
use image::imageops::{resize, FilterType};
use image::{Rgb, RgbImage};

use crate::types::ClassicalConfig;

/// Upscale baseline used when `RestorationMethod::Original` is requested with `ScaleMode::X2`.
pub(crate) fn upscale_original_2x(img: &RgbImage) -> RgbImage {
    let (w, h) = img.dimensions();
    resize(img, w * 2, h * 2, FilterType::CatmullRom)
}

/// Print-like deterministic classical enhancement at 1x resolution.
///
/// Combines local paper-background whitening, ink darkening, and an edge-preserving unsharp
/// mask with a noise deadzone to keep blank paper clean while sharpening faded strokes.
pub(crate) fn restore_classical_1x(img: &RgbImage, cfg: &ClassicalConfig) -> RgbImage {
    unimplemented!("implemented in Step 3")
}

/// Print-like deterministic classical enhancement at 2x resolution.
pub(crate) fn restore_classical_2x(img: &RgbImage, cfg: &ClassicalConfig) -> RgbImage {
    unimplemented!("implemented in Step 3")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faded_text_patch() -> RgbImage {
        let mut img = RgbImage::from_pixel(40, 24, Rgb([232, 230, 224]));
        // Draw a vertical faded gray stroke representing lightly scanned ink.
        for y in 4..20 {
            for x in 18..22 {
                img.put_pixel(x, y, Rgb([145, 145, 145]));
            }
        }
        img
    }

    #[test]
    fn classical_1x_preserves_size_is_deterministic_and_increases_contrast() {
        let input = faded_text_patch();
        let cfg = ClassicalConfig::default();
        let out_a = restore_classical_1x(&input, &cfg);
        let out_b = restore_classical_1x(&input, &cfg);
        assert_eq!(out_a.dimensions(), input.dimensions());
        assert_eq!(out_a.as_raw(), out_b.as_raw());

        let bg_in = input.get_pixel(2, 2)[0] as f32;
        let ink_in = input.get_pixel(20, 12)[0] as f32;
        let bg_out = out_a.get_pixel(2, 2)[0] as f32;
        let ink_out = out_a.get_pixel(20, 12)[0] as f32;
        assert!(
            bg_out >= bg_in && ink_out < ink_in && (bg_out - ink_out) > (bg_in - ink_in) + 15.0,
            "expected stronger ink/paper contrast: in=({bg_in},{ink_in}), out=({bg_out},{ink_out})"
        );
    }

    #[test]
    fn classical_2x_and_original_2x_double_dimensions() {
        let input = faded_text_patch();
        let cfg = ClassicalConfig::default();
        let orig = upscale_original_2x(&input);
        let out = restore_classical_2x(&input, &cfg);
        assert_eq!(orig.dimensions(), (80, 48));
        assert_eq!(out.dimensions(), (80, 48));
    }

    #[test]
    fn classical_handles_tiny_images_without_panicking() {
        let cfg = ClassicalConfig::default();
        for (w, h) in [(1, 1), (4, 3)] {
            let tiny = RgbImage::from_pixel(w, h, Rgb([200, 200, 200]));
            assert_eq!(restore_classical_1x(&tiny, &cfg).dimensions(), (w, h));
            assert_eq!(restore_classical_2x(&tiny, &cfg).dimensions(), (w * 2, h * 2));
        }
    }
}
```

`crates/doc-restoration/src/lib.rs` に `mod classical;` を追加:

```rust
mod classical;
pub mod error;
pub mod types;

pub use error::RestorationError;
pub use types::{
    ClassicalConfig, MaskStats, ModelSource, ModelSpec, RegionPolicy, RestorationMethod,
    RestorationResult, RestoreRequest, RestorerConfig, ScaleMode, TextRegionConfig,
};
```

- [ ] **Step 2: テストが失敗することを確認**

Run: `cargo test --lib classical`
Expected: FAIL（`not yet implemented: implemented in Step 3`）

- [ ] **Step 3: 最小実装で `classical.rs` を完成させる**

`crates/doc-restoration/src/classical.rs` の本体（`tests` モジュールは上記そのまま維持）:

```rust
use image::imageops::{resize, FilterType};
use image::{Rgb, RgbImage};

use crate::types::ClassicalConfig;

/// Upscale baseline used when `RestorationMethod::Original` is requested with `ScaleMode::X2`.
pub(crate) fn upscale_original_2x(img: &RgbImage) -> RgbImage {
    let (w, h) = img.dimensions();
    resize(img, w * 2, h * 2, FilterType::CatmullRom)
}

/// Computes Rec. 709 normalized luminance in `0.0..=1.0`.
#[inline]
pub(crate) fn rgb_luma(p: [u8; 3]) -> f32 {
    (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) / 255.0
}

/// Separable box blur over a single-channel `f32` plane stored in row-major order.
pub(crate) fn box_blur_f32(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    let mut horiz = vec![0.0f32; width * height];
    for y in 0..height {
        let row = &src[y * width..(y + 1) * width];
        let mut prefix = Vec::with_capacity(width + 1);
        prefix.push(0.0f32);
        for &v in row {
            prefix.push(prefix.last().copied().unwrap_or(0.0) + v);
        }
        let out_row = &mut horiz[y * width..(y + 1) * width];
        for (x, slot) in out_row.iter_mut().enumerate() {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(width);
            *slot = (prefix[hi] - prefix[lo]) / (hi - lo) as f32;
        }
    }
    let mut out = vec![0.0f32; width * height];
    let mut prefix = vec![0.0f32; height + 1];
    for x in 0..width {
        prefix[0] = 0.0;
        for y in 0..height {
            prefix[y + 1] = prefix[y] + horiz[y * width + x];
        }
        for y in 0..height {
            let lo = y.saturating_sub(radius);
            let hi = (y + radius + 1).min(height);
            out[y * width + x] = (prefix[hi] - prefix[lo]) / (hi - lo) as f32;
        }
    }
    out
}

/// Print-like deterministic classical enhancement at 1x resolution.
pub(crate) fn restore_classical_1x(img: &RgbImage, cfg: &ClassicalConfig) -> RgbImage {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let lumas: Vec<f32> = img.pixels().map(|p| rgb_luma(p.0)).collect();
    let bg = box_blur_f32(&lumas, w, h, cfg.blur_radius);
    let fine = box_blur_f32(&lumas, w, h, 1);

    let mut out = RgbImage::new(w_u32, h_u32);
    for (idx, (&src, out_px)) in img.pixels().zip(out.pixels_mut()).enumerate() {
        let l = lumas[idx];
        // Pull lightly tinted paper toward white while keeping dark ink unaffected.
        let local_bg = bg[idx].max(0.25);
        let normalized = (l / local_bg).clamp(0.0, 1.0);
        let whitened = l * (1.0 - cfg.whiten_strength) + normalized * cfg.whiten_strength;

        // Apply gentle gamma curve to darken faded strokes relative to paper.
        let gamma = 1.0 + cfg.darken_strength * 0.9;
        let darkened = whitened.powf(gamma);

        // Edge-preserving unsharp mask with deadzone to suppress flat paper grain.
        let detail = l - fine[idx];
        let edge_delta = if detail.abs() > cfg.noise_deadzone {
            detail * cfg.sharpen_amount
        } else {
            0.0
        };
        let target_l = (darkened + edge_delta).clamp(0.0, 1.0);

        let delta = target_l - l;
        let r = (f32::from(src.0[0]) / 255.0 + delta).clamp(0.0, 1.0);
        let g = (f32::from(src.0[1]) / 255.0 + delta).clamp(0.0, 1.0);
        let b = (f32::from(src.0[2]) / 255.0 + delta).clamp(0.0, 1.0);
        *out_px = Rgb([
            (r * 255.0).round() as u8,
            (g * 255.0).round() as u8,
            (b * 255.0).round() as u8,
        ]);
    }
    out
}

/// Print-like deterministic classical enhancement at 2x resolution.
pub(crate) fn restore_classical_2x(img: &RgbImage, cfg: &ClassicalConfig) -> RgbImage {
    let (w, h) = img.dimensions();
    let upscaled = resize(img, w * 2, h * 2, FilterType::Lanczos3);
    restore_classical_1x(&upscaled, cfg)
}
```

- [ ] **Step 4: テストを実行して通過を確認**

Run: `cargo test --lib classical`
Expected: PASS（3 tests passed）

- [ ] **Step 5: コミット**

```bash
git add crates/doc-restoration/src/classical.rs crates/doc-restoration/src/lib.rs
git commit -m "feat: 印刷物調の古典復元 1x/2x と Original 2x 補間を実装"
```

---

### Task 3: 純 Rust 文字優先ソフトマスク推定とフェザー合成

**Files:**
- Create: `crates/doc-restoration/src/mask.rs`
- Modify: `crates/doc-restoration/src/lib.rs`

- [ ] **Step 1: `mask.rs` をテスト先行で作成**

`crates/doc-restoration/src/mask.rs`:

```rust
use image::imageops::{resize, FilterType};
use image::{GrayImage, Luma, Rgb, RgbImage};

use crate::types::{MaskStats, TextRegionConfig};

/// Estimates a soft text probability mask (`0` = protect, `255` = prioritize text) and stats.
pub(crate) fn estimate_text_mask(img: &RgbImage, cfg: &TextRegionConfig) -> (GrayImage, MaskStats) {
    unimplemented!("implemented in Step 3")
}

/// Linearly blends `text_img` and `bg_img` using `mask` (`alpha + (1 - alpha) == 1.0`).
/// When `text_img`/`bg_img` are 2x larger than `mask`, the mask is upscaled smoothly first.
pub(crate) fn feather_blend(text_img: &RgbImage, bg_img: &RgbImage, mask: &GrayImage) -> RgbImage {
    unimplemented!("implemented in Step 3")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mixed_text_and_photo() -> RgbImage {
        let mut img = RgbImage::from_pixel(120, 60, Rgb([245, 245, 242]));
        // Left half: crisp dark text-like bars.
        for row in [10u32, 24, 38] {
            for x in (8..52).step_by(6) {
                for dy in 0..8 {
                    img.put_pixel(x, row + dy, Rgb([30, 30, 30]));
                    img.put_pixel(x + 1, row + dy, Rgb([30, 30, 30]));
                }
                for dx in 0..4 {
                    img.put_pixel(x + dx, row + 3, Rgb([30, 30, 30]));
                }
            }
        }
        // Right half: saturated smooth photo-like patch.
        for y in 10..50 {
            for x in 70..112 {
                let r = (180 + (x - 70) as u32) as u8;
                let g = (70 + (y - 10) as u32) as u8;
                img.put_pixel(x, y, Rgb([r, g, 40]));
            }
        }
        img
    }

    fn avg_mask(mask: &GrayImage, x0: u32, y0: u32, x1: u32, y1: u32) -> f32 {
        let mut sum = 0.0f32;
        let mut n = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                sum += f32::from(mask.get_pixel(x, y)[0]) / 255.0;
                n += 1;
            }
        }
        sum / n as f32
    }

    #[test]
    fn text_mask_prioritizes_strokes_and_protects_saturated_photo() {
        let img = mixed_text_and_photo();
        let (mask, stats) = estimate_text_mask(&img, &TextRegionConfig::default());
        assert_eq!(mask.dimensions(), img.dimensions());
        assert!(!stats.fallback_triggered);
        let text_avg = avg_mask(&mask, 8, 10, 52, 46);
        let photo_avg = avg_mask(&mask, 74, 14, 108, 46);
        assert!(
            text_avg > 0.35 && photo_avg < 0.10,
            "expected text_avg > 0.35 and photo_avg < 0.10, got text={text_avg}, photo={photo_avg}"
        );
    }

    #[test]
    fn uniform_or_photo_only_page_triggers_safe_fallback() {
        let uniform = RgbImage::from_pixel(64, 64, Rgb([230, 230, 230]));
        let (mask, stats) = estimate_text_mask(&uniform, &TextRegionConfig::default());
        assert!(stats.fallback_triggered);
        assert_eq!(stats.mean_weight, 0.0);
        assert!(mask.pixels().all(|p| p[0] == 0));
    }

    #[test]
    fn feather_blend_preserves_bg_and_text_endpoints_and_handles_2x() {
        let bg = RgbImage::from_pixel(4, 2, Rgb([20, 20, 20]));
        let fg = RgbImage::from_pixel(4, 2, Rgb([220, 220, 220]));
        let mut mask = GrayImage::new(4, 2);
        for y in 0..2 {
            mask.put_pixel(0, y, Luma([0]));
            mask.put_pixel(1, y, Luma([128]));
            mask.put_pixel(2, y, Luma([255]));
            mask.put_pixel(3, y, Luma([0]));
        }
        let blended = feather_blend(&fg, &bg, &mask);
        assert_eq!(blended.get_pixel(0, 0).0, [20, 20, 20]);
        assert_eq!(blended.get_pixel(2, 0).0, [220, 220, 220]);
        let mid = blended.get_pixel(1, 0)[0];
        assert!((119..=122).contains(&mid), "mid={mid}");

        let bg2 = RgbImage::from_pixel(8, 4, Rgb([10, 10, 10]));
        let fg2 = RgbImage::from_pixel(8, 4, Rgb([210, 210, 210]));
        let blended2 = feather_blend(&fg2, &bg2, &mask);
        assert_eq!(blended2.dimensions(), (8, 4));
    }
}
```

`crates/doc-restoration/src/lib.rs` に `mod mask;` を追加する。

- [ ] **Step 2: テストが失敗することを確認**

Run: `cargo test --lib mask`
Expected: FAIL（`not yet implemented: implemented in Step 3`）

- [ ] **Step 3: 最小実装で `mask.rs` を完成させる**

`crates/doc-restoration/src/mask.rs` の本体（`tests` モジュールは上記そのまま維持）:

```rust
use image::imageops::{resize, FilterType};
use image::{GrayImage, Luma, Rgb, RgbImage};

use crate::classical::{box_blur_f32, rgb_luma};
use crate::types::{MaskStats, TextRegionConfig};

fn saturation(p: [u8; 3]) -> f32 {
    let max_c = p[0].max(p[1]).max(p[2]);
    let min_c = p[0].min(p[1]).min(p[2]);
    if max_c == 0 {
        0.0
    } else {
        f32::from(max_c - min_c) / f32::from(max_c)
    }
}

fn dilate_binary(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 {
        return src.to_vec();
    }
    let mut horiz = vec![0.0f32; width * height];
    for y in 0..height {
        let base = y * width;
        for x in 0..width {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius).min(width - 1);
            let mut m = 0.0f32;
            for kx in lo..=hi {
                m = m.max(src[base + kx]);
            }
            horiz[base + x] = m;
        }
    }
    let mut out = vec![0.0f32; width * height];
    for y in 0..height {
        let lo = y.saturating_sub(radius);
        let hi = (y + radius).min(height - 1);
        for x in 0..width {
            let mut m = 0.0f32;
            for ky in lo..=hi {
                m = m.max(horiz[ky * width + x]);
            }
            out[y * width + x] = m;
        }
    }
    out
}

/// Estimates a soft text probability mask (`0` = protect, `255` = prioritize text) and stats.
pub(crate) fn estimate_text_mask(img: &RgbImage, cfg: &TextRegionConfig) -> (GrayImage, MaskStats) {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let total = w * h;
    if total == 0 {
        return (
            GrayImage::new(w_u32, h_u32),
            MaskStats {
                mean_weight: 0.0,
                text_pixel_ratio: 0.0,
                fallback_triggered: true,
            },
        );
    }

    let lumas: Vec<f32> = img.pixels().map(|p| rgb_luma(p.0)).collect();
    let bg = box_blur_f32(&lumas, w, h, 8);
    let mut seed = vec![0.0f32; total];
    let mut idx = 0usize;
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let gx = lumas[y * w + x1] - lumas[y * w + x0];
            let gy = lumas[y1 * w + x] - lumas[y0 * w + x];
            let grad = (gx * gx + gy * gy).sqrt();
            let contrast = bg[idx] - lumas[idx];
            let sat = saturation(img.get_pixel(x as u32, y as u32).0);
            let is_text = contrast >= cfg.contrast_threshold
                && grad >= cfg.edge_threshold
                && sat <= cfg.chroma_threshold;
            if is_text {
                seed[idx] = 1.0;
            }
            idx += 1;
        }
    }

    let dilated = dilate_binary(&seed, w, h, cfg.dilate_radius);
    let soft = box_blur_f32(&dilated, w, h, cfg.feather_radius);

    let mut mask = GrayImage::new(w_u32, h_u32);
    let mut sum = 0.0f32;
    let mut count_high = 0usize;
    for (&v, px) in soft.iter().zip(mask.pixels_mut()) {
        let clamped = v.clamp(0.0, 1.0);
        sum += clamped;
        if clamped >= 0.5 {
            count_high += 1;
        }
        *px = Luma([(clamped * 255.0).round() as u8]);
    }
    let ratio = count_high as f32 / total as f32;
    if ratio < cfg.min_text_ratio {
        return (
            GrayImage::new(w_u32, h_u32),
            MaskStats {
                mean_weight: 0.0,
                text_pixel_ratio: 0.0,
                fallback_triggered: true,
            },
        );
    }
    (
        mask,
        MaskStats {
            mean_weight: sum / total as f32,
            text_pixel_ratio: ratio,
            fallback_triggered: false,
        },
    )
}

/// Linearly blends `text_img` and `bg_img` using `mask` (`alpha + (1 - alpha) == 1.0`).
/// When `text_img`/`bg_img` are larger than `mask` (e.g., 2x upscale), `mask` is resized first.
pub(crate) fn feather_blend(text_img: &RgbImage, bg_img: &RgbImage, mask: &GrayImage) -> RgbImage {
    let (w, h) = text_img.dimensions();
    debug_assert_eq!(bg_img.dimensions(), (w, h));
    let owned_mask;
    let aligned_mask = if mask.dimensions() == (w, h) {
        mask
    } else {
        owned_mask = resize(mask, w, h, FilterType::Triangle);
        &owned_mask
    };

    let mut out = RgbImage::new(w, h);
    for ((fg, bg), (m, dst)) in text_img
        .pixels()
        .zip(bg_img.pixels())
        .zip(aligned_mask.pixels().zip(out.pixels_mut()))
    {
        let alpha = f32::from(m[0]) / 255.0;
        let inv = 1.0 - alpha;
        let r = (f32::from(fg[0]) * alpha + f32::from(bg[0]) * inv).clamp(0.0, 255.0);
        let g = (f32::from(fg[1]) * alpha + f32::from(bg[1]) * inv).clamp(0.0, 255.0);
        let b = (f32::from(fg[2]) * alpha + f32::from(bg[2]) * inv).clamp(0.0, 255.0);
        *dst = Rgb([r.round() as u8, g.round() as u8, b.round() as u8]);
    }
    out
}
```

- [ ] **Step 4: テストを実行して通過を確認**

Run: `cargo test --lib mask`
Expected: PASS（3 tests passed）

- [ ] **Step 5: コミット**

```bash
git add crates/doc-restoration/src/mask.rs crates/doc-restoration/src/lib.rs
git commit -m "feat: 純 Rust 軽量文字優先ソフトマスク推定とフェザー合成を実装"
```

---

### Task 4: 1x/2x 対応オーバーラップタイル分割・結合

**Files:**
- Create: `crates/doc-restoration/src/tiling.rs`
- Modify: `crates/doc-restoration/src/lib.rs`

- [ ] **Step 1: `tiling.rs` をテスト先行で作成**

`crates/doc-restoration/src/tiling.rs`:

```rust
use image::RgbImage;

use crate::error::RestorationError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TileCorner {
    pub y: usize,
    pub x: usize,
}

pub(crate) fn validate_tiling(tile: usize, overlap: usize) -> Result<(), RestorationError> {
    unimplemented!("implemented in Step 3")
}

pub(crate) fn plan_tiles(
    height: usize,
    width: usize,
    tile: usize,
    overlap: usize,
) -> Result<Vec<TileCorner>, RestorationError> {
    unimplemented!("implemented in Step 3")
}

/// Splits an RGB image into NCHW `f32` tiles in `0.0..=1.0`, reflect-padding smaller images.
pub(crate) fn split_rgb_tiles(
    img: &RgbImage,
    tile: usize,
    overlap: usize,
) -> Result<(Vec<Vec<f32>>, Vec<TileCorner>), RestorationError> {
    unimplemented!("implemented in Step 3")
}

/// Blends NCHW `f32` tiles back into an RGB image at `scale` (1 or 2) with linear ramps.
pub(crate) fn merge_rgb_tiles(
    tiles: &[Vec<f32>],
    corners: &[TileCorner],
    out_height: usize,
    out_width: usize,
    out_tile: usize,
    out_overlap: usize,
    scale: usize,
) -> Result<RgbImage, RestorationError> {
    unimplemented!("implemented in Step 3")
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn pattern_image(w: u32, h: u32) -> RgbImage {
        let mut img = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.put_pixel(
                    x,
                    y,
                    Rgb([
                        ((x * 7 + y * 3) % 256) as u8,
                        ((x * 5 + y * 11) % 256) as u8,
                        ((x * 13 + y * 2) % 256) as u8,
                    ]),
                );
            }
        }
        img
    }

    #[test]
    fn validate_tiling_checks_bounds() {
        assert!(validate_tiling(8, 0).is_ok());
        assert!(validate_tiling(16, 4).is_ok());
        assert!(validate_tiling(7, 0).is_err());
        assert!(validate_tiling(16, 8).is_err());
    }

    #[test]
    fn small_image_reflect_pads_and_round_trips_1x() {
        let img = pattern_image(11, 9);
        let (tiles, corners) = split_rgb_tiles(&img, 16, 4).unwrap();
        assert_eq!(corners.len(), 1);
        let merged = merge_rgb_tiles(&tiles, &corners, 9, 11, 16, 4, 1).unwrap();
        assert_eq!(merged.as_raw(), img.as_raw());
    }

    #[test]
    fn odd_size_image_round_trips_1x_and_merges_2x() {
        let img = pattern_image(45, 37);
        let (tiles, corners) = split_rgb_tiles(&img, 16, 4).unwrap();
        let merged = merge_rgb_tiles(&tiles, &corners, 37, 45, 16, 4, 1).unwrap();
        assert_eq!(merged.dimensions(), (45, 37));
        let max_err = img
            .as_raw()
            .iter()
            .zip(merged.as_raw())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(max_err <= 1, "max_err={max_err}");

        // Nearest-neighbor 2x tiles to verify 2x coordinate mapping.
        let tiles_2x: Vec<Vec<f32>> = tiles
            .iter()
            .map(|t| {
                let mut out = vec![0.0f32; 3 * 32 * 32];
                for c in 0..3 {
                    for y in 0..16 {
                        for x in 0..16 {
                            let v = t[c * 256 + y * 16 + x];
                            for dy in 0..2 {
                                for dx in 0..2 {
                                    out[c * 1024 + (y * 2 + dy) * 32 + (x * 2 + dx)] = v;
                                }
                            }
                        }
                    }
                }
                out
            })
            .collect();
        let merged_2x = merge_rgb_tiles(&tiles_2x, &corners, 74, 90, 32, 8, 2).unwrap();
        assert_eq!(merged_2x.dimensions(), (90, 74));
    }

    #[test]
    fn merge_rejects_non_finite_values() {
        let corner = [TileCorner { y: 0, x: 0 }];
        let mut tile = vec![0.5f32; 3 * 8 * 8];
        tile[10] = f32::NAN;
        let err = merge_rgb_tiles(&[tile], &corner, 8, 8, 8, 0, 1).unwrap_err();
        assert!(matches!(err, RestorationError::InferenceError(_)));
    }
}
```

`crates/doc-restoration/src/lib.rs` に `mod tiling;` を追加する。

- [ ] **Step 2: テストが失敗することを確認**

Run: `cargo test --lib tiling`
Expected: FAIL（`not yet implemented: implemented in Step 3`）

- [ ] **Step 3: 最小実装で `tiling.rs` を完成させる**

`crates/doc-restoration/src/tiling.rs` の本体（`tests` モジュールは上記そのまま維持）:

```rust
use std::collections::BTreeSet;

use image::{Rgb, RgbImage};

use crate::error::RestorationError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TileCorner {
    pub y: usize,
    pub x: usize,
}

fn starts(length: usize, tile: usize, stride: usize) -> Vec<usize> {
    if length <= tile {
        return vec![0];
    }
    let mut out = Vec::new();
    let mut pos = 0;
    while pos <= length - tile {
        out.push(pos);
        pos += stride;
    }
    if out.last().copied() != Some(length - tile) {
        out.push(length - tile);
    }
    out
}

pub(crate) fn validate_tiling(tile: usize, overlap: usize) -> Result<(), RestorationError> {
    if tile < 8 {
        return Err(RestorationError::InvalidInput(format!(
            "tile size must be at least 8 pixels, got {tile}"
        )));
    }
    if overlap >= tile / 2 {
        return Err(RestorationError::InvalidInput(format!(
            "overlap ({overlap}) must be < tile / 2 ({})",
            tile / 2
        )));
    }
    Ok(())
}

pub(crate) fn plan_tiles(
    height: usize,
    width: usize,
    tile: usize,
    overlap: usize,
) -> Result<Vec<TileCorner>, RestorationError> {
    validate_tiling(tile, overlap)?;
    if height == 0 || width == 0 {
        return Err(RestorationError::InvalidInput("empty image".to_string()));
    }
    let ph = height.max(tile);
    let pw = width.max(tile);
    let stride = tile - overlap;
    let ys = starts(ph, tile, stride);
    let xs = starts(pw, tile, stride);
    let mut corners = Vec::with_capacity(ys.len() * xs.len());
    for &y in &ys {
        for &x in &xs {
            corners.push(TileCorner { y, x });
        }
    }
    Ok(corners)
}

fn reflect_index(idx: usize, len: usize) -> usize {
    if idx < len {
        return idx;
    }
    if len <= 1 {
        return 0;
    }
    let period = 2 * (len - 1);
    let r = idx % period;
    if r < len {
        r
    } else {
        period - r
    }
}

/// Splits an RGB image into NCHW `f32` tiles in `0.0..=1.0`, reflect-padding smaller images.
pub(crate) fn split_rgb_tiles(
    img: &RgbImage,
    tile: usize,
    overlap: usize,
) -> Result<(Vec<Vec<f32>>, Vec<TileCorner>), RestorationError> {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let corners = plan_tiles(h, w, tile, overlap)?;
    let area = tile * tile;
    let mut tiles = Vec::with_capacity(corners.len());
    for c in &corners {
        let mut buf = vec![0.0f32; 3 * area];
        for ty in 0..tile {
            let sy = reflect_index(c.y + ty, h) as u32;
            for tx in 0..tile {
                let sx = reflect_index(c.x + tx, w) as u32;
                let px = img.get_pixel(sx, sy).0;
                let off = ty * tile + tx;
                buf[off] = f32::from(px[0]) / 255.0;
                buf[area + off] = f32::from(px[1]) / 255.0;
                buf[2 * area + off] = f32::from(px[2]) / 255.0;
            }
        }
        tiles.push(buf);
    }
    Ok((tiles, corners))
}

fn ramp(length: usize, overlap: usize, first: bool, last: bool) -> Vec<f64> {
    let mut w = vec![1.0f64; length];
    if overlap > 0 {
        for i in 0..overlap {
            let up = (i as f64 + 1.0) / (overlap as f64 + 1.0);
            if !first {
                w[i] = up;
            }
            if !last {
                w[length - 1 - i] = up;
            }
        }
    }
    w
}

/// Blends NCHW `f32` tiles back into an RGB image at `scale` (1 or 2) with linear ramps.
pub(crate) fn merge_rgb_tiles(
    tiles: &[Vec<f32>],
    corners: &[TileCorner],
    out_height: usize,
    out_width: usize,
    out_tile: usize,
    out_overlap: usize,
    scale: usize,
) -> Result<RgbImage, RestorationError> {
    if tiles.len() != corners.len() || corners.is_empty() {
        return Err(RestorationError::InferenceError(
            "tile batch does not match tile plan".to_string(),
        ));
    }
    let area = out_tile * out_tile;
    let ph = out_height.max(out_tile);
    let pw = out_width.max(out_tile);
    let mut acc = vec![0.0f64; ph * pw * 3];
    let mut weights = vec![0.0f64; ph * pw];

    let ys: BTreeSet<usize> = corners.iter().map(|c| c.y).collect();
    let xs: BTreeSet<usize> = corners.iter().map(|c| c.x).collect();
    let y_first = *ys.first().unwrap();
    let y_last = *ys.last().unwrap();
    let x_first = *xs.first().unwrap();
    let x_last = *xs.last().unwrap();

    for (tile, c) in tiles.iter().zip(corners.iter()) {
        if tile.len() != 3 * area {
            return Err(RestorationError::InferenceError(format!(
                "expected tile length {}, got {}",
                3 * area,
                tile.len()
            )));
        }
        if tile.iter().any(|v| !v.is_finite()) {
            return Err(RestorationError::InferenceError(
                "model output contains non-finite values".to_string(),
            ));
        }
        let wy = ramp(out_tile, out_overlap, c.y == y_first, c.y == y_last);
        let wx = ramp(out_tile, out_overlap, c.x == x_first, c.x == x_last);
        let oy = c.y * scale;
        let ox = c.x * scale;
        for ty in 0..out_tile {
            let py = oy + ty;
            if py >= ph {
                continue;
            }
            for tx in 0..out_tile {
                let px = ox + tx;
                if px >= pw {
                    continue;
                }
                let w2 = wy[ty] * wx[tx];
                let dst = py * pw + px;
                let off = ty * out_tile + tx;
                acc[dst * 3] += f64::from(tile[off]) * w2;
                acc[dst * 3 + 1] += f64::from(tile[area + off]) * w2;
                acc[dst * 3 + 2] += f64::from(tile[2 * area + off]) * w2;
                weights[dst] += w2;
            }
        }
    }

    let mut out = RgbImage::new(out_width as u32, out_height as u32);
    for y in 0..out_height {
        for x in 0..out_width {
            let idx = y * pw + x;
            let w = weights[idx].max(1e-12);
            let r = (acc[idx * 3] / w).clamp(0.0, 1.0);
            let g = (acc[idx * 3 + 1] / w).clamp(0.0, 1.0);
            let b = (acc[idx * 3 + 2] / w).clamp(0.0, 1.0);
            out.put_pixel(
                x as u32,
                y as u32,
                Rgb([
                    (r * 255.0).round() as u8,
                    (g * 255.0).round() as u8,
                    (b * 255.0).round() as u8,
                ]),
            );
        }
    }
    Ok(out)
}
```

- [ ] **Step 4: テストを実行して通過を確認**

Run: `cargo test --lib tiling`
Expected: PASS（4 tests passed）

- [ ] **Step 5: コミット**

```bash
git add crates/doc-restoration/src/tiling.rs crates/doc-restoration/src/lib.rs
git commit -m "feat: 1x/2x 対応オーバーラップタイル分割・結合を実装"
```

---

### Task 5: `tract-onnx 0.23.11` モデル読み込み・SHA-256 検証・静的形状推論・プランキャッシュ

**Files:**
- Create: `crates/doc-restoration/src/onnx.rs`
- Modify: `crates/doc-restoration/src/lib.rs`

- [ ] **Step 1: `onnx.rs` を作成（最小 ONNX opset 17 protobuf テストヘルパ込み）**

`crates/doc-restoration/src/onnx.rs`:

```rust
use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::RestorationError;
use crate::types::{ModelSource, ModelSpec};

/// Computes the lowercase hex SHA-256 digest of `bytes`.
pub(crate) fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Reads model bytes from `ModelSource` and verifies `expected_sha256` when supplied.
pub(crate) fn load_and_verify_model_bytes(spec: &ModelSpec) -> Result<(Vec<u8>, String), RestorationError> {
    spec.validate()?;
    let bytes = match &spec.source {
        ModelSource::Path(path) => read_model_file(path)?,
        ModelSource::Bytes(raw) => raw.clone(),
    };
    if bytes.is_empty() {
        return Err(RestorationError::ModelLoadError(
            "model bytes are empty".to_string(),
        ));
    }
    let actual = compute_sha256_hex(&bytes);
    if let Some(expected) = &spec.expected_sha256 {
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(RestorationError::ModelLoadError(format!(
                "SHA-256 mismatch: expected {expected}, got {actual}"
            )));
        }
    }
    Ok((bytes, actual))
}

fn read_model_file(path: &Path) -> Result<Vec<u8>, RestorationError> {
    let resolved = if path.is_dir() {
        path.join("model.onnx")
    } else {
        path.to_path_buf()
    };
    if !resolved.is_file() {
        return Err(RestorationError::ModelLoadError(format!(
            "model file not found: {}",
            resolved.display()
        )));
    }
    fs::read(&resolved).map_err(|e| {
        RestorationError::ModelLoadError(format!("failed to read {}: {e}", resolved.display()))
    })
}

#[cfg(feature = "tract")]
mod backend {
    use std::collections::HashMap;
    use std::io::Cursor;
    use std::sync::{Arc, Mutex};

    use image::RgbImage;
    use tract_onnx::prelude::*;

    use super::load_and_verify_model_bytes;
    use crate::error::RestorationError;
    use crate::tiling::{merge_rgb_tiles, split_rgb_tiles};
    use crate::types::ModelSpec;

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct PlanKey {
        sha256: String,
        tile_size: usize,
        scale: usize,
    }

    struct TractPlan {
        model: RunnableModel<TypedFact, Box<dyn TypedOp>, Graph<TypedFact, Box<dyn TypedOp>>>,
        tile_size: usize,
        scale: usize,
    }

    #[derive(Default)]
    pub(crate) struct PlanCache {
        entries: Mutex<HashMap<PlanKey, Arc<TractPlan>>>,
    }

    impl PlanCache {
        pub(crate) fn get_or_build(
            &self,
            spec: &ModelSpec,
            use_cache: bool,
        ) -> Result<(String, bool), RestorationError> {
            let (plan, sha256, hit) = self.acquire(spec, use_cache)?;
            let _ = plan;
            Ok((sha256, hit))
        }

        pub(crate) fn run_tiled(
            &self,
            img: &RgbImage,
            spec: &ModelSpec,
            use_cache: bool,
        ) -> Result<RgbImage, RestorationError> {
            let (plan, _, _) = self.acquire(spec, use_cache)?;
            let (tiles, corners) = split_rgb_tiles(img, spec.tile_size, spec.overlap)?;
            let mut outputs = Vec::with_capacity(tiles.len());
            let t = plan.tile_size;
            for tile in tiles {
                let input: Tensor = tract_ndarray::Array4::from_shape_vec((1, 3, t, t), tile)
                    .map_err(|e| RestorationError::InferenceError(e.to_string()))?
                    .into();
                let res = plan
                    .model
                    .run(tvec!(input.into()))
                    .map_err(|e| RestorationError::InferenceError(e.to_string()))?;
                let out_tensor = res.first().ok_or_else(|| {
                    RestorationError::InferenceError("model produced no output tensor".to_string())
                })?;
                let expected = [1, 3, t * plan.scale, t * plan.scale];
                if out_tensor.shape() != expected {
                    return Err(RestorationError::ModelLoadError(format!(
                        "model output shape mismatch: expected {expected:?}, got {:?}",
                        out_tensor.shape()
                    )));
                }
                let data: Vec<f32> = out_tensor
                    .to_plain_array_view::<f32>()
                    .map_err(|e| RestorationError::InferenceError(e.to_string()))?
                    .iter()
                    .copied()
                    .collect();
                outputs.push(data);
            }
            let (w, h) = img.dimensions();
            merge_rgb_tiles(
                &outputs,
                &corners,
                h as usize * plan.scale,
                w as usize * plan.scale,
                t * plan.scale,
                spec.overlap * plan.scale,
                plan.scale,
            )
        }

        fn acquire(
            &self,
            spec: &ModelSpec,
            use_cache: bool,
        ) -> Result<(Arc<TractPlan>, String, bool), RestorationError> {
            let (bytes, sha256) = load_and_verify_model_bytes(spec)?;
            let key = PlanKey {
                sha256: sha256.clone(),
                tile_size: spec.tile_size,
                scale: spec.scale.factor(),
            };
            if use_cache {
                let guard = self
                    .entries
                    .lock()
                    .map_err(|_| RestorationError::InferenceError("plan cache poisoned".into()))?;
                if let Some(found) = guard.get(&key) {
                    return Ok((Arc::clone(found), sha256, true));
                }
            }

            let plan = Arc::new(build_plan(&bytes, spec.tile_size, spec.scale.factor())?);
            if use_cache {
                let mut guard = self
                    .entries
                    .lock()
                    .map_err(|_| RestorationError::InferenceError("plan cache poisoned".into()))?;
                guard.insert(key, Arc::clone(&plan));
            }
            Ok((plan, sha256, false))
        }
    }

    fn build_plan(bytes: &[u8], tile: usize, scale: usize) -> Result<TractPlan, RestorationError> {
        let mut cursor = Cursor::new(bytes);
        let optimized = tract_onnx::onnx()
            .model_for_read(&mut cursor)
            .map_err(|e| RestorationError::ModelLoadError(e.to_string()))?
            .with_input_fact(
                0,
                InferenceFact::dt_shape(f32::datum_type(), tvec!(1, 3, tile, tile)),
            )
            .map_err(|e| RestorationError::ModelLoadError(e.to_string()))?
            .into_optimized()
            .map_err(|e| RestorationError::ModelLoadError(e.to_string()))?;

        let out_fact = optimized
            .output_fact(0)
            .map_err(|e| RestorationError::ModelLoadError(e.to_string()))?;
        let actual_shape: Vec<usize> = out_fact
            .shape
            .as_concrete()
            .ok_or_else(|| {
                RestorationError::ModelLoadError("model output shape is not concrete".to_string())
            })?
            .to_vec();
        let expected_shape = vec![1, 3, tile * scale, tile * scale];
        if actual_shape != expected_shape {
            return Err(RestorationError::ModelLoadError(format!(
                "model output shape mismatch: expected {expected_shape:?}, got {actual_shape:?}"
            )));
        }

        let model = optimized
            .into_runnable()
            .map_err(|e| RestorationError::ModelLoadError(e.to_string()))?;
        Ok(TractPlan {
            model,
            tile_size: tile,
            scale,
        })
    }
}

#[cfg(not(feature = "tract"))]
mod backend {
    use image::RgbImage;

    use crate::error::RestorationError;
    use crate::types::ModelSpec;

    #[derive(Default)]
    pub(crate) struct PlanCache;

    impl PlanCache {
        pub(crate) fn get_or_build(
            &self,
            _spec: &ModelSpec,
            _use_cache: bool,
        ) -> Result<(String, bool), RestorationError> {
            Err(RestorationError::UnsupportedFeature(
                "tract feature is disabled; rebuild with default features enabled".to_string(),
            ))
        }

        pub(crate) fn run_tiled(
            &self,
            _img: &RgbImage,
            _spec: &ModelSpec,
            _use_cache: bool,
        ) -> Result<RgbImage, RestorationError> {
            Err(RestorationError::UnsupportedFeature(
                "tract feature is disabled; rebuild with default features enabled".to_string(),
            ))
        }
    }
}

pub(crate) use backend::PlanCache;

#[cfg(test)]
pub(crate) mod test_onnx_builder {
    fn push_varint(buf: &mut Vec<u8>, mut value: u64) {
        while value >= 0x80 {
            buf.push((value as u8 & 0x7f) | 0x80);
            value >>= 7;
        }
        buf.push(value as u8);
    }

    fn push_tag(buf: &mut Vec<u8>, field: u64, wire: u64) {
        push_varint(buf, (field << 3) | wire);
    }

    fn push_bytes(buf: &mut Vec<u8>, field: u64, data: &[u8]) {
        push_tag(buf, field, 2);
        push_varint(buf, data.len() as u64);
        buf.extend_from_slice(data);
    }

    fn push_int(buf: &mut Vec<u8>, field: u64, value: i64) {
        push_tag(buf, field, 0);
        push_varint(buf, value as u64);
    }

    fn encode_value_info(name: &str, dims: [i64; 4]) -> Vec<u8> {
        let mut shape = Vec::new();
        for d in dims {
            let mut dim = Vec::new();
            push_int(&mut dim, 1, d);
            push_bytes(&mut shape, 1, &dim);
        }
        let mut tensor_type = Vec::new();
        push_int(&mut tensor_type, 1, 1); // TensorProto.FLOAT
        push_bytes(&mut tensor_type, 2, &shape);
        let mut tp = Vec::new();
        push_bytes(&mut tp, 1, &tensor_type);
        let mut vi = Vec::new();
        push_bytes(&mut vi, 1, name.as_bytes());
        push_bytes(&mut vi, 2, &tp);
        vi
    }

    fn encode_attr_int(name: &str, value: i64) -> Vec<u8> {
        let mut a = Vec::new();
        push_bytes(&mut a, 1, name.as_bytes());
        push_int(&mut a, 3, value);
        push_int(&mut a, 20, 2); // AttributeProto.INT
        a
    }

    fn encode_attr_string(name: &str, value: &str) -> Vec<u8> {
        let mut a = Vec::new();
        push_bytes(&mut a, 1, name.as_bytes());
        push_bytes(&mut a, 5, value.as_bytes());
        push_int(&mut a, 20, 3); // AttributeProto.STRING
        a
    }

    fn encode_node(inputs: &[&str], outputs: &[&str], op: &str, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut n = Vec::new();
        for i in inputs {
            push_bytes(&mut n, 1, i.as_bytes());
        }
        for o in outputs {
            push_bytes(&mut n, 2, o.as_bytes());
        }
        push_bytes(&mut n, 4, op.as_bytes());
        for a in attrs {
            push_bytes(&mut n, 5, a);
        }
        n
    }

    fn wrap_model(graph: Vec<u8>) -> Vec<u8> {
        let mut opset = Vec::new();
        push_bytes(&mut opset, 1, b"");
        push_int(&mut opset, 2, 17);
        let mut model = Vec::new();
        push_int(&mut model, 1, 8); // ir_version = 8
        push_bytes(&mut model, 7, &graph);
        push_bytes(&mut model, 8, &opset);
        model
    }

    /// Minimal valid ONNX opset 17 `Identity` graph mapping `[1, 3, tile, tile]` -> `[1, 3, tile, tile]`.
    pub(crate) fn build_identity_1x_onnx(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let node = encode_node(&["x"], &["y"], "Identity", &[]);
        let mut graph = Vec::new();
        push_bytes(&mut graph, 1, &node);
        push_bytes(&mut graph, 2, b"identity_1x");
        push_bytes(&mut graph, 11, &encode_value_info("x", [1, 3, t, t]));
        push_bytes(&mut graph, 12, &encode_value_info("y", [1, 3, t, t]));
        wrap_model(graph)
    }

    /// Minimal valid ONNX opset 17 graph mapping `[1, 3, tile, tile]` -> `[1, 3, tile*2, tile*2]`
    /// via `Concat(axis=1)` + `DepthToSpace(blocksize=2, mode="DCR")`.
    pub(crate) fn build_upscale_2x_onnx(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let concat = encode_node(
            &["x", "x", "x", "x"],
            &["c"],
            "Concat",
            &[encode_attr_int("axis", 1)],
        );
        let d2s = encode_node(
            &["c"],
            &["y"],
            "DepthToSpace",
            &[
                encode_attr_int("blocksize", 2),
                encode_attr_string("mode", "DCR"),
            ],
        );
        let mut graph = Vec::new();
        push_bytes(&mut graph, 1, &concat);
        push_bytes(&mut graph, 1, &d2s);
        push_bytes(&mut graph, 2, b"upscale_2x");
        push_bytes(&mut graph, 11, &encode_value_info("x", [1, 3, t, t]));
        push_bytes(&mut graph, 12, &encode_value_info("y", [1, 3, t * 2, t * 2]));
        wrap_model(graph)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ScaleMode;

    #[test]
    fn sha256_verification_accepts_match_and_rejects_mismatch() {
        let data = b"tiny-model-bytes".to_vec();
        let digest = compute_sha256_hex(&data);
        let mut spec = ModelSpec::from_bytes(data.clone(), ScaleMode::X1);
        spec.expected_sha256 = Some(digest.clone());
        let (loaded, got) = load_and_verify_model_bytes(&spec).unwrap();
        assert_eq!(loaded, data);
        assert_eq!(got, digest);

        spec.expected_sha256 = Some("0".repeat(64));
        let err = load_and_verify_model_bytes(&spec).unwrap_err();
        assert!(matches!(err, RestorationError::ModelLoadError(_)));
    }

    #[test]
    fn missing_path_and_directory_model_resolution_fail_explicitly() {
        let dir = std::env::temp_dir().join(format!("docres_missing_{}", std::process::id()));
        let spec = ModelSpec::from_path(&dir, ScaleMode::X1);
        let err = load_and_verify_model_bytes(&spec).unwrap_err();
        assert!(matches!(err, RestorationError::ModelLoadError(_)));
    }

    #[cfg(feature = "tract")]
    #[test]
    fn tract_runs_1x_and_2x_models_checks_scale_and_caches_plan() {
        use image::Rgb;
        use test_onnx_builder::{build_identity_1x_onnx, build_upscale_2x_onnx};

        let cache = PlanCache::default();
        let mut img = RgbImage::new(20, 14);
        for y in 0..14 {
            for x in 0..20 {
                img.put_pixel(x, y, Rgb([(x * 10) as u8, (y * 15) as u8, 128]));
            }
        }

        let mut spec1 = ModelSpec::from_bytes(build_identity_1x_onnx(16), ScaleMode::X1);
        spec1.tile_size = 16;
        spec1.overlap = 4;
        let (_, hit1) = cache.get_or_build(&spec1, true).unwrap();
        let (_, hit2) = cache.get_or_build(&spec1, true).unwrap();
        assert!(!hit1);
        assert!(hit2);
        let out1 = cache.run_tiled(&img, &spec1, true).unwrap();
        assert_eq!(out1.dimensions(), (20, 14));
        let max_err = img
            .as_raw()
            .iter()
            .zip(out1.as_raw())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(max_err <= 1, "max_err={max_err}");

        // Scale mismatch: declare X2 for a 1x Identity graph.
        let mut mismatch = spec1.clone();
        mismatch.scale = ScaleMode::X2;
        let err = cache.run_tiled(&img, &mismatch, true).unwrap_err();
        assert!(matches!(err, RestorationError::ModelLoadError(_)));

        let mut spec2 = ModelSpec::from_bytes(build_upscale_2x_onnx(16), ScaleMode::X2);
        spec2.tile_size = 16;
        spec2.overlap = 4;
        let out2 = cache.run_tiled(&img, &spec2, true).unwrap();
        assert_eq!(out2.dimensions(), (40, 28));
    }
}
```

`crates/doc-restoration/src/lib.rs` に `mod onnx;` を追加する。

- [ ] **Step 2: テストを実行して通過を確認（`tract` あり / なし両方）**

Run: `cargo test --lib onnx`
Expected: PASS（3 tests passed）

Run: `cargo check --no-default-features`
Expected: PASS

- [ ] **Step 3: コミット**

```bash
git add crates/doc-restoration/src/onnx.rs crates/doc-restoration/src/lib.rs
git commit -m "feat: tract-onnx 0.23.11 ロード・SHA-256 検証・タイル推論・キャッシュを実装"
```

---

### Task 6: `Restorer` 統合 API・バッチ処理・全 BDD E2E テスト

**Files:**
- Create: `crates/doc-restoration/src/restorer.rs`
- Modify: `crates/doc-restoration/src/lib.rs`
- Create: `crates/doc-restoration/tests/restoration_e2e.rs`

- [ ] **Step 1: 全 BDD シナリオを網羅する E2E テスト（`tests/restoration_e2e.rs`）を作成**

`crates/doc-restoration/tests/restoration_e2e.rs`:

```rust
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use doc_restoration::{
    ClassicalConfig, ModelSpec, RegionPolicy, RestorationError, RestorationMethod, RestoreRequest,
    Restorer, RestorerConfig, ScaleMode, TextRegionConfig,
};
use image::{DynamicImage, GrayImage, Luma, Rgb, RgbImage};
use sha2::{Digest, Sha256};

fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in d {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn synthetic_page() -> DynamicImage {
    let mut img = RgbImage::from_pixel(128, 64, Rgb([236, 234, 228]));
    // Text-like strokes on left half.
    for row in [10u32, 26, 42] {
        for x in (10..56).step_by(6) {
            for dy in 0..9 {
                img.put_pixel(x, row + dy, Rgb([90, 90, 90]));
                img.put_pixel(x + 1, row + dy, Rgb([90, 90, 90]));
            }
            for dx in 0..4 {
                img.put_pixel(x + dx, row + 4, Rgb([90, 90, 90]));
            }
        }
    }
    // Saturated graphic/photo patch on right half.
    for y in 12..52 {
        for x in 76..116 {
            img.put_pixel(
                x,
                y,
                Rgb([
                    (185 + (x - 76)) as u8,
                    (65 + (y - 12)) as u8,
                    45,
                ]),
            );
        }
    }
    DynamicImage::ImageRgb8(img)
}

#[cfg(feature = "tract")]
mod minimal_onnx {
    fn varint(buf: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            buf.push((v as u8 & 0x7f) | 0x80);
            v >>= 7;
        }
        buf.push(v as u8);
    }
    fn bytes_field(buf: &mut Vec<u8>, field: u64, data: &[u8]) {
        varint(buf, (field << 3) | 2);
        varint(buf, data.len() as u64);
        buf.extend_from_slice(data);
    }
    fn int_field(buf: &mut Vec<u8>, field: u64, v: i64) {
        varint(buf, field << 3);
        varint(buf, v as u64);
    }
    fn value_info(name: &str, dims: [i64; 4]) -> Vec<u8> {
        let mut shape = Vec::new();
        for d in dims {
            let mut dim = Vec::new();
            int_field(&mut dim, 1, d);
            bytes_field(&mut shape, 1, &dim);
        }
        let mut tt = Vec::new();
        int_field(&mut tt, 1, 1);
        bytes_field(&mut tt, 2, &shape);
        let mut tp = Vec::new();
        bytes_field(&mut tp, 1, &tt);
        let mut vi = Vec::new();
        bytes_field(&mut vi, 1, name.as_bytes());
        bytes_field(&mut vi, 2, &tp);
        vi
    }
    fn attr_int(name: &str, v: i64) -> Vec<u8> {
        let mut a = Vec::new();
        bytes_field(&mut a, 1, name.as_bytes());
        int_field(&mut a, 3, v);
        int_field(&mut a, 20, 2);
        a
    }
    fn attr_str(name: &str, v: &str) -> Vec<u8> {
        let mut a = Vec::new();
        bytes_field(&mut a, 1, name.as_bytes());
        bytes_field(&mut a, 5, v.as_bytes());
        int_field(&mut a, 20, 3);
        a
    }
    fn node(inputs: &[&str], outputs: &[&str], op: &str, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut n = Vec::new();
        for i in inputs {
            bytes_field(&mut n, 1, i.as_bytes());
        }
        for o in outputs {
            bytes_field(&mut n, 2, o.as_bytes());
        }
        bytes_field(&mut n, 4, op.as_bytes());
        for a in attrs {
            bytes_field(&mut n, 5, a);
        }
        n
    }
    fn wrap(graph: Vec<u8>) -> Vec<u8> {
        let mut opset = Vec::new();
        bytes_field(&mut opset, 1, b"");
        int_field(&mut opset, 2, 17);
        let mut m = Vec::new();
        int_field(&mut m, 1, 8);
        bytes_field(&mut m, 7, &graph);
        bytes_field(&mut m, 8, &opset);
        m
    }
    pub fn identity_1x(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let mut g = Vec::new();
        bytes_field(&mut g, 1, &node(&["x"], &["y"], "Identity", &[]));
        bytes_field(&mut g, 2, b"id1x");
        bytes_field(&mut g, 11, &value_info("x", [1, 3, t, t]));
        bytes_field(&mut g, 12, &value_info("y", [1, 3, t, t]));
        wrap(g)
    }
    pub fn upscale_2x(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let mut g = Vec::new();
        bytes_field(
            &mut g,
            1,
            &node(&["x", "x", "x", "x"], &["c"], "Concat", &[attr_int("axis", 1)]),
        );
        bytes_field(
            &mut g,
            1,
            &node(
                &["c"],
                &["y"],
                "DepthToSpace",
                &[attr_int("blocksize", 2), attr_str("mode", "DCR")],
            ),
        );
        bytes_field(&mut g, 2, b"up2x");
        bytes_field(&mut g, 11, &value_info("x", [1, 3, t, t]));
        bytes_field(&mut g, 12, &value_info("y", [1, 3, t * 2, t * 2]));
        wrap(g)
    }
}

#[test]
fn bdd_classical_text_first_restores_1x_and_2x_and_protects_photo() {
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let page = synthetic_page();
    let orig_rgb = page.to_rgb8();

    for scale in [ScaleMode::X1, ScaleMode::X2] {
        let res = restorer
            .restore_image(
                &page,
                &RestoreRequest {
                    scale,
                    method: RestorationMethod::Classical(ClassicalConfig::default()),
                    region: RegionPolicy::TextPrioritized(TextRegionConfig::default()),
                },
            )
            .unwrap();
        let f = scale.factor() as u32;
        assert_eq!(
            (res.image.width(), res.image.height()),
            (128 * f, 64 * f)
        );
        assert!(!res.fallback_triggered);
        let stats = res.mask_stats.expect("mask stats");
        assert!(stats.text_pixel_ratio > 0.01);

        if scale == ScaleMode::X1 {
            let out_rgb = res.image.to_rgb8();
            assert_eq!(
                out_rgb.get_pixel(96, 32).0,
                orig_rgb.get_pixel(96, 32).0,
                "saturated photo interior must remain protected at 1x"
            );
            assert_ne!(
                out_rgb.get_pixel(10, 14).0,
                orig_rgb.get_pixel(10, 14).0,
                "text stroke must be enhanced"
            );
        }
    }
}

#[test]
fn bdd_original_mode_and_full_page_and_custom_mask_and_fallback() {
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let page = synthetic_page();

    let orig1 = restorer
        .restore_image(
            &page,
            &RestoreRequest {
                scale: ScaleMode::X1,
                method: RestorationMethod::Original,
                region: RegionPolicy::FullPage,
            },
        )
        .unwrap();
    assert_eq!(orig1.image.to_rgb8().as_raw(), page.to_rgb8().as_raw());

    let orig2 = restorer
        .restore_image(
            &page,
            &RestoreRequest {
                scale: ScaleMode::X2,
                method: RestorationMethod::Original,
                region: RegionPolicy::FullPage,
            },
        )
        .unwrap();
    assert_eq!((orig2.image.width(), orig2.image.height()), (256, 128));

    // Uniform image triggers safe fallback.
    let uniform = DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 64, Rgb([230, 230, 230])));
    let fb = restorer
        .restore_image(
            &uniform,
            &RestoreRequest {
                scale: ScaleMode::X1,
                method: RestorationMethod::Classical(ClassicalConfig::default()),
                region: RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            },
        )
        .unwrap();
    assert!(fb.fallback_triggered);
    assert!(fb.fallback_reason.is_some());

    // Custom mask mismatch returns InvalidInput.
    let bad_mask = GrayImage::from_pixel(10, 10, Luma([255]));
    let err = restorer
        .restore_image(
            &page,
            &RestoreRequest {
                scale: ScaleMode::X1,
                method: RestorationMethod::Classical(ClassicalConfig::default()),
                region: RegionPolicy::CustomMask(bad_mask),
            },
        )
        .unwrap_err();
    assert!(matches!(err, RestorationError::InvalidInput(_)));
}

#[cfg(feature = "tract")]
#[test]
fn bdd_onnx_1x_and_2x_with_sha256_and_warmup() {
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let page = synthetic_page();

    let m1 = minimal_onnx::identity_1x(32);
    let mut s1 = ModelSpec::from_bytes(m1.clone(), ScaleMode::X1);
    s1.tile_size = 32;
    s1.overlap = 4;
    s1.expected_sha256 = Some(sha256_hex(&m1));
    restorer.warmup(&s1).unwrap();
    let r1 = restorer
        .restore_image(
            &page,
            &RestoreRequest {
                scale: ScaleMode::X1,
                method: RestorationMethod::OnnxModel(s1.clone()),
                region: RegionPolicy::FullPage,
            },
        )
        .unwrap();
    assert_eq!((r1.image.width(), r1.image.height()), (128, 64));

    let m2 = minimal_onnx::upscale_2x(32);
    let mut s2 = ModelSpec::from_bytes(m2.clone(), ScaleMode::X2);
    s2.tile_size = 32;
    s2.overlap = 4;
    s2.expected_sha256 = Some(sha256_hex(&m2));
    let r2 = restorer
        .restore_image(
            &page,
            &RestoreRequest {
                scale: ScaleMode::X2,
                method: RestorationMethod::OnnxModel(s2),
                region: RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            },
        )
        .unwrap();
    assert_eq!((r2.image.width(), r2.image.height()), (256, 128));

    // Tampered SHA-256 must fail explicitly.
    s1.expected_sha256 = Some("f".repeat(64));
    let err = restorer
        .restore_image(
            &page,
            &RestoreRequest {
                scale: ScaleMode::X1,
                method: RestorationMethod::OnnxModel(s1),
                region: RegionPolicy::FullPage,
            },
        )
        .unwrap_err();
    assert!(matches!(err, RestorationError::ModelLoadError(_)));
}

#[test]
fn bdd_errors_on_pixel_limit_and_missing_model_and_supports_send_sync_batch() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Restorer>();

    let limited = Restorer::new(RestorerConfig {
        max_input_pixels: 1000,
        ..RestorerConfig::default()
    })
    .unwrap();
    let page = synthetic_page();
    let err = limited
        .restore_image(
            &page,
            &RestoreRequest {
                scale: ScaleMode::X1,
                method: RestorationMethod::Classical(ClassicalConfig::default()),
                region: RegionPolicy::FullPage,
            },
        )
        .unwrap_err();
    assert!(matches!(err, RestorationError::ImageTooLarge { .. }));

    let missing = ModelSpec::from_path("/nonexistent/model.onnx", ScaleMode::X1);
    let restorer = Arc::new(Restorer::new(RestorerConfig::default()).unwrap());
    let err2 = restorer
        .restore_image(
            &page,
            &RestoreRequest {
                scale: ScaleMode::X1,
                method: RestorationMethod::OnnxModel(missing),
                region: RegionPolicy::FullPage,
            },
        )
        .unwrap_err();
    assert!(matches!(err2, RestorationError::ModelLoadError(_)));

    let done = AtomicUsize::new(0);
    let pages = vec![page.clone(), page.clone(), page];
    let results = restorer.restore_batch(
        &pages,
        &RestoreRequest {
            scale: ScaleMode::X1,
            method: RestorationMethod::Classical(ClassicalConfig::default()),
            region: RegionPolicy::TextPrioritized(TextRegionConfig::default()),
        },
        |_completed, total| {
            assert_eq!(total, 3);
            done.fetch_add(1, Ordering::Relaxed);
        },
    );
    assert_eq!(results.len(), 3);
    assert!(results.iter().all(Result::is_ok));
    assert_eq!(done.load(Ordering::Relaxed), 3);
}
```

- [ ] **Step 2: `src/restorer.rs` を実装し、`src/lib.rs` を更新**

`crates/doc-restoration/src/restorer.rs`:

```rust
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use image::{DynamicImage, GrayImage, RgbImage};
use rayon::prelude::*;

use crate::classical::{restore_classical_1x, restore_classical_2x, upscale_original_2x};
use crate::error::RestorationError;
use crate::mask::{estimate_text_mask, feather_blend};
use crate::onnx::PlanCache;
use crate::types::{
    MaskStats, ModelSpec, RegionPolicy, RestorationMethod, RestorationResult, RestoreRequest,
    RestorerConfig, ScaleMode, TextRegionConfig,
};

/// Thread-safe (`Send + Sync`) entry point for 1x/2x text-first document restoration.
pub struct Restorer {
    cfg: RestorerConfig,
    cache: PlanCache,
}

impl Restorer {
    pub fn new(cfg: RestorerConfig) -> Result<Self, RestorationError> {
        cfg.validate()?;
        Ok(Self {
            cfg,
            cache: PlanCache::default(),
        })
    }

    pub fn config(&self) -> &RestorerConfig {
        &self.cfg
    }

    /// Pre-loads and optimizes a local ONNX model into the plan cache.
    pub fn warmup(&self, spec: &ModelSpec) -> Result<(), RestorationError> {
        spec.validate()?;
        self.cache.get_or_build(spec, self.cfg.use_plan_cache)?;
        Ok(())
    }

    /// Estimates the text soft mask for visualization and diagnostics.
    pub fn estimate_text_mask(
        &self,
        img: &DynamicImage,
        cfg: &TextRegionConfig,
    ) -> Result<GrayImage, RestorationError> {
        cfg.validate()?;
        let rgb = img.to_rgb8();
        self.check_pixel_limit(&rgb)?;
        Ok(estimate_text_mask(&rgb, cfg).0)
    }

    /// Restores a single image according to `req`.
    pub fn restore_image(
        &self,
        img: &DynamicImage,
        req: &RestoreRequest,
    ) -> Result<RestorationResult, RestorationError> {
        let start = Instant::now();
        let rgb = img.to_rgb8();
        self.check_pixel_limit(&rgb)?;

        if let RestorationMethod::OnnxModel(ref spec) = req.method {
            spec.validate()?;
            if spec.scale != req.scale {
                return Err(RestorationError::ModelLoadError(format!(
                    "model scale {:?} does not match requested scale {:?}",
                    spec.scale, req.scale
                )));
            }
        }
        if let RestorationMethod::Classical(ref ccfg) = req.method {
            ccfg.validate()?;
        }

        let (mask_opt, mask_stats) = match &req.region {
            RegionPolicy::FullPage => (None, None),
            RegionPolicy::TextPrioritized(tcfg) => {
                tcfg.validate()?;
                let (mask, stats) = estimate_text_mask(&rgb, tcfg);
                (Some(mask), Some(stats))
            }
            RegionPolicy::CustomMask(mask) => {
                if mask.dimensions() != rgb.dimensions() {
                    return Err(RestorationError::InvalidInput(format!(
                        "custom mask dimensions {:?} do not match image {:?}",
                        mask.dimensions(),
                        rgb.dimensions()
                    )));
                }
                let stats = summarize_mask(mask);
                (Some(mask.clone()), Some(stats))
            }
        };

        let (fallback_triggered, fallback_reason) = match mask_stats {
            Some(s) if s.fallback_triggered => (
                true,
                Some("no text region detected; preserved background path".to_string()),
            ),
            _ => (false, None),
        };

        let bg = match req.scale {
            ScaleMode::X1 => rgb.clone(),
            ScaleMode::X2 => upscale_original_2x(&rgb),
        };

        let output = if fallback_triggered || matches!(req.method, RestorationMethod::Original) {
            bg
        } else {
            let text_path = match &req.method {
                RestorationMethod::Original => unreachable!(),
                RestorationMethod::Classical(ccfg) => match req.scale {
                    ScaleMode::X1 => restore_classical_1x(&rgb, ccfg),
                    ScaleMode::X2 => restore_classical_2x(&rgb, ccfg),
                },
                RestorationMethod::OnnxModel(spec) => {
                    self.cache.run_tiled(&rgb, spec, self.cfg.use_plan_cache)?
                }
            };
            match mask_opt {
                Some(ref mask) => feather_blend(&text_path, &bg, mask),
                None => text_path,
            }
        };

        Ok(RestorationResult {
            image: DynamicImage::ImageRgb8(output),
            scale: req.scale,
            elapsed: start.elapsed(),
            mask_stats,
            fallback_triggered,
            fallback_reason,
        })
    }

    /// Restores multiple pages, preserving input order and invoking `on_progress(done, total)`.
    pub fn restore_batch<F>(
        &self,
        images: &[DynamicImage],
        req: &RestoreRequest,
        on_progress: F,
    ) -> Vec<Result<RestorationResult, RestorationError>>
    where
        F: Fn(usize, usize) + Sync,
    {
        let total = images.len();
        let completed = AtomicUsize::new(0);
        let run_one = |img: &DynamicImage| {
            let res = self.restore_image(img, req);
            let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
            on_progress(done, total);
            res
        };
        if self.cfg.threads == 1 {
            images.iter().map(run_one).collect()
        } else {
            images.par_iter().map(run_one).collect()
        }
    }

    fn check_pixel_limit(&self, img: &RgbImage) -> Result<(), RestorationError> {
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return Err(RestorationError::InvalidInput("empty image".to_string()));
        }
        let pixels = u64::from(w) * u64::from(h);
        if pixels > self.cfg.max_input_pixels {
            return Err(RestorationError::ImageTooLarge {
                width: w,
                height: h,
                pixels,
                max_pixels: self.cfg.max_input_pixels,
            });
        }
        Ok(())
    }
}

fn summarize_mask(mask: &GrayImage) -> MaskStats {
    let total = mask.pixels().len();
    if total == 0 {
        return MaskStats {
            mean_weight: 0.0,
            text_pixel_ratio: 0.0,
            fallback_triggered: true,
        };
    }
    let mut sum = 0.0f32;
    let mut high = 0usize;
    for p in mask.pixels() {
        let w = f32::from(p[0]) / 255.0;
        sum += w;
        if w >= 0.5 {
            high += 1;
        }
    }
    MaskStats {
        mean_weight: sum / total as f32,
        text_pixel_ratio: high as f32 / total as f32,
        fallback_triggered: high == 0,
    }
}
```

`crates/doc-restoration/src/lib.rs`:

```rust
//! Pure-Rust text-first 1x/2x document restoration and super-resolution library.
//!
//! ```
//! use doc_restoration::{
//!     ClassicalConfig, RegionPolicy, RestorationMethod, RestoreRequest,
//!     Restorer, RestorerConfig, ScaleMode, TextRegionConfig,
//! };
//! use image::{DynamicImage, Rgb, RgbImage};
//!
//! let restorer = Restorer::new(RestorerConfig::default()).unwrap();
//! let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(32, 32, Rgb([240, 240, 240])));
//! let res = restorer.restore_image(&img, &RestoreRequest {
//!     scale: ScaleMode::X1,
//!     method: RestorationMethod::Classical(ClassicalConfig::default()),
//!     region: RegionPolicy::TextPrioritized(TextRegionConfig::default()),
//! }).unwrap();
//! assert_eq!((res.image.width(), res.image.height()), (32, 32));
//! ```

mod classical;
pub mod error;
mod mask;
mod onnx;
pub mod restorer;
mod tiling;
pub mod types;

pub use error::RestorationError;
pub use restorer::Restorer;
pub use types::{
    ClassicalConfig, MaskStats, ModelSource, ModelSpec, RegionPolicy, RestorationMethod,
    RestorationResult, RestoreRequest, RestorerConfig, ScaleMode, TextRegionConfig,
};
```

- [ ] **Step 3: テストを実行して通過を確認**

Run: `cargo test`
Expected: PASS（全単体テスト・`pure_rust_guard`・`restoration_e2e` が OK）

- [ ] **Step 4: コミット**

```bash
git add crates/doc-restoration/src/restorer.rs crates/doc-restoration/src/lib.rs crates/doc-restoration/tests/restoration_e2e.rs
git commit -m "feat: Restorer 統合 API・バッチ処理・PBI-34 BDD E2E テストを追加"
```

---

### Task 7: 最終検証ゲート・結果メモ作成・台帳更新

**Files:**
- Create: `pbi/archive/2026-12-23-34-backlog-workspace-core-text-first-restoration-lib-results.md`
- Modify: `pbi/README.md`
- Modify: `pbi/2026-12-20-00-backlog-license-clean-document-restoration-research.md`

- [ ] **Step 1: 全検証コマンドを実行**

Run:
```bash
cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test && cargo test --doc && cargo check -p doc-restoration --no-default-features && cargo test -p doc-restoration --no-default-features --lib
```
Expected: すべて終了コード 0、警告ゼロ。

Run: `make ci`
Expected: Python 研究テスト全緑（`OK`）、`scripts/check-docs-charset.py` 終了コード 0。

- [ ] **Step 2: 結果メモを作成し、台帳を更新**

`pbi/archive/2026-12-23-34-backlog-workspace-core-text-first-restoration-lib-results.md` に、実行環境（`rustc`/`cargo` バージョン）、実装した公開 API、実測したテスト件数・コマンド結果、`Cargo.lock` 純 Rust ガード確認、未実施事項（実モデル重み接続・CLI/PDF は PBI-35・GUI は PBI-36）を記録する。`pbi/README.md` と `pbi/2026-12-20-00-backlog-license-clean-document-restoration-research.md` の PBI-34 状態を「完了（結果メモリンク付き）」へ、PBI-35 を「READY（着手可）」へ更新する。

- [ ] **Step 3: CP932 検査とコミット**

Run: `make docs-charset`
Expected: 終了コード 0。

```bash
git add pbi/2026-12-23-34-backlog-workspace-core-text-first-restoration-lib-results.md pbi/README.md pbi/2026-12-20-00-backlog-license-clean-document-restoration-research.md
git commit -m "docs: PBI-34 完了結果メモを追加し台帳を更新"
```
