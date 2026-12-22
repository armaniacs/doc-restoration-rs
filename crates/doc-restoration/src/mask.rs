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
