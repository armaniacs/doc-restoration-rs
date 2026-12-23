use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use image::{DynamicImage, GrayImage, RgbImage};
use rayon::prelude::*;

use crate::classical::{
    despeckle_isolated_paper_specks, restore_classical_1x, restore_classical_2x,
    upscale_original_2x,
};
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
            cache: PlanCache::new(),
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
            // Fail fast on missing, corrupt, or tampered models even if the page triggers fallback.
            self.cache.get_or_build(spec, self.cfg.use_plan_cache)?;
        }
        if let RestorationMethod::Classical(ref ccfg) = req.method {
            ccfg.validate()?;
        }

        let working_rgb: Cow<'_, RgbImage> = match &req.method {
            RestorationMethod::Classical(ccfg) if ccfg.despeckle_max_area > 0 => Cow::Owned(
                despeckle_isolated_paper_specks(&rgb, ccfg.despeckle_max_area),
            ),
            _ => Cow::Borrowed(&rgb),
        };

        let (mask_opt, mask_stats) = match &req.region {
            RegionPolicy::FullPage => (None, None),
            RegionPolicy::TextPrioritized(tcfg) => {
                tcfg.validate()?;
                let (mask, stats) = estimate_text_mask(&working_rgb, tcfg);
                (Some(mask), Some(stats))
            }
            RegionPolicy::CustomMask(mask) => {
                if mask.dimensions() != working_rgb.dimensions() {
                    return Err(RestorationError::InvalidInput(format!(
                        "custom mask dimensions {:?} do not match image {:?}",
                        mask.dimensions(),
                        working_rgb.dimensions()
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
            ScaleMode::X1 => working_rgb.as_ref().clone(),
            ScaleMode::X2 => upscale_original_2x(&working_rgb),
        };

        let output = if fallback_triggered || matches!(req.method, RestorationMethod::Original) {
            bg
        } else {
            let text_path = match &req.method {
                RestorationMethod::Original => unreachable!(),
                RestorationMethod::Classical(ccfg) => match req.scale {
                    ScaleMode::X1 => restore_classical_1x(&working_rgb, ccfg),
                    ScaleMode::X2 => restore_classical_2x(&working_rgb, ccfg),
                },
                RestorationMethod::OnnxModel(spec) => {
                    self.cache
                        .run_tiled(&working_rgb, spec, self.cfg.use_plan_cache)?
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
