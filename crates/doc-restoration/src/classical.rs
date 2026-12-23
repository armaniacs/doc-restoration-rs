use std::collections::VecDeque;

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

/// Computes HSV-style saturation in `0.0..=1.0`.
#[inline]
pub(crate) fn rgb_saturation(p: [u8; 3]) -> f32 {
    let max_c = p[0].max(p[1]).max(p[2]);
    let min_c = p[0].min(p[1]).min(p[2]);
    if max_c == 0 {
        0.0
    } else {
        f32::from(max_c - min_c) / f32::from(max_c)
    }
}

struct SmallComponent {
    pixels: Vec<usize>,
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
}

fn label_components(
    mask: &[u8],
    width: usize,
    height: usize,
    max_area: usize,
) -> (Vec<f32>, Vec<SmallComponent>) {
    let total = width * height;
    let mut visited = vec![0u8; total];
    let mut major_mask = vec![0.0f32; total];
    let mut small = Vec::new();
    let mut queue = Vec::new();

    for start in 0..total {
        if mask[start] == 0 || visited[start] != 0 {
            continue;
        }
        visited[start] = 1;
        queue.clear();
        queue.push(start);
        let mut head = 0usize;
        let sx = start % width;
        let sy = start / width;
        let mut min_x = sx;
        let mut max_x = sx;
        let mut min_y = sy;
        let mut max_y = sy;

        while head < queue.len() {
            let cur = queue[head];
            head += 1;
            let cx = cur % width;
            let cy = cur / width;
            min_x = min_x.min(cx);
            max_x = max_x.max(cx);
            min_y = min_y.min(cy);
            max_y = max_y.max(cy);

            let y0 = cy.saturating_sub(1);
            let y1 = (cy + 1).min(height - 1);
            let x0 = cx.saturating_sub(1);
            let x1 = (cx + 1).min(width - 1);
            for ny in y0..=y1 {
                let row = ny * width;
                for nx in x0..=x1 {
                    let next = row + nx;
                    if mask[next] != 0 && visited[next] == 0 {
                        visited[next] = 1;
                        queue.push(next);
                    }
                }
            }
        }

        if queue.len() > max_area {
            for &idx in &queue {
                major_mask[idx] = 1.0;
            }
        } else {
            small.push(SmallComponent {
                pixels: queue.clone(),
                min_x,
                max_x,
                min_y,
                max_y,
            });
        }
    }

    (major_mask, small)
}

/// Removes isolated tiny dark achromatic components surrounded by bright neutral paper,
/// preserving real text strokes, nearby punctuation/dakuten, and photos/halftones.
pub(crate) fn despeckle_isolated_paper_specks(img: &RgbImage, max_area: usize) -> RgbImage {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    if max_area == 0 || w < 8 || h < 8 {
        return img.clone();
    }

    let lumas: Vec<f32> = img.pixels().map(|p| rgb_luma(p.0)).collect();
    let paper_bg = estimate_paper_bg_f32(&lumas, w, h, 12);
    let total = w * h;
    let mut cand = vec![0u8; total];
    for (idx, px) in img.pixels().enumerate() {
        if (paper_bg[idx] - lumas[idx]) >= 0.045 && rgb_saturation(px.0) <= 0.18 {
            cand[idx] = 1;
        }
    }

    let (major_mask, small) = label_components(&cand, w, h, max_area);
    if small.is_empty() {
        return img.clone();
    }

    let near_major = dilate_max_f32(&major_mask, w, h, 10);
    let max_dim = (max_area as f32).sqrt().ceil() as usize + 3;
    let mut out = img.clone();
    let mut comp_stamp = vec![0u32; total];
    let mut ring_stamp = vec![0u32; total];
    let mut stamp = 0u32;
    let mut ring_pixels = Vec::new();

    for comp in &small {
        let area = comp.pixels.len();
        let bbox_w = comp.max_x - comp.min_x + 1;
        let bbox_h = comp.max_y - comp.min_y + 1;
        if bbox_w > max_dim || bbox_h > max_dim {
            continue;
        }
        // Protect punctuation, dakuten, decimal points, and thin ruby near major ink.
        if area >= 3 && comp.pixels.iter().any(|&idx| near_major[idx] > 0.0) {
            continue;
        }

        stamp = stamp.wrapping_add(1);
        for &idx in &comp.pixels {
            comp_stamp[idx] = stamp;
        }
        ring_pixels.clear();

        let mut sum_luma = 0.0f32;
        let mut min_luma = 1.0f32;
        let mut max_sat = 0.0f32;
        let mut sum_r = 0u32;
        let mut sum_g = 0u32;
        let mut sum_b = 0u32;

        for &idx in &comp.pixels {
            let cx = idx % w;
            let cy = idx / w;
            let y0 = cy.saturating_sub(1);
            let y1 = (cy + 1).min(h - 1);
            let x0 = cx.saturating_sub(1);
            let x1 = (cx + 1).min(w - 1);
            for ny in y0..=y1 {
                let row = ny * w;
                for nx in x0..=x1 {
                    let nidx = row + nx;
                    if comp_stamp[nidx] == stamp || ring_stamp[nidx] == stamp {
                        continue;
                    }
                    ring_stamp[nidx] = stamp;
                    ring_pixels.push(nidx);
                    let p = img.get_pixel(nx as u32, ny as u32).0;
                    let l = lumas[nidx];
                    sum_luma += l;
                    min_luma = min_luma.min(l);
                    max_sat = max_sat.max(rgb_saturation(p));
                    sum_r += u32::from(p[0]);
                    sum_g += u32::from(p[1]);
                    sum_b += u32::from(p[2]);
                }
            }
        }

        if ring_pixels.is_empty() {
            continue;
        }
        let ring_count = ring_pixels.len() as f32;
        let mean_luma = sum_luma / ring_count;
        if mean_luma < 0.80 || min_luma < 0.65 || max_sat > 0.18 {
            continue;
        }

        let n = ring_pixels.len() as u32;
        let fill = Rgb([
            ((sum_r + n / 2) / n) as u8,
            ((sum_g + n / 2) / n) as u8,
            ((sum_b + n / 2) / n) as u8,
        ]);
        for &idx in &comp.pixels {
            let x = (idx % w) as u32;
            let y = (idx / w) as u32;
            out.put_pixel(x, y, fill);
        }
    }

    out
}

/// Filters isolated tiny components from a binary `f32` mask when no major component lies nearby.
pub(crate) fn filter_isolated_binary_specks(
    binary: &[f32],
    width: usize,
    height: usize,
    max_area: usize,
    protect_radius: usize,
) -> Vec<f32> {
    if max_area == 0 || width == 0 || height == 0 {
        return binary.to_vec();
    }
    let mask: Vec<u8> = binary.iter().map(|&v| u8::from(v > 0.0)).collect();
    let (major_mask, small) = label_components(&mask, width, height, max_area);
    if small.is_empty() {
        return binary.to_vec();
    }
    let near_major = dilate_max_f32(&major_mask, width, height, protect_radius);
    let mut out = binary.to_vec();
    for comp in &small {
        if comp.pixels.iter().all(|&idx| near_major[idx] == 0.0) {
            for &idx in &comp.pixels {
                out[idx] = 0.0;
            }
        }
    }
    out
}

/// Separable box blur over a single-channel `f32` plane stored in row-major order.
pub(crate) fn box_blur_f32(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    let mut horiz = vec![0.0f32; width * height];
    let mut prefix = vec![0.0f32; width + 1];
    for y in 0..height {
        let row = &src[y * width..(y + 1) * width];
        prefix[0] = 0.0;
        for (x, &v) in row.iter().enumerate() {
            prefix[x + 1] = prefix[x] + v;
        }
        let out_row = &mut horiz[y * width..(y + 1) * width];
        for (x, slot) in out_row.iter_mut().enumerate() {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(width);
            *slot = (prefix[hi] - prefix[lo]) / (hi - lo) as f32;
        }
    }
    let mut out = vec![0.0f32; width * height];
    let mut vprefix = vec![0.0f32; height + 1];
    for x in 0..width {
        vprefix[0] = 0.0;
        for y in 0..height {
            vprefix[y + 1] = vprefix[y] + horiz[y * width + x];
        }
        for y in 0..height {
            let lo = y.saturating_sub(radius);
            let hi = (y + radius + 1).min(height);
            out[y * width + x] = (vprefix[hi] - vprefix[lo]) / (hi - lo) as f32;
        }
    }
    out
}

/// O(N) separable sliding-window maximum filter over a single-channel `f32` plane.
pub(crate) fn dilate_max_f32(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    let mut horiz = vec![0.0f32; width * height];
    let mut dq: VecDeque<usize> = VecDeque::with_capacity(radius * 2 + 2);
    for y in 0..height {
        let row = &src[y * width..(y + 1) * width];
        let out_row = &mut horiz[y * width..(y + 1) * width];
        dq.clear();
        let mut pushed = 0usize;
        for (x, slot) in out_row.iter_mut().enumerate() {
            let hi = (x + radius).min(width - 1);
            while pushed <= hi {
                let v = row[pushed];
                while let Some(&back) = dq.back() {
                    if row[back] <= v {
                        dq.pop_back();
                    } else {
                        break;
                    }
                }
                dq.push_back(pushed);
                pushed += 1;
            }
            let lo = x.saturating_sub(radius);
            while let Some(&front) = dq.front() {
                if front < lo {
                    dq.pop_front();
                } else {
                    break;
                }
            }
            *slot = dq.front().map_or(row[x], |&idx| row[idx]);
        }
    }

    let mut out = vec![0.0f32; width * height];
    for x in 0..width {
        dq.clear();
        let mut pushed = 0usize;
        for y in 0..height {
            let hi = (y + radius).min(height - 1);
            while pushed <= hi {
                let v = horiz[pushed * width + x];
                while let Some(&back) = dq.back() {
                    if horiz[back * width + x] <= v {
                        dq.pop_back();
                    } else {
                        break;
                    }
                }
                dq.push_back(pushed);
                pushed += 1;
            }
            let lo = y.saturating_sub(radius);
            while let Some(&front) = dq.front() {
                if front < lo {
                    dq.pop_front();
                } else {
                    break;
                }
            }
            out[y * width + x] = dq
                .front()
                .map_or(horiz[y * width + x], |&idx| horiz[idx * width + x]);
        }
    }
    out
}

/// Estimates local paper luminance using morphological dilation followed by smoothing
/// so nearby dark ink strokes do not pull the estimated background downward.
pub(crate) fn estimate_paper_bg_f32(
    lumas: &[f32],
    width: usize,
    height: usize,
    radius: usize,
) -> Vec<f32> {
    let dilated = dilate_max_f32(lumas, width, height, radius);
    box_blur_f32(&dilated, width, height, radius)
}

fn upsample_bilinear_f32(
    src: &[f32],
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
) -> Vec<f32> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return Vec::new();
    }
    let mut out = vec![0.0f32; dst_w * dst_h];
    let scale_x = src_w as f32 / dst_w as f32;
    let scale_y = src_h as f32 / dst_h as f32;
    for y in 0..dst_h {
        let sy = ((y as f32 + 0.5) * scale_y - 0.5).clamp(0.0, (src_h - 1) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(src_h - 1);
        let wy = sy - y0 as f32;
        for x in 0..dst_w {
            let sx = ((x as f32 + 0.5) * scale_x - 0.5).clamp(0.0, (src_w - 1) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(src_w - 1);
            let wx = sx - x0 as f32;
            let v00 = src[y0 * src_w + x0];
            let v10 = src[y0 * src_w + x1];
            let v01 = src[y1 * src_w + x0];
            let v11 = src[y1 * src_w + x1];
            let top = v00 * (1.0 - wx) + v10 * wx;
            let bot = v01 * (1.0 - wx) + v11 * wx;
            out[y * dst_w + x] = top * (1.0 - wy) + bot * wy;
        }
    }
    out
}

fn restore_classical_with_scale(
    img: &RgbImage,
    cfg: &ClassicalConfig,
    scale_factor: usize,
    precomputed_bg: Option<&[f32]>,
) -> RgbImage {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let lumas: Vec<f32> = img.pixels().map(|p| rgb_luma(p.0)).collect();
    let owned_bg;
    let paper_bg = match precomputed_bg {
        Some(bg) => bg,
        None => {
            owned_bg = estimate_paper_bg_f32(&lumas, w, h, cfg.blur_radius * scale_factor.max(1));
            &owned_bg
        }
    };

    let white_clip = 1.0 - 0.10 * cfg.whiten_strength;
    let black_lift = 0.28 * cfg.darken_strength;
    let denom = (white_clip - black_lift).max(0.10);
    let gamma = 1.0 + cfg.darken_strength * 1.4;

    let mut darkened_plane = vec![0.0f32; w * h];
    for (idx, (&l, slot)) in lumas.iter().zip(darkened_plane.iter_mut()).enumerate() {
        let local_bg = paper_bg[idx].max(0.25);
        let normalized = (l / local_bg).clamp(0.0, 1.0);
        let whitened = l * (1.0 - cfg.whiten_strength) + normalized * cfg.whiten_strength;
        let stretched = ((whitened - black_lift) / denom).clamp(0.0, 1.0);
        *slot = stretched.powf(gamma);
    }

    // Scale-aware unsharp mask on the darkened luminance plane so 2x edges sharpen crisply.
    let fine = box_blur_f32(&darkened_plane, w, h, scale_factor.max(1));

    let mut out = RgbImage::new(w_u32, h_u32);
    for (idx, (&src, out_px)) in img.pixels().zip(out.pixels_mut()).enumerate() {
        let darkened = darkened_plane[idx];
        let detail = darkened - fine[idx];
        let edge_delta = if detail.abs() > cfg.noise_deadzone {
            detail * cfg.sharpen_amount
        } else {
            0.0
        };
        let target_l = (darkened + edge_delta).clamp(0.0, 1.0);
        let delta = target_l - lumas[idx];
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

/// Print-like deterministic classical enhancement at 1x resolution.
pub(crate) fn restore_classical_1x(img: &RgbImage, cfg: &ClassicalConfig) -> RgbImage {
    restore_classical_with_scale(img, cfg, 1, None)
}

/// Print-like deterministic classical enhancement at 2x resolution.
pub(crate) fn restore_classical_2x(img: &RgbImage, cfg: &ClassicalConfig) -> RgbImage {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let lumas_1x: Vec<f32> = img.pixels().map(|p| rgb_luma(p.0)).collect();
    let bg_1x = estimate_paper_bg_f32(&lumas_1x, w, h, cfg.blur_radius);
    let bg_2x = upsample_bilinear_f32(&bg_1x, w, h, w * 2, h * 2);
    let upscaled = resize(img, w_u32 * 2, h_u32 * 2, FilterType::CatmullRom);
    restore_classical_with_scale(&upscaled, cfg, 2, Some(&bg_2x))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ClassicalPreset;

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
    fn classical_1x_preserves_size_is_deterministic_and_darkens_faded_stroke() {
        let input = faded_text_patch();
        let cfg = ClassicalConfig::default();
        let out_a = restore_classical_1x(&input, &cfg);
        let out_b = restore_classical_1x(&input, &cfg);
        assert_eq!(out_a.dimensions(), input.dimensions());
        assert_eq!(out_a.as_raw(), out_b.as_raw());

        let bg_out = out_a.get_pixel(2, 2)[0];
        let ink_out = out_a.get_pixel(20, 12)[0];
        assert!(
            bg_out >= 248 && ink_out < 95,
            "expected crisp paper >= 248 and dark ink < 95, got bg={bg_out}, ink={ink_out}"
        );
    }

    #[test]
    fn classical_presets_monotonically_darken_faded_stroke() {
        let input = faded_text_patch();
        let mild =
            restore_classical_1x(&input, &ClassicalConfig::from_preset(ClassicalPreset::Mild))
                .get_pixel(20, 12)[0];
        let std_v = restore_classical_1x(
            &input,
            &ClassicalConfig::from_preset(ClassicalPreset::Standard),
        )
        .get_pixel(20, 12)[0];
        let crisp = restore_classical_1x(
            &input,
            &ClassicalConfig::from_preset(ClassicalPreset::Crisp),
        )
        .get_pixel(20, 12)[0];
        assert!(
            crisp < std_v && std_v < mild && mild < 145,
            "expected crisp < standard < mild < 145, got crisp={crisp}, std={std_v}, mild={mild}"
        );
    }

    #[test]
    fn classical_2x_darkens_strokes_and_sharpens_beyond_original_upscale() {
        let input = faded_text_patch();
        let cfg = ClassicalConfig::default();
        let orig = upscale_original_2x(&input);
        let out = restore_classical_2x(&input, &cfg);
        assert_eq!(orig.dimensions(), (80, 48));
        assert_eq!(out.dimensions(), (80, 48));

        let orig_bg = orig.get_pixel(4, 4)[0] as f32;
        let orig_ink = orig.get_pixel(40, 24)[0] as f32;
        let out_bg = out.get_pixel(4, 4)[0] as f32;
        let out_ink = out.get_pixel(40, 24)[0] as f32;
        assert!(
            out_bg >= 248.0 && out_ink < 95.0 && (out_bg - out_ink) > (orig_bg - orig_ink) + 60.0,
            "expected crisp 2x contrast: orig=({orig_bg},{orig_ink}), out=({out_bg},{out_ink})"
        );
    }

    #[test]
    fn dilate_max_f32_matches_brute_force() {
        let w = 7usize;
        let h = 5usize;
        let src: Vec<f32> = (0..(w * h))
            .map(|i| ((i * 13) % 29) as f32 / 29.0)
            .collect();
        for radius in [0usize, 1, 2, 3] {
            let got = dilate_max_f32(&src, w, h, radius);
            for y in 0..h {
                for x in 0..w {
                    let mut m = 0.0f32;
                    for ky in y.saturating_sub(radius)..=(y + radius).min(h - 1) {
                        for kx in x.saturating_sub(radius)..=(x + radius).min(w - 1) {
                            m = m.max(src[ky * w + kx]);
                        }
                    }
                    assert!((got[y * w + x] - m).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn despeckle_removes_isolated_margin_specks_and_preserves_text_and_punctuation() {
        let mut img = RgbImage::from_pixel(120, 80, Rgb([244, 244, 240]));
        // Isolated 1x1 and 3x3 dark specks in clean white margin.
        img.put_pixel(10, 10, Rgb([90, 90, 90]));
        for y in 18..21 {
            for x in 20..23 {
                img.put_pixel(x, y, Rgb([85, 85, 85]));
            }
        }
        // Real stroke glyph (area > 9).
        for y in 36..56 {
            for x in 50..53 {
                img.put_pixel(x, y, Rgb([50, 50, 50]));
            }
        }
        // Tiny 2x2 punctuation dot 5 px beside the glyph (must be preserved).
        for y in 52..54 {
            for x in 58..60 {
                img.put_pixel(x, y, Rgb([50, 50, 50]));
            }
        }
        // Dark dot inside a saturated photo patch (must be preserved).
        for y in 40..70 {
            for x in 80..112 {
                img.put_pixel(x, y, Rgb([190, 120, 55]));
            }
        }
        img.put_pixel(95, 55, Rgb([40, 30, 20]));

        let out = despeckle_isolated_paper_specks(&img, 9);
        assert!(out.get_pixel(10, 10)[0] >= 230, "1x1 speck must be removed");
        assert!(out.get_pixel(21, 19)[0] >= 230, "3x3 speck must be removed");
        assert_eq!(out.get_pixel(51, 45).0, [50, 50, 50], "glyph preserved");
        assert_eq!(
            out.get_pixel(58, 52).0,
            [50, 50, 50],
            "punctuation preserved"
        );
        assert_eq!(out.get_pixel(95, 55).0, [40, 30, 20], "photo dot preserved");
    }

    #[test]
    fn despeckle_disabled_when_max_area_is_zero() {
        let mut img = RgbImage::from_pixel(40, 40, Rgb([244, 244, 240]));
        img.put_pixel(15, 15, Rgb([80, 80, 80]));
        let out = despeckle_isolated_paper_specks(&img, 0);
        assert_eq!(out.get_pixel(15, 15).0, [80, 80, 80]);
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
