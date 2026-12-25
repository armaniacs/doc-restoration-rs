use image::imageops::{resize, FilterType};
use image::{GrayImage, Luma, Rgb, RgbImage};

use crate::classical::{
    box_blur_f32, dilate_max_f32, estimate_paper_bg_f32, filter_isolated_binary_specks, rgb_luma,
    rgb_saturation,
};
use crate::types::{MaskStats, TextRegionConfig};

/// Detects large dense dark/halftone regions (e.g. shaded exam maps, solid fills, photos)
/// so text-first restoration preserves them verbatim instead of crushing or hallucinating.
/// Returns `(large_core, dilated_guard)`.
pub(crate) fn estimate_halftone_guard(lumas: &[f32], w: usize, h: usize) -> (Vec<bool>, Vec<bool>) {
    let total = w * h;
    if total < 500 || w < 16 || h < 16 {
        return (vec![false; total], vec![false; total]);
    }
    let bg_tight = dilate_max_f32(lumas, w, h, 6);
    let bg_wide = dilate_max_f32(lumas, w, h, 28);
    let is_non_paper: Vec<f32> = bg_wide
        .iter()
        .zip(lumas.iter())
        .map(|(&bw, &l)| if bw - l >= 0.14 { 1.0 } else { 0.0 })
        .collect();
    let dark_density = box_blur_f32(&is_non_paper, w, h, 7);
    let core: Vec<bool> = bg_wide
        .iter()
        .zip(bg_tight.iter())
        .zip(dark_density.iter())
        .map(|((&bw, &bt), &d)| (bw - bt) >= 0.16 && d >= 0.72)
        .collect();

    let mut visited = vec![false; total];
    let mut large_core = vec![false; total];
    let mut large_core_f32 = vec![0.0f32; total];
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
                large_core_f32[idx] = 1.0;
            }
        }
    }

    if !large_core.iter().any(|&v| v) {
        return (large_core, vec![false; total]);
    }
    let dilated = dilate_max_f32(&large_core_f32, w, h, 9);
    let dilated_guard: Vec<bool> = dilated.into_iter().map(|v| v > 0.5).collect();
    (large_core, dilated_guard)
}

/// Computes luminance, halftone core, and halftone guard planes for `img` once so
/// mask estimation and background protection share the same preprocessing inputs.
pub(crate) fn luma_and_halftone_planes(img: &RgbImage) -> (Vec<f32>, Vec<bool>, Vec<bool>) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let lumas: Vec<f32> = img.pixels().map(|p| rgb_luma(p.0)).collect();
    let (halftone_core, halftone_guard) = estimate_halftone_guard(&lumas, w, h);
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
    estimate_text_mask_with_halftone(img, cfg, &lumas, &halftone_core, &halftone_guard)
}

/// Variant of `estimate_text_mask` reusing precomputed luminance and halftone guard planes.
pub(crate) fn estimate_text_mask_with_halftone(
    img: &RgbImage,
    cfg: &TextRegionConfig,
    lumas: &[f32],
    halftone_core: &[bool],
    halftone_guard: &[bool],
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

    let bg = estimate_paper_bg_f32(lumas, w, h, 8);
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
            let sat = rgb_saturation(img.get_pixel(x as u32, y as u32).0);
            let is_text = contrast >= cfg.contrast_threshold
                && grad >= cfg.edge_threshold
                && sat <= cfg.chroma_threshold;
            if is_text && !halftone_guard[idx] {
                seed[idx] = 1.0;
            }
            idx += 1;
        }
    }

    // Drop isolated margin dust seeds before dilating so the mask overlay stays clean.
    let seed = filter_isolated_binary_specks(&seed, w, h, 6, 10);

    // Keep detected stroke cores at full weight (1.0) and feather only outward.
    let core = dilate_max_f32(&seed, w, h, cfg.dilate_radius);
    let expanded = dilate_max_f32(&core, w, h, cfg.feather_radius);
    let halo = box_blur_f32(&expanded, w, h, cfg.feather_radius);

    let mut mask = GrayImage::new(w_u32, h_u32);
    let mut sum = 0.0f32;
    let mut count_high = 0usize;
    for (((&c, &h_val), &in_core), px) in core
        .iter()
        .zip(halo.iter())
        .zip(halftone_core.iter())
        .zip(mask.pixels_mut())
    {
        let clamped = if in_core {
            0.0
        } else {
            c.max(h_val).clamp(0.0, 1.0)
        };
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

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Luma, Rgb};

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
