use std::path::PathBuf;
use std::sync::Arc;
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

/// Preset strength levels for print-like deterministic classical restoration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClassicalPreset {
    /// Gentle whitening and darkening for already clean scans.
    Mild,
    /// Balanced print-like contrast, whitening, and edge sharpening.
    Standard,
    /// Strong ink darkening and edge sharpening for lightly faded scans.
    Crisp,
}

fn default_despeckle_max_area() -> usize {
    9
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
    /// Local radius for paper background estimation (`1..=64`).
    pub blur_radius: usize,
    /// Maximum pixel area of isolated margin specks to remove (`0..=64`, `0` disables).
    #[serde(default = "default_despeckle_max_area")]
    pub despeckle_max_area: usize,
}

impl ClassicalConfig {
    /// Returns tuned parameters for the selected print-like restoration preset.
    pub fn from_preset(preset: ClassicalPreset) -> Self {
        match preset {
            ClassicalPreset::Mild => Self {
                whiten_strength: 0.45,
                darken_strength: 0.45,
                sharpen_amount: 0.80,
                noise_deadzone: 0.025,
                blur_radius: 12,
                despeckle_max_area: 4,
            },
            ClassicalPreset::Standard => Self {
                whiten_strength: 0.70,
                darken_strength: 0.70,
                sharpen_amount: 1.35,
                noise_deadzone: 0.015,
                blur_radius: 12,
                despeckle_max_area: 9,
            },
            ClassicalPreset::Crisp => Self {
                whiten_strength: 0.88,
                darken_strength: 0.90,
                sharpen_amount: 1.90,
                noise_deadzone: 0.010,
                blur_radius: 14,
                despeckle_max_area: 16,
            },
        }
    }
}

impl Default for ClassicalConfig {
    fn default() -> Self {
        Self::from_preset(ClassicalPreset::Standard)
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
        if self.despeckle_max_area > 64 {
            return Err(RestorationError::InvalidInput(format!(
                "despeckle_max_area must be in 0..=64, got {}",
                self.despeckle_max_area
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
    /// In-memory ONNX bytes that still need size/SHA-256 verification on resolve.
    Bytes(Arc<Vec<u8>>),
    /// Bytes already verified against a manifest digest (no re-read or re-hash on resolve).
    VerifiedBytes { bytes: Arc<Vec<u8>>, sha256: String },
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
            source: ModelSource::Bytes(Arc::new(bytes)),
            expected_sha256: None,
            scale,
            tile_size: 256,
            overlap: 16,
        }
    }

    pub fn validate(&self) -> Result<(), RestorationError> {
        if let ModelSource::VerifiedBytes { bytes, sha256 } = &self.source {
            if bytes.is_empty() {
                return Err(RestorationError::ModelLoadError(
                    "model bytes are empty".to_string(),
                ));
            }
            if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(RestorationError::ModelLoadError(
                    "verified model sha256 must be a 64-character hexadecimal string".to_string(),
                ));
            }
            if let Some(expected) = &self.expected_sha256 {
                if !sha256.eq_ignore_ascii_case(expected) {
                    return Err(RestorationError::ModelLoadError(format!(
                        "SHA-256 mismatch: expected {expected}, got {sha256}"
                    )));
                }
            }
        }
        match validate_tile_overlap(self.tile_size, self.overlap) {
            Ok(()) => {}
            Err(TilingError::TileTooSmall { tile_size }) => {
                return Err(RestorationError::InvalidInput(format!(
                    "tile_size must be >= 8, got {tile_size}"
                )));
            }
            Err(TilingError::OverlapTooLarge { tile_size, overlap }) => {
                return Err(RestorationError::InvalidInput(format!(
                    "overlap ({overlap}) must be < tile_size / 2 ({})",
                    tile_size / 2
                )));
            }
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
            contrast_threshold: 0.06,
            edge_threshold: 0.06,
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

/// Paper-background whitening policy for printer-friendly output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BackgroundPolicy {
    /// Preserve the raw background path without print-white paper normalization.
    KeepOriginal,
    /// Normalize blank paper margins and scanner shading to pure white (`RGB(255, 255, 255)`)
    /// while protecting saturated graphics, dense halftones, and shaded gray figures.
    #[default]
    WhitenPaper,
}

/// Request parameters for a single restoration call.
#[derive(Debug, Clone)]
pub struct RestoreRequest {
    pub scale: ScaleMode,
    pub method: RestorationMethod,
    pub region: RegionPolicy,
    pub background: BackgroundPolicy,
}

impl RestoreRequest {
    /// Builds a restoration request using the default printer-friendly paper policy.
    pub fn new(scale: ScaleMode, method: RestorationMethod, region: RegionPolicy) -> Self {
        Self {
            scale,
            method,
            region,
            background: BackgroundPolicy::default(),
        }
    }

    /// Overrides the paper-background whitening policy for this request.
    pub fn with_background(mut self, background: BackgroundPolicy) -> Self {
        self.background = background;
        self
    }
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
    /// The soft text mask actually used to blend the restored text path over the background
    /// path. `None` when no blend mask was applied (`FullPage`, `Original`, or safe fallback).
    pub used_mask: Option<GrayImage>,
    pub fallback_triggered: bool,
    pub fallback_reason: Option<String>,
}

/// Shared tiling invariant result used by model specs, manifests, and tile planning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TilingError {
    TileTooSmall { tile_size: usize },
    OverlapTooLarge { tile_size: usize, overlap: usize },
}

/// Single source of truth for static tile invariants (`tile_size >= 8`,
/// `0 <= overlap < tile_size / 2`). Callers keep their public error variants.
pub(crate) fn validate_tile_overlap(tile_size: usize, overlap: usize) -> Result<(), TilingError> {
    if tile_size < 8 {
        return Err(TilingError::TileTooSmall { tile_size });
    }
    if overlap >= tile_size / 2 {
        return Err(TilingError::OverlapTooLarge { tile_size, overlap });
    }
    Ok(())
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
        let cfg = ClassicalConfig {
            whiten_strength: 1.1,
            ..ClassicalConfig::default()
        };
        assert!(cfg.validate().is_err());

        let cfg = ClassicalConfig {
            sharpen_amount: f32::NAN,
            ..ClassicalConfig::default()
        };
        assert!(cfg.validate().is_err());

        let cfg = ClassicalConfig {
            blur_radius: 0,
            ..ClassicalConfig::default()
        };
        assert!(cfg.validate().is_err());

        let cfg = ClassicalConfig {
            despeckle_max_area: 65,
            ..ClassicalConfig::default()
        };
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
        let tcfg = TextRegionConfig {
            dilate_radius: 17,
            ..TextRegionConfig::default()
        };
        assert!(tcfg.validate().is_err());

        let rcfg = RestorerConfig {
            max_input_pixels: 0,
            ..RestorerConfig::default()
        };
        assert!(rcfg.validate().is_err());
    }
}
