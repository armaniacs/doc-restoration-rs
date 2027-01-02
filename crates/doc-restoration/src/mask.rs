use image::{GrayImage, RgbImage};

use crate::classical::{
    box_blur_f32, dilate_max_f32, estimate_paper_bg_f32, filter_isolated_binary_specks, rgb_luma,
    rgb_saturation,
};
#[allow(unused_imports)]
use crate::profile_scope;
use crate::types::{MaskStats, TextRegionConfig};

/// Detects large dense dark/halftone regions (e.g. shaded exam maps, solid fills, photos)
/// so text-first restoration preserves them verbatim instead of crushing or hallucinating.
/// Returns `(large_core, dilated_guard)`.
pub(crate) fn estimate_halftone_guard(lumas: &[f32], w: usize, h: usize) -> (Vec<bool>, Vec<bool>) {
    let total = w * h;
    if total < 500 || w < 16 || h < 16 {
        return (vec![false; total], vec![false; total]);
    }
    let bg_tight = profile_scope!("halftone.bg_tight", dilate_max_f32(lumas, w, h, 6));
    let bg_wide = profile_scope!("halftone.bg_wide", dilate_max_f32(lumas, w, h, 28));
    let dark_density = profile_scope!("halftone.non_paper_density", {
        let mut is_non_paper = vec![0.0f32; total];
        // Point-wise per pixel: banding cannot change any result.
        crate::parallel::map_row_bands(&mut is_non_paper, w, |y0, band| {
            for (i, slot) in band.iter_mut().enumerate() {
                let idx = y0 * w + i;
                *slot = if bg_wide[idx] - lumas[idx] >= 0.14 {
                    1.0
                } else {
                    0.0
                };
            }
        });
        box_blur_f32(&is_non_paper, w, h, 7)
    });
    let core = profile_scope!("halftone.core", {
        let mut core = vec![false; total];
        crate::parallel::map_row_bands(&mut core, w, |y0, band| {
            for (i, slot) in band.iter_mut().enumerate() {
                let idx = y0 * w + i;
                *slot = (bg_wide[idx] - bg_tight[idx]) >= 0.16 && dark_density[idx] >= 0.72;
            }
        });
        core
    });

    let mut visited = vec![false; total];
    let mut large_core = vec![false; total];
    profile_scope!("halftone.bfs", {
        let mut queue = Vec::new();
        for start in 0..total {
            if !core[start] || visited[start] {
                continue;
            }
            visited[start] = true;
            queue.clear();
            queue.push(start);
            let mut head = 0usize;
            while head < queue.len() {
                let cur = queue[head];
                head += 1;
                let cx = cur % w;
                let cy = cur / w;
                if cy > 0 {
                    let n = cur - w;
                    if core[n] && !visited[n] {
                        visited[n] = true;
                        queue.push(n);
                    }
                }
                if cy + 1 < h {
                    let n = cur + w;
                    if core[n] && !visited[n] {
                        visited[n] = true;
                        queue.push(n);
                    }
                }
                if cx > 0 {
                    let n = cur - 1;
                    if core[n] && !visited[n] {
                        visited[n] = true;
                        queue.push(n);
                    }
                }
                if cx + 1 < w {
                    let n = cur + 1;
                    if core[n] && !visited[n] {
                        visited[n] = true;
                        queue.push(n);
                    }
                }
            }
            if queue.len() >= 500 {
                for &idx in &queue {
                    large_core[idx] = true;
                }
            }
        }
    });

    if !large_core.iter().any(|&v| v) {
        return (large_core, vec![false; total]);
    }
    let dilated_guard = profile_scope!("halftone.guard_dilate", {
        let core_u8: Vec<u8> = large_core.iter().map(|&v| u8::from(v)).collect();
        let dilated = crate::classical::dilate_binary_u8(&core_u8, w, h, 9);
        dilated.into_iter().map(|v| v != 0).collect()
    });
    (large_core, dilated_guard)
}

/// Computes the normalized Rec. 709 luminance plane of `img`.
pub(crate) fn compute_luma_plane(img: &RgbImage) -> Vec<f32> {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let raw = img.as_raw();
    profile_scope!("planes.luma", {
        let mut lumas = vec![0.0f32; w * h];
        // Point-wise per pixel: banding cannot change any result.
        crate::parallel::map_row_bands(&mut lumas, w, |y0, band| {
            for (i, slot) in band.iter_mut().enumerate() {
                let p = (y0 * w + i) * 3;
                *slot = rgb_luma([raw[p], raw[p + 1], raw[p + 2]]);
            }
        });
        lumas
    })
}

/// Computes the halftone core and guard planes from a luminance plane.
pub(crate) fn halftone_guard_planes(lumas: &[f32], w: usize, h: usize) -> (Vec<bool>, Vec<bool>) {
    profile_scope!("halftone.total", estimate_halftone_guard(lumas, w, h))
}

/// Computes luminance, halftone core, and halftone guard planes for `img` once so
/// mask estimation and background protection share the same preprocessing inputs.
pub(crate) fn luma_and_halftone_planes(img: &RgbImage) -> (Vec<f32>, Vec<bool>, Vec<bool>) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let lumas = compute_luma_plane(img);
    let (halftone_core, halftone_guard) = halftone_guard_planes(&lumas, w, h);
    (lumas, halftone_core, halftone_guard)
}

/// Estimates a soft text probability mask (`0` = protect, `255` = prioritize text) and stats.
pub(crate) fn estimate_text_mask(img: &RgbImage, cfg: &TextRegionConfig) -> (GrayImage, MaskStats) {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    if w * h == 0 {
        return (
            GrayImage::new(w_u32, h_u32),
            MaskStats {
                mean_weight: 0.0,
                text_pixel_ratio: 0.0,
                fallback_triggered: true,
            },
        );
    }
    let (lumas, halftone_core, halftone_guard) = luma_and_halftone_planes(img);
    estimate_text_mask_with_halftone(img, cfg, &lumas, &halftone_core, &halftone_guard, None)
}

/// Variant of `estimate_text_mask` reusing precomputed luminance and halftone guard planes.
/// `paper_bg` may carry a shared radius-8 background plane computed by the caller.
pub(crate) fn estimate_text_mask_with_halftone(
    img: &RgbImage,
    cfg: &TextRegionConfig,
    lumas: &[f32],
    halftone_core: &[bool],
    halftone_guard: &[bool],
    paper_bg: Option<&[f32]>,
) -> (GrayImage, MaskStats) {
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
    debug_assert_eq!(lumas.len(), total);
    debug_assert_eq!(halftone_core.len(), total);
    debug_assert_eq!(halftone_guard.len(), total);

    let owned_bg;
    let bg: &[f32] = match paper_bg {
        Some(bg) => {
            debug_assert_eq!(bg.len(), total);
            bg
        }
        None => {
            owned_bg = estimate_paper_bg_f32(lumas, w, h, 8);
            &owned_bg
        }
    };
    let raw = img.as_raw();
    let seed = profile_scope!("mask.seed", {
        // Binary {0,1} mask: written directly as u8 so the speck filter and
        // binary dilations never round-trip through an f32 plane.
        let mut seed = vec![0u8; total];
        // Point-wise per pixel: banding cannot change any result.
        crate::parallel::map_row_bands(&mut seed, w, |y0, band| {
            let rows = band.len() / w;
            for yy in 0..rows {
                let y = y0 + yy;
                let row = y * w;
                let y0n = y.saturating_sub(1);
                let y1n = (y + 1).min(h - 1);
                let out_row = &mut band[yy * w..(yy + 1) * w];
                for (x, slot) in out_row.iter_mut().enumerate() {
                    let idx = row + x;
                    let x0 = x.saturating_sub(1);
                    let x1 = (x + 1).min(w - 1);
                    let gx = lumas[row + x1] - lumas[row + x0];
                    let gy = lumas[y1n * w + x] - lumas[y0n * w + x];
                    let grad = (gx * gx + gy * gy).sqrt();
                    let contrast = bg[idx] - lumas[idx];
                    let p = idx * 3;
                    let sat = rgb_saturation([raw[p], raw[p + 1], raw[p + 2]]);
                    let is_text = contrast >= cfg.contrast_threshold
                        && grad >= cfg.edge_threshold
                        && sat <= cfg.chroma_threshold;
                    if is_text && !halftone_guard[idx] {
                        *slot = 1;
                    }
                }
            }
        });
        seed
    });

    // Drop isolated margin dust seeds before dilating so the mask overlay stays clean.
    let seed = profile_scope!(
        "mask.filter_specks",
        filter_isolated_binary_specks(&seed, w, h, 6, 10)
    );

    // Keep detected stroke cores at full weight (1.0) and feather only outward.
    // `seed` is a binary {0,1} plane, so both dilations are exact bitset ORs.
    let core = profile_scope!(
        "mask.dilate_core",
        crate::classical::dilate_binary_u8(&seed, w, h, cfg.dilate_radius)
    );
    let expanded = profile_scope!(
        "mask.dilate_feather",
        crate::classical::dilate_binary_u8(&core, w, h, cfg.feather_radius)
    );
    let halo = profile_scope!(
        "mask.halo_blur",
        crate::classical::box_blur_binary_u8_f32(&expanded, w, h, cfg.feather_radius)
    );

    let mut mask = GrayImage::new(w_u32, h_u32);
    // Point-wise per pixel write with a per-band (partial sum, high count)
    // summary. The high count is integer so the fallback decision is exact
    // under any banding; the mask pixels are bit-identical. Only the reported
    // `mean_weight` combines the per-band partial sums in band order, which
    // may round differently from one global sequential sum (v0.4.0).
    let mask_raw: &mut [u8] = &mut mask;
    let band_stats = profile_scope!(
        "mask.reduce",
        crate::parallel::map_row_bands_summarize(mask_raw, w, |y0, band| {
            let mut sum = 0.0f32;
            let mut count_high = 0usize;
            for (i, px) in band.iter_mut().enumerate() {
                let idx = y0 * w + i;
                let clamped = if halftone_core[idx] {
                    0.0
                } else {
                    let core_v = if core[idx] != 0 { 1.0f32 } else { 0.0f32 };
                    core_v.max(halo[idx]).clamp(0.0, 1.0)
                };
                sum += clamped;
                if clamped >= 0.5 {
                    count_high += 1;
                }
                *px = (clamped * 255.0).round() as u8;
            }
            (sum, count_high)
        })
    );
    let mut sum = 0.0f32;
    let mut count_high = 0usize;
    for (partial_sum, partial_high) in band_stats {
        sum += partial_sum;
        count_high += partial_high;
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
    let aligned_mask = mask.dimensions() == (w, h);
    let (mw, mh) = mask.dimensions();
    let mask_w = mw as usize;
    let mask_h = mh as usize;

    let mut out = RgbImage::new(w, h);
    // Point-wise per pixel: banding cannot change any result.
    let fg_raw = text_img.as_raw();
    let bg_raw = bg_img.as_raw();
    let mask_raw = mask.as_raw();
    let out_raw: &mut [u8] = &mut out;
    let blend_px = |slot: &mut [u8], idx: usize, alpha: f32| {
        let inv = 1.0 - alpha;
        let r = (f32::from(fg_raw[idx * 3]) * alpha + f32::from(bg_raw[idx * 3]) * inv)
            .clamp(0.0, 255.0);
        let g = (f32::from(fg_raw[idx * 3 + 1]) * alpha + f32::from(bg_raw[idx * 3 + 1]) * inv)
            .clamp(0.0, 255.0);
        let b = (f32::from(fg_raw[idx * 3 + 2]) * alpha + f32::from(bg_raw[idx * 3 + 2]) * inv)
            .clamp(0.0, 255.0);
        slot[0] = r.round() as u8;
        slot[1] = g.round() as u8;
        slot[2] = b.round() as u8;
    };
    let w_us = w as usize;
    if aligned_mask {
        crate::parallel::map_row_bands(out_raw, w_us * 3, |y0, band| {
            for (i, slot) in band.chunks_exact_mut(3).enumerate() {
                let idx = y0 * w_us + i;
                blend_px(slot, idx, f32::from(mask_raw[idx]) / 255.0);
            }
        });
    } else {
        crate::parallel::map_row_bands(out_raw, w_us * 3, |y0, band| {
            // Bilinear sample of the smaller mask at the output pixel
            // center (v0.4.0: replaces the image crate's Triangle resize;
            // for integer 2x both reduce to the same 2-tap weights, and
            // the per-pixel sample keeps the pass row-parallel).
            let rows = band.len() / (w_us * 3);
            for yy in 0..rows {
                let y = y0 + yy;
                let sy = ((y as f32 + 0.5) * mask_h as f32 / h as f32 - 0.5)
                    .clamp(0.0, (mask_h - 1) as f32);
                let y0m = sy.floor() as usize;
                let y1 = (y0m + 1).min(mask_h - 1);
                let fy = sy - y0m as f32;
                for x in 0..w_us {
                    let idx = y * w_us + x;
                    let slot = &mut band[(yy * w_us + x) * 3..(yy * w_us + x) * 3 + 3];
                    let sx = ((x as f32 + 0.5) * mask_w as f32 / w as f32 - 0.5)
                        .clamp(0.0, (mask_w - 1) as f32);
                    let x0 = sx.floor() as usize;
                    let x1 = (x0 + 1).min(mask_w - 1);
                    let fx = sx - x0 as f32;
                    let m00 = f32::from(mask_raw[y0m * mask_w + x0]);
                    let m01 = f32::from(mask_raw[y0m * mask_w + x1]);
                    let m10 = f32::from(mask_raw[y1 * mask_w + x0]);
                    let m11 = f32::from(mask_raw[y1 * mask_w + x1]);
                    let top = m00 + (m01 - m00) * fx;
                    let bottom = m10 + (m11 - m10) * fx;
                    let alpha = (top + (bottom - top) * fy) / 255.0;
                    blend_px(slot, idx, alpha);
                }
            }
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Luma, Rgb, RgbImage};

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
                let r = (180 + (x - 70)) as u8;
                let g = (70 + (y - 10)) as u8;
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
        let photo_avg = avg_mask(&mask, 78, 16, 106, 44);
        assert!(
            text_avg > 0.70 && photo_avg == 0.0,
            "expected text_avg > 0.70 and photo_avg == 0.0, got text={text_avg}, photo={photo_avg}"
        );
        assert_eq!(
            mask.get_pixel(8, 14)[0],
            255,
            "detected text stroke core must stay at full weight 255"
        );
        assert_eq!(
            mask.get_pixel(90, 30)[0],
            0,
            "saturated photo interior must remain protected at 0"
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

    #[test]
    fn text_mask_protects_monochrome_halftone_map_and_preserves_text() {
        let mut img = RgbImage::from_pixel(180, 100, Rgb([252, 252, 252]));
        // Left side: crisp dark text-like strokes on bright paper.
        for row in [18u32, 40, 62] {
            for x in (10..70).step_by(8) {
                for dy in 0..10 {
                    img.put_pixel(x, row + dy, Rgb([25, 25, 25]));
                    img.put_pixel(x + 1, row + dy, Rgb([25, 25, 25]));
                }
                for dx in 0..5 {
                    img.put_pixel(x + dx, row + 4, Rgb([25, 25, 25]));
                }
            }
        }
        // Right side: 70x70 dark monochrome stippled map with a small white circle inside.
        for y in 15..85u32 {
            for x in 95..165u32 {
                let dx = x as i32 - 130;
                let dy = y as i32 - 50;
                let v = if dx * dx + dy * dy <= 25 {
                    245
                } else if (x * 7 + y * 13) % 3 == 0 {
                    120
                } else {
                    55
                };
                img.put_pixel(x, y, Rgb([v, v, v]));
            }
        }
        let (mask, stats) = estimate_text_mask(&img, &TextRegionConfig::default());
        assert!(!stats.fallback_triggered);
        let text_avg = avg_mask(&mask, 10, 18, 70, 72);
        let halftone_avg = avg_mask(&mask, 110, 30, 150, 70);
        assert!(text_avg > 0.70, "expected text_avg > 0.70, got {text_avg}");
        assert_eq!(
            halftone_avg, 0.0,
            "monochrome halftone interior must stay protected at 0.0, got {halftone_avg}"
        );
    }
}
