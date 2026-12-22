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
            assert_eq!(
                restore_classical_2x(&tiny, &cfg).dimensions(),
                (w * 2, h * 2)
            );
        }
    }
}
