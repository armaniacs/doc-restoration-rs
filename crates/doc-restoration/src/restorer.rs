use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use image::{DynamicImage, GrayImage, Rgb, RgbImage};
use rayon::prelude::*;

use crate::classical::{
    blurred_rgb_planes, despeckle_isolated_paper_specks, restore_classical_1x,
    restore_classical_2x, upscale_original_2x,
};
use crate::error::RestorationError;
use crate::mask::{
    estimate_text_mask, estimate_text_mask_with_halftone, feather_blend, luma_and_halftone_planes,
};
use crate::onnx::{ModelResolver, OnnxExecution, PlanCache};
use crate::paper::{analyze_paper_and_protection, snap_near_white_paper, whiten_paper_background};
use crate::types::{
    BackgroundPolicy, MaskStats, ModelSpec, RegionPolicy, RestorationMethod, RestorationResult,
    RestoreRequest, RestorerConfig, ScaleMode, TextRegionConfig,
};

/// Thread-safe (`Send + Sync`) entry point for 1x/2x text-first document restoration.
pub struct Restorer {
    cfg: RestorerConfig,
    models: ModelResolver,
    plans: PlanCache,
}

impl Restorer {
    pub fn new(cfg: RestorerConfig) -> Result<Self, RestorationError> {
        cfg.validate()?;
        Ok(Self {
            cfg,
            models: ModelResolver::new(),
            plans: PlanCache::new(),
        })
    }

    pub fn config(&self) -> &RestorerConfig {
        &self.cfg
    }

    /// Pre-loads and optimizes a local ONNX model into the session caches.
    pub fn warmup(&self, spec: &ModelSpec) -> Result<(), RestorationError> {
        spec.validate()?;
        let model = self.models.resolve(spec, self.cfg.use_plan_cache)?;
        self.plans.prepare(&model, spec, self.cfg.use_plan_cache)?;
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

        let onnx_execution: Option<OnnxExecution> =
            if let RestorationMethod::OnnxModel(ref spec) = req.method {
                spec.validate()?;
                if spec.scale != req.scale {
                    return Err(RestorationError::ModelLoadError(format!(
                        "model scale {:?} does not match requested scale {:?}",
                        spec.scale, req.scale
                    )));
                }
                // Fail fast on missing, corrupt, or tampered models even if the page triggers fallback.
                // Resolve once per session (cached afterwards) and prepare the execution plan once.
                let model = self.models.resolve(spec, self.cfg.use_plan_cache)?;
                Some(self.plans.prepare(&model, spec, self.cfg.use_plan_cache)?)
            } else {
                None
            };
        if let RestorationMethod::Classical(ref ccfg) = req.method {
            ccfg.validate()?;
        }

        let working_rgb: Cow<'_, RgbImage> = match &req.method {
            RestorationMethod::Classical(ccfg) if ccfg.despeckle_max_area > 0 => Cow::Owned(
                despeckle_isolated_paper_specks(&rgb, ccfg.despeckle_max_area),
            ),
            _ => Cow::Borrowed(&rgb),
        };

        let need_lumas = matches!(&req.region, RegionPolicy::TextPrioritized(_))
            || (req.background == BackgroundPolicy::WhitenPaper
                && !matches!(req.method, RestorationMethod::Original));
        let precomputed = if need_lumas {
            Some(luma_and_halftone_planes(&working_rgb))
        } else {
            None
        };

        let (mask_opt, mask_stats) = match &req.region {
            RegionPolicy::FullPage => (None, None),
            RegionPolicy::TextPrioritized(tcfg) => {
                tcfg.validate()?;
                let (lumas, ht_core, ht_guard) = precomputed
                    .as_ref()
                    .expect("precomputed luminance must exist for TextPrioritized");
                let (mask, stats) =
                    estimate_text_mask_with_halftone(&working_rgb, tcfg, lumas, ht_core, ht_guard);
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
                RestorationMethod::OnnxModel(_) => {
                    let execution = onnx_execution
                        .as_ref()
                        .expect("ONNX execution must be prepared before text path");
                    let raw = execution.run_tiled(&working_rgb)?;
                    clamp_invented_chroma(&working_rgb, &raw, req.scale)
                }
            };
            if req.background == BackgroundPolicy::WhitenPaper {
                let (lumas, _, ht_guard) = precomputed
                    .as_ref()
                    .expect("precomputed luminance must exist for WhitenPaper");
                let analysis = analyze_paper_and_protection(&working_rgb, lumas, ht_guard);
                let mut out = match mask_opt.as_ref() {
                    Some(mask) => {
                        let bg_clean = whiten_paper_background(&bg, &analysis, req.scale);
                        feather_blend(&text_path, &bg_clean, mask)
                    }
                    None => text_path,
                };
                snap_near_white_paper(&mut out, &analysis, req.scale);
                out
            } else {
                match mask_opt.as_ref() {
                    Some(mask) => feather_blend(&text_path, &bg, mask),
                    None => text_path,
                }
            }
        };
        // Only report a mask when the page actually blended through it.
        let used_mask = if fallback_triggered || matches!(req.method, RestorationMethod::Original) {
            None
        } else {
            mask_opt
        };

        Ok(RestorationResult {
            image: DynamicImage::ImageRgb8(output),
            scale: req.scale,
            elapsed: start.elapsed(),
            mask_stats,
            used_mask,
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

/// Suppresses hallucinated RGB tint where the local input region is monochrome/achromatic,
/// while preserving saturated colors (red text, yellow highlights, color photos).
fn clamp_invented_chroma(input: &RgbImage, output: &RgbImage, scale: ScaleMode) -> RgbImage {
    let (iw_u32, ih_u32) = input.dimensions();
    let (iw, ih) = (iw_u32 as usize, ih_u32 as usize);
    let total = iw * ih;
    if total == 0 {
        return output.clone();
    }
    let (mr, mg, mb) = blurred_rgb_planes(input, 2);
    let allow_in: Vec<f32> = (0..total)
        .map(|i| {
            let max_c = mr[i].max(mg[i]).max(mb[i]);
            let min_c = mr[i].min(mg[i]).min(mb[i]);
            (((max_c - min_c) - 0.035) / 0.045).clamp(0.0, 1.0)
        })
        .collect();

    let (ow, oh) = output.dimensions();
    let mut out = RgbImage::new(ow, oh);
    let f = scale.factor();
    for oy in 0..oh {
        for ox in 0..ow {
            let allow = if f == 1 {
                let ix = (ox as usize).min(iw - 1);
                let iy = (oy as usize).min(ih - 1);
                allow_in[iy * iw + ix]
            } else {
                let fx = ((ox as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (iw - 1) as f32);
                let fy = ((oy as f32 + 0.5) / f as f32 - 0.5).clamp(0.0, (ih - 1) as f32);
                let x0 = fx.floor() as usize;
                let y0 = fy.floor() as usize;
                let x1 = (x0 + 1).min(iw - 1);
                let y1 = (y0 + 1).min(ih - 1);
                let tx = fx - x0 as f32;
                let ty = fy - y0 as f32;
                let a00 = allow_in[y0 * iw + x0];
                let a10 = allow_in[y0 * iw + x1];
                let a01 = allow_in[y1 * iw + x0];
                let a11 = allow_in[y1 * iw + x1];
                let top = a00 + (a10 - a00) * tx;
                let bot = a01 + (a11 - a01) * tx;
                top + (bot - top) * ty
            };
            let px = output.get_pixel(ox, oy).0;
            if allow >= 0.999 {
                out.put_pixel(ox, oy, Rgb(px));
            } else {
                let r = f32::from(px[0]);
                let g = f32::from(px[1]);
                let b = f32::from(px[2]);
                let y = 0.299 * r + 0.587 * g + 0.114 * b;
                let nr = (y + allow * (r - y)).round().clamp(0.0, 255.0) as u8;
                let ng = (y + allow * (g - y)).round().clamp(0.0, 255.0) as u8;
                let nb = (y + allow * (b - y)).round().clamp(0.0, 255.0) as u8;
                out.put_pixel(ox, oy, Rgb([nr, ng, nb]));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_invented_chroma_neutralizes_grayscale_tint() {
        let input = RgbImage::from_pixel(16, 16, Rgb([40, 40, 40]));
        let output_1x = RgbImage::from_pixel(16, 16, Rgb([90, 40, 50]));
        let clamped_1x = clamp_invented_chroma(&input, &output_1x, ScaleMode::X1);
        for px in clamped_1x.pixels() {
            assert_eq!(px[0], px[1]);
            assert_eq!(px[1], px[2]);
        }

        let output_2x = RgbImage::from_pixel(32, 32, Rgb([90, 40, 75]));
        let clamped_2x = clamp_invented_chroma(&input, &output_2x, ScaleMode::X2);
        assert_eq!(clamped_2x.dimensions(), (32, 32));
        for px in clamped_2x.pixels() {
            assert_eq!(px[0], px[1]);
            assert_eq!(px[1], px[2]);
        }
    }

    #[test]
    fn clamp_invented_chroma_preserves_saturated_color() {
        let input = RgbImage::from_pixel(16, 16, Rgb([210, 30, 30]));
        let output = RgbImage::from_pixel(16, 16, Rgb([220, 28, 28]));
        let clamped = clamp_invented_chroma(&input, &output, ScaleMode::X1);
        let px = clamped.get_pixel(8, 8).0;
        assert!(px[0] > px[1] + 80, "expected red preserved, got {px:?}");
        assert_eq!(px, [220, 28, 28]);
    }
}
