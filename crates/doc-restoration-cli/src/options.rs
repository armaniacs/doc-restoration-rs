use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use doc_restoration::{
    BackgroundPolicy, ClassicalConfig, ModelSpec, RegionPolicy, RestorationMethod, RestoreRequest,
    ScaleMode, TextRegionConfig,
};
use serde::{Deserialize, Serialize};

use crate::error::AppError;

/// Supported input document/image formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputFormat {
    Pdf,
    Png,
    Jpeg,
    WebP,
}

/// Supported output document/image formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Pdf,
    Png,
    Jpeg,
    WebP,
}

/// Restoration method choice shared across CLI flags and GUI controls.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum MethodChoice {
    Original,
    Classical,
    Onnx {
        model_path: PathBuf,
        expected_sha256: Option<String>,
        tile_size: usize,
        overlap: usize,
    },
}

impl MethodChoice {
    /// Builds the `ModelSpec` for ONNX choices from the shared option fields.
    /// Returns `None` for non-ONNX methods.
    pub fn to_model_spec(&self, scale: ScaleMode) -> Option<ModelSpec> {
        match self {
            Self::Onnx {
                model_path,
                expected_sha256,
                tile_size,
                overlap,
            } => {
                let mut spec = ModelSpec::from_path(model_path, scale);
                spec.expected_sha256 = expected_sha256.clone();
                spec.tile_size = *tile_size;
                spec.overlap = *overlap;
                Some(spec)
            }
            Self::Original | Self::Classical => None,
        }
    }
}

/// Spatial routing policy choice shared across CLI flags and GUI controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RegionChoice {
    TextFirst,
    FullPage,
}

/// Progress update emitted during multi-page restore or compare runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub current_page: usize,
    pub total_pages: usize,
    pub phase: String,
    pub elapsed_ms: u64,
}

/// Shared typed options for restoring a PDF, JPEG, PNG, or WebP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreOptions {
    pub scale: ScaleMode,
    pub method: MethodChoice,
    pub region: RegionChoice,
    #[serde(default)]
    pub background: BackgroundPolicy,
    pub classical: ClassicalConfig,
    pub text_region: TextRegionConfig,
    pub dpi: f32,
    pub jpeg_quality: u8,
    #[serde(default = "default_webp_quality")]
    pub webp_quality: u8,
    /// Optional 1-based page selection expression (e.g., `"1-3,5"`).
    pub pages: Option<String>,
    pub max_input_pixels: u64,
}

fn default_webp_quality() -> u8 {
    90
}

impl Default for RestoreOptions {
    fn default() -> Self {
        Self {
            scale: ScaleMode::X1,
            method: MethodChoice::Classical,
            region: RegionChoice::TextFirst,
            background: BackgroundPolicy::WhitenPaper,
            classical: ClassicalConfig::default(),
            text_region: TextRegionConfig::default(),
            dpi: 150.0,
            jpeg_quality: 90,
            webp_quality: 90,
            pages: None,
            max_input_pixels: 25_000_000,
        }
    }
}

impl RestoreOptions {
    pub fn validate(&self) -> Result<(), AppError> {
        if !self.dpi.is_finite() || !(36.0..=600.0).contains(&self.dpi) {
            return Err(AppError::InvalidInput(format!(
                "dpi must be finite and in 36..=600, got {}",
                self.dpi
            )));
        }
        if !(1..=100).contains(&self.jpeg_quality) {
            return Err(AppError::InvalidInput(format!(
                "jpeg_quality must be in 1..=100, got {}",
                self.jpeg_quality
            )));
        }
        if !(1..=100).contains(&self.webp_quality) {
            return Err(AppError::InvalidInput(format!(
                "webp_quality must be in 1..=100, got {}",
                self.webp_quality
            )));
        }
        if self.max_input_pixels == 0 {
            return Err(AppError::InvalidInput(
                "max_input_pixels must be >= 1".to_string(),
            ));
        }
        self.classical.validate()?;
        self.text_region.validate()?;
        if let Some(spec) = self.method.to_model_spec(self.scale) {
            spec.validate()?;
        }
        Ok(())
    }

    pub fn to_restore_request(&self) -> Result<RestoreRequest, AppError> {
        self.validate()?;
        Ok(self.build_request_for_method(&self.method))
    }

    pub fn build_request_for_method(&self, choice: &MethodChoice) -> RestoreRequest {
        let method = match choice {
            MethodChoice::Original => RestorationMethod::Original,
            MethodChoice::Classical => RestorationMethod::Classical(self.classical.clone()),
            MethodChoice::Onnx { .. } => RestorationMethod::OnnxModel(
                choice
                    .to_model_spec(self.scale)
                    .expect("ONNX choice always yields a model spec"),
            ),
        };
        let region = match self.region {
            RegionChoice::TextFirst => RegionPolicy::TextPrioritized(self.text_region.clone()),
            RegionChoice::FullPage => RegionPolicy::FullPage,
        };
        RestoreRequest {
            scale: self.scale,
            method,
            region,
            background: self.background,
        }
    }
}

/// Detects supported input format from file extension.
pub fn detect_input_format(path: &Path) -> Result<InputFormat, AppError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => Ok(InputFormat::Pdf),
        "png" => Ok(InputFormat::Png),
        "jpg" | "jpeg" => Ok(InputFormat::Jpeg),
        "webp" => Ok(InputFormat::WebP),
        _ => Err(AppError::UnsupportedFormat(format!(
            "unsupported input extension for {} (expected pdf, png, jpg, jpeg, or webp)",
            path.display()
        ))),
    }
}

/// Detects supported output format from file extension.
pub fn detect_output_format(path: &Path) -> Result<OutputFormat, AppError> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "pdf" => Ok(OutputFormat::Pdf),
        "png" => Ok(OutputFormat::Png),
        "jpg" | "jpeg" => Ok(OutputFormat::Jpeg),
        "webp" => Ok(OutputFormat::WebP),
        _ => Err(AppError::UnsupportedFormat(format!(
            "unsupported output extension for {} (expected pdf, png, jpg, jpeg, or webp)",
            path.display()
        ))),
    }
}

/// Parses a 1-based page selection string such as `"1-3,5"` into sorted unique page numbers.
pub fn parse_page_range(spec: &str, total_pages: usize) -> Result<Vec<usize>, AppError> {
    if total_pages == 0 {
        return Err(AppError::InvalidInput(
            "document contains no pages".to_string(),
        ));
    }
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("empty page range".to_string()));
    }
    let mut selected = BTreeSet::new();
    for part in trimmed.split(',') {
        let token = part.trim();
        if token.is_empty() {
            return Err(AppError::InvalidInput(format!(
                "invalid page token in '{spec}'"
            )));
        }
        if let Some((a, b)) = token.split_once('-') {
            let start = parse_one_page(a.trim(), total_pages)?;
            let end = parse_one_page(b.trim(), total_pages)?;
            if start > end {
                return Err(AppError::InvalidInput(format!(
                    "reversed page range '{token}' (start > end)"
                )));
            }
            for p in start..=end {
                selected.insert(p);
            }
        } else {
            selected.insert(parse_one_page(token, total_pages)?);
        }
    }
    Ok(selected.into_iter().collect())
}

fn parse_one_page(token: &str, total_pages: usize) -> Result<usize, AppError> {
    let page: usize = token
        .parse()
        .map_err(|_| AppError::InvalidInput(format!("invalid page number '{token}'")))?;
    if page == 0 || page > total_pages {
        return Err(AppError::InvalidInput(format!(
            "page {page} is out of range 1..={total_pages}"
        )));
    }
    Ok(page)
}

/// Parses comma-separated compare methods: `original`, `classical`, `onnx:<path>`.
pub fn parse_compare_methods(
    spec: &str,
    tile_size: usize,
    overlap: usize,
) -> Result<Vec<(String, MethodChoice)>, AppError> {
    let mut out = Vec::new();
    let mut onnx_idx = 0usize;
    for raw in spec.split(',') {
        let token = raw.trim();
        if token.is_empty() {
            return Err(AppError::InvalidInput(format!(
                "empty method token in '{spec}'"
            )));
        }
        if token.eq_ignore_ascii_case("original") {
            out.push(("original".to_string(), MethodChoice::Original));
        } else if token.eq_ignore_ascii_case("classical") {
            out.push(("classical".to_string(), MethodChoice::Classical));
        } else if let Some(path_str) = token.strip_prefix("onnx:") {
            let trimmed = path_str.trim();
            if trimmed.is_empty() {
                return Err(AppError::InvalidInput(
                    "onnx:<path> requires a non-empty model path".to_string(),
                ));
            }
            onnx_idx += 1;
            let label = format!("onnx-{onnx_idx}");
            out.push((
                label,
                MethodChoice::Onnx {
                    model_path: PathBuf::from(trimmed),
                    expected_sha256: None,
                    tile_size,
                    overlap,
                },
            ));
        } else {
            return Err(AppError::InvalidInput(format!(
                "unknown compare method '{token}' (expected original, classical, or onnx:<path>)"
            )));
        }
    }
    if out.is_empty() {
        return Err(AppError::InvalidInput(
            "at least one compare method is required".to_string(),
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_page_range_handles_singles_ranges_dedup_and_errors() {
        assert_eq!(parse_page_range("1,3-5,4", 6).unwrap(), vec![1, 3, 4, 5]);
        assert_eq!(parse_page_range("2", 2).unwrap(), vec![2]);
        assert!(parse_page_range("0", 3).is_err());
        assert!(parse_page_range("4", 3).is_err());
        assert!(parse_page_range("3-1", 5).is_err());
        assert!(parse_page_range("", 5).is_err());
        assert!(parse_page_range("1,,2", 5).is_err());
    }

    #[test]
    fn parse_compare_methods_validates_entries() {
        let parsed = parse_compare_methods("original,classical,onnx:/tmp/a.onnx", 256, 16).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].0, "original");
        assert_eq!(parsed[1].0, "classical");
        assert_eq!(parsed[2].0, "onnx-1");
        assert!(parse_compare_methods("onnx:", 256, 16).is_err());
        assert!(parse_compare_methods("bogus", 256, 16).is_err());
    }

    #[test]
    fn restore_options_validate_bounds() {
        assert!(RestoreOptions::default().validate().is_ok());

        let bad_dpi = RestoreOptions {
            dpi: 10.0,
            ..RestoreOptions::default()
        };
        assert!(bad_dpi.validate().is_err());

        let bad_q = RestoreOptions {
            jpeg_quality: 0,
            ..RestoreOptions::default()
        };
        assert!(bad_q.validate().is_err());

        let bad_webp_q = RestoreOptions {
            webp_quality: 0,
            ..RestoreOptions::default()
        };
        assert!(bad_webp_q.validate().is_err());
        let too_high_webp_q = RestoreOptions {
            webp_quality: 101,
            ..RestoreOptions::default()
        };
        assert!(too_high_webp_q.validate().is_err());
        let min_webp_q = RestoreOptions {
            webp_quality: 1,
            ..RestoreOptions::default()
        };
        assert!(min_webp_q.validate().is_ok());
        let max_webp_q = RestoreOptions {
            webp_quality: 100,
            ..RestoreOptions::default()
        };
        assert!(max_webp_q.validate().is_ok());
    }

    #[test]
    fn restore_options_deserialize_legacy_json_without_webp_quality() {
        let mut value = serde_json::to_value(RestoreOptions::default()).unwrap();
        value.as_object_mut().unwrap().remove("webp_quality");
        let parsed: RestoreOptions = serde_json::from_value(value).unwrap();
        assert_eq!(parsed.webp_quality, 90);
        let json = serde_json::to_value(RestoreOptions::default()).unwrap();
        assert_eq!(json.get("webp_quality").and_then(|v| v.as_u64()), Some(90));
    }

    #[test]
    fn onnx_model_spec_conversion_is_shared_between_validation_and_request() {
        let opts = RestoreOptions {
            scale: ScaleMode::X2,
            method: MethodChoice::Onnx {
                model_path: PathBuf::from("/tmp/model.onnx"),
                expected_sha256: Some("a".repeat(64)),
                tile_size: 128,
                overlap: 16,
            },
            ..RestoreOptions::default()
        };
        opts.validate().unwrap();
        let req = opts.to_restore_request().unwrap();
        let expected = opts.method.to_model_spec(opts.scale).unwrap();
        assert_eq!(expected.scale, ScaleMode::X2);
        assert_eq!(expected.tile_size, 128);
        assert_eq!(expected.overlap, 16);
        match req.method {
            RestorationMethod::OnnxModel(spec) => {
                assert_eq!(spec.scale, expected.scale);
                assert_eq!(spec.tile_size, expected.tile_size);
                assert_eq!(spec.overlap, expected.overlap);
                assert_eq!(spec.expected_sha256, expected.expected_sha256);
                assert!(matches!(spec.source, doc_restoration::ModelSource::Path(_)));
            }
            other => panic!("expected ONNX method, got {other:?}"),
        }

        let invalid = RestoreOptions {
            method: MethodChoice::Onnx {
                model_path: PathBuf::from("/tmp/model.onnx"),
                expected_sha256: None,
                tile_size: 7,
                overlap: 0,
            },
            ..RestoreOptions::default()
        };
        assert!(invalid.validate().is_err());
        assert!(invalid
            .method
            .to_model_spec(ScaleMode::X1)
            .unwrap()
            .validate()
            .is_err());
    }

    #[test]
    fn format_detection_checks_extensions() {
        assert_eq!(
            detect_input_format(Path::new("a.PDF")).unwrap(),
            InputFormat::Pdf
        );
        assert_eq!(
            detect_input_format(Path::new("a.jpg")).unwrap(),
            InputFormat::Jpeg
        );
        assert_eq!(
            detect_input_format(Path::new("a.WEBP")).unwrap(),
            InputFormat::WebP
        );
        assert_eq!(
            detect_output_format(Path::new("out.png")).unwrap(),
            OutputFormat::Png
        );
        assert_eq!(
            detect_output_format(Path::new("out.webp")).unwrap(),
            OutputFormat::WebP
        );
        let bad_in = detect_input_format(Path::new("a.bmp")).unwrap_err();
        assert!(bad_in.to_string().contains("webp"));
        let bad_out = detect_output_format(Path::new("a.tiff")).unwrap_err();
        assert!(bad_out.to_string().contains("webp"));
        assert_eq!(
            serde_json::to_string(&InputFormat::WebP).unwrap(),
            "\"webp\""
        );
        assert_eq!(
            serde_json::to_string(&OutputFormat::WebP).unwrap(),
            "\"webp\""
        );
    }
}
