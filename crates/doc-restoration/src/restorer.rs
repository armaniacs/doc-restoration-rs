use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use image::{DynamicImage, GrayImage, RgbImage};
use rayon::prelude::*;

use crate::classical::{
    blurred_rgb_planes, despeckle_isolated_paper_specks_with_planes, estimate_paper_bg_f32,
    restore_classical_1x, restore_classical_2x, upscale_original_2x,
};
use crate::error::RestorationError;
use crate::interp::BilinearMap;
use crate::mask::{
    compute_luma_plane, estimate_text_mask, estimate_text_mask_with_halftone, feather_blend,
    halftone_guard_planes,
};
use crate::onnx::{ModelResolver, OnnxExecution, PlanCache};
use crate::paper::{analyze_paper_and_protection, snap_near_white_paper, whiten_paper_background};
#[allow(unused_imports)]
use crate::profile_scope;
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
        let _row_parallel = (self.cfg.threads != 1).then(crate::parallel::RowParallelGuard::enable);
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
        // Row-parallel plane ops stay bit-identical to the sequential ones; the
        // guard is dropped before returning. `threads == 1` pins full sequential
        // execution for callers that need it.
        let _row_parallel = (self.cfg.threads != 1).then(crate::parallel::RowParallelGuard::enable);
        let start = Instant::now();
        let rgb = profile_scope!("restorer.to_rgb8", img.to_rgb8());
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

        // Despeckle returns its luma and radius-12 paper background planes when it
        // leaves the image unchanged; downstream stages reuse them instead of
        // recomputing identical work.
        let (working_rgb, mut reused_lumas, reused_bg12): (
            Cow<'_, RgbImage>,
            Option<Vec<f32>>,
            Option<Vec<f32>>,
        ) = match &req.method {
            RestorationMethod::Classical(ccfg) if ccfg.despeckle_max_area > 0 => {
                let outcome = profile_scope!(
                    "restorer.despeckle",
                    despeckle_isolated_paper_specks_with_planes(&rgb, ccfg.despeckle_max_area)
                );
                match outcome.unchanged_planes {
                    Some(planes) => (
                        Cow::Owned(outcome.image),
                        Some(planes.lumas),
                        Some(planes.paper_bg12),
                    ),
                    None => (Cow::Owned(outcome.image), None, None),
                }
            }
            _ => (Cow::Borrowed(&rgb), None, None),
        };

        // Luminance plus the radius-8 paper background are computed once and shared by
        // mask estimation, paper analysis, and the classical text path.
        let need_planes = matches!(&req.region, RegionPolicy::TextPrioritized(_))
            || (req.background == BackgroundPolicy::WhitenPaper
                && !matches!(req.method, RestorationMethod::Original));
        let planes = if need_planes {
            let (w, h) = working_rgb.dimensions();
            let lumas = match reused_lumas.take() {
                Some(lumas) => lumas,
                None => profile_scope!("planes.luma", compute_luma_plane(&working_rgb)),
            };
            let (ht_core, ht_guard) = profile_scope!(
                "planes.halftone",
                halftone_guard_planes(&lumas, w as usize, h as usize)
            );
            let bg8 = profile_scope!(
                "planes.bg8",
                estimate_paper_bg_f32(&lumas, w as usize, h as usize, 8)
            );
            Some((lumas, ht_core, ht_guard, bg8))
        } else {
            None
        };
        let (mask_opt, mask_stats) = match &req.region {
            RegionPolicy::FullPage => (None, None),
            RegionPolicy::TextPrioritized(tcfg) => {
                tcfg.validate()?;
                let (lumas, ht_core, ht_guard, bg8) = planes
                    .as_ref()
                    .expect("precomputed luminance must exist for TextPrioritized");
                let (mask, stats) = profile_scope!(
                    "mask.total",
                    estimate_text_mask_with_halftone(
                        &working_rgb,
                        tcfg,
                        lumas,
                        ht_core,
                        ht_guard,
                        Some(bg8),
                    )
                );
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

        // The plain background path is only consumed by the fallback/original result
        // and the feather blend; skip the clone/upscale on text_path-only routes.
        let bg_for_scale = |scale: ScaleMode| -> Cow<'_, RgbImage> {
            match scale {
                ScaleMode::X1 => {
                    profile_scope!(
                        "restorer.bg_for_scale.x1",
                        Cow::Borrowed(working_rgb.as_ref())
                    )
                }
                ScaleMode::X2 => Cow::Owned(profile_scope!(
                    "restorer.bg_for_scale.x2",
                    upscale_original_2x(&working_rgb)
                )),
            }
        };
        let output = if fallback_triggered || matches!(req.method, RestorationMethod::Original) {
            bg_for_scale(req.scale).into_owned()
        } else {
            let text_path = match &req.method {
                RestorationMethod::Original => unreachable!(),
                RestorationMethod::Classical(ccfg) => {
                    let lumas = planes
                        .as_ref()
                        .map(|(lumas, _, _, _)| lumas.as_slice())
                        .or(reused_lumas.as_deref());
                    // The reused despeckle background plane is radius 12 on the 1x grid,
                    // so it is only valid when the classical preset asks for the same radius.
                    let precomputed_bg = if ccfg.blur_radius == 12 {
                        reused_bg12.as_deref()
                    } else {
                        None
                    };
                    match req.scale {
                        ScaleMode::X1 => profile_scope!(
                            "classical.total",
                            restore_classical_1x(&working_rgb, ccfg, lumas, precomputed_bg)
                        ),
                        ScaleMode::X2 => profile_scope!(
                            "classical.total",
                            restore_classical_2x(&working_rgb, ccfg, lumas, precomputed_bg)
                        ),
                    }
                }
                RestorationMethod::OnnxModel(_) => {
                    let execution = onnx_execution
                        .as_ref()
                        .expect("ONNX execution must be prepared before text path");
                    let raw = execution.run_tiled(&working_rgb)?;
                    clamp_invented_chroma(&working_rgb, &raw, req.scale)
                }
            };
            if req.background == BackgroundPolicy::WhitenPaper {
                let (lumas, _, ht_guard, bg8) = planes
                    .as_ref()
                    .expect("precomputed luminance must exist for WhitenPaper");
                let analysis = profile_scope!(
                    "analysis.total",
                    analyze_paper_and_protection(&working_rgb, lumas, ht_guard, Some(bg8))
                );
                match mask_opt.as_ref() {
                    Some(mask) => {
                        let bg_clean = profile_scope!(
                            "whiten.total",
                            whiten_paper_background(
                                bg_for_scale(req.scale).as_ref(),
                                &analysis,
                                req.scale
                            )
                        );
                        let mut out = profile_scope!(
                            "blend.total",
                            feather_blend(&text_path, &bg_clean, mask)
                        );
                        profile_scope!(
                            "snap.total",
                            snap_near_white_paper(&mut out, &analysis, req.scale)
                        );
                        out
                    }
                    None => {
                        let mut out = text_path;
                        profile_scope!(
                            "snap.total",
                            snap_near_white_paper(&mut out, &analysis, req.scale)
                        );
                        out
                    }
                }
            } else {
                match mask_opt.as_ref() {
                    Some(mask) => profile_scope!(
                        "blend.total",
                        feather_blend(&text_path, bg_for_scale(req.scale).as_ref(), mask)
                    ),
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
    let in_map = (f != 1).then(|| BilinearMap::new(iw, ih, ow as usize, oh as usize));
    let src = output.as_raw();
    // Point-wise per pixel: banding cannot change any result.
    let out_raw: &mut [u8] = &mut out;
    let ow_us = ow as usize;
    crate::parallel::map_row_bands(out_raw, ow_us * 3, |y0, band| {
        let rows = band.len() / (ow_us * 3);
        for yy in 0..rows {
            let oy = y0 + yy;
            for ox in 0..ow_us {
                let idx = oy * ow_us + ox;
                let slot = &mut band[(yy * ow_us + ox) * 3..(yy * ow_us + ox) * 3 + 3];
                let allow = match in_map.as_ref() {
                    Some(map) => map.sample(&allow_in, iw, ox, oy),
                    None => {
                        let ix = ox.min(iw - 1);
                        let iy = oy.min(ih - 1);
                        allow_in[iy * iw + ix]
                    }
                };
                let (r, g, b) = (src[idx * 3], src[idx * 3 + 1], src[idx * 3 + 2]);
                if allow >= 0.999 {
                    slot[0] = r;
                    slot[1] = g;
                    slot[2] = b;
                } else {
                    let rf = f32::from(r);
                    let gf = f32::from(g);
                    let bf = f32::from(b);
                    let y = 0.299 * rf + 0.587 * gf + 0.114 * bf;
                    slot[0] = (y + allow * (rf - y)).round().clamp(0.0, 255.0) as u8;
                    slot[1] = (y + allow * (gf - y)).round().clamp(0.0, 255.0) as u8;
                    slot[2] = (y + allow * (bf - y)).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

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
