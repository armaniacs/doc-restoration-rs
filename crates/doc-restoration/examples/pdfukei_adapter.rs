//! Standalone adapter example illustrating how an external Rust application
//! (such as `pdfukei`) integrates `doc-restoration` with:
//! - Exact-version dependency (`doc-restoration = "=0.1.0"`)
//! - Separated offline local model store verified by `ModelManifest::official()`
//! - Shared `Arc<Restorer>`, `warmup`, and `restore_batch`
//! - Zero dependency on `pdfukei` or implicit network downloads
//!
//! Usage:
//!   cargo run -p doc-restoration --example pdfukei_adapter -- --demo-classical
//!   DOCRES_MODEL_DIR=/path/to/models cargo run -p doc-restoration --example pdfukei_adapter -- --model-id text-first-2x-t128-v0.1.0

use std::env;
use std::path::PathBuf;
use std::sync::Arc;

use doc_restoration::{
    ClassicalConfig, ModelManifest, RegionPolicy, RestorationError, RestorationMethod,
    RestorationResult, RestoreRequest, Restorer, RestorerConfig, ScaleMode, TextRegionConfig,
};
use image::{DynamicImage, Rgb, RgbImage};

/// Thin adapter wrapper suitable for embedding inside a caller's shared application layer.
pub struct DocumentRestorationAdapter {
    restorer: Arc<Restorer>,
    request: RestoreRequest,
}

impl DocumentRestorationAdapter {
    /// Creates an adapter for deterministic print-like classical restoration.
    pub fn classical(
        scale: ScaleMode,
        region: RegionPolicy,
        threads: usize,
    ) -> Result<Self, RestorationError> {
        let restorer = Arc::new(Restorer::new(RestorerConfig {
            threads,
            use_plan_cache: true,
            ..RestorerConfig::default()
        })?);
        Ok(Self {
            restorer,
            request: RestoreRequest {
                scale,
                method: RestorationMethod::Classical(ClassicalConfig::default()),
                region,
            },
        })
    }

    /// Creates an adapter backed by an official manifest model verified from a local directory.
    ///
    /// Performs no network access; returns `ModelLoadError` if missing, wrong size, or tampered.
    pub fn from_local_model_store(
        model_dir: impl Into<PathBuf>,
        model_id: &str,
        region: RegionPolicy,
        threads: usize,
    ) -> Result<Self, RestorationError> {
        let manifest = ModelManifest::official()?;
        let entry = manifest.get(model_id).ok_or_else(|| {
            RestorationError::ModelLoadError(format!("unknown official model id: {model_id}"))
        })?;
        let spec = entry.to_model_spec_in_dir(model_dir.into())?;
        let restorer = Arc::new(Restorer::new(RestorerConfig {
            threads,
            use_plan_cache: true,
            ..RestorerConfig::default()
        })?);
        restorer.warmup(&spec)?;
        Ok(Self {
            restorer,
            request: RestoreRequest {
                scale: spec.scale,
                method: RestorationMethod::OnnxModel(spec),
                region,
            },
        })
    }

    /// Restores a batch of pages while preserving page order.
    pub fn restore_pages(
        &self,
        pages: &[DynamicImage],
    ) -> Vec<Result<RestorationResult, RestorationError>> {
        self.restorer
            .restore_batch(pages, &self.request, |done, total| {
                eprintln!("progress: {done}/{total}");
            })
    }
}

fn synthetic_demo_page() -> DynamicImage {
    let mut img = RgbImage::from_pixel(128, 64, Rgb([236, 234, 228]));
    for row in [12u32, 28, 44] {
        for x in (10..62).step_by(6) {
            for dy in 0..9 {
                img.put_pixel(x, row + dy, Rgb([88, 88, 88]));
                img.put_pixel(x + 1, row + dy, Rgb([88, 88, 88]));
            }
            for dx in 0..4 {
                img.put_pixel(x + dx, row + 4, Rgb([88, 88, 88]));
            }
        }
    }
    for y in 12..52 {
        for x in 76..116 {
            img.put_pixel(
                x,
                y,
                Rgb([(185 + (x - 76)) as u8, (65 + (y - 12)) as u8, 45]),
            );
        }
    }
    DynamicImage::ImageRgb8(img)
}

fn parse_args() -> Result<(bool, Option<PathBuf>, String), String> {
    let mut demo_classical = false;
    let mut model_dir = env::var_os("DOCRES_MODEL_DIR").map(PathBuf::from);
    let mut model_id = "text-first-1x-aux-v0.1.0".to_string();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo-classical" => demo_classical = true,
            "--model-dir" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--model-dir requires a path".to_string())?;
                model_dir = Some(PathBuf::from(val));
            }
            "--model-id" => {
                model_id = args
                    .next()
                    .ok_or_else(|| "--model-id requires a value".to_string())?;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok((demo_classical, model_dir, model_id))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (demo_classical, model_dir, model_id) = parse_args()?;
    let manifest = ModelManifest::official()?;
    println!(
        "official manifest v{} ({}): {} models",
        manifest.schema_version,
        manifest.release_tag,
        manifest.models.len()
    );

    let pages = vec![synthetic_demo_page(), synthetic_demo_page()];
    let region = RegionPolicy::TextPrioritized(TextRegionConfig::default());

    let adapter = match model_dir {
        _ if demo_classical => {
            println!("mode: classical demo (offline, no model required)");
            DocumentRestorationAdapter::classical(ScaleMode::X1, region, 0)?
        }
        None => {
            println!("mode: classical demo (offline, no model required)");
            DocumentRestorationAdapter::classical(ScaleMode::X1, region, 0)?
        }
        Some(dir) => {
            #[cfg(not(feature = "tract"))]
            {
                let _ = (dir, model_id, region);
                return Err("ONNX inference requires default feature `tract`".into());
            }
            #[cfg(feature = "tract")]
            {
                println!(
                    "mode: verified local ONNX ({model_id}) from {}",
                    dir.display()
                );
                DocumentRestorationAdapter::from_local_model_store(dir, &model_id, region, 0)?
            }
        }
    };

    let results = adapter.restore_pages(&pages);
    for (idx, res) in results.into_iter().enumerate() {
        let out = res?;
        println!(
            "page {}: {}x{} scale={:?} elapsed={:.1}ms fallback={}",
            idx + 1,
            out.image.width(),
            out.image.height(),
            out.scale,
            out.elapsed.as_secs_f64() * 1000.0,
            out.fallback_triggered
        );
    }
    Ok(())
}
