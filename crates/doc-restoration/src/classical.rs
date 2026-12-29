use std::collections::VecDeque;

use image::imageops::{resize, FilterType};
use image::{Rgb, RgbImage};

use crate::interp::upsample_bilinear_f32;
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

/// Components below this count stay sequential; per-component parallel dispatch
/// would cost more than the ring aggregation it saves.
const MIN_PAR_COMPONENTS: usize = 64;

/// Removes isolated tiny dark achromatic components surrounded by bright neutral paper,
/// preserving real text strokes, nearby punctuation/dakuten, and photos/halftones.
pub(crate) fn despeckle_isolated_paper_specks(img: &RgbImage, max_area: usize) -> RgbImage {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    if max_area == 0 || w < 8 || h < 8 {
        return img.clone();
    }

    let total = w * h;
    let raw = img.as_raw();
    let mut lumas = vec![0.0f32; total];
    // Point-wise per pixel: banding cannot change any result.
    crate::parallel::map_row_bands(&mut lumas, w, |y0, band| {
        for (i, slot) in band.iter_mut().enumerate() {
            let p = (y0 * w + i) * 3;
            *slot = rgb_luma([raw[p], raw[p + 1], raw[p + 2]]);
        }
    });
    let paper_bg = estimate_paper_bg_f32(&lumas, w, h, 12);
    let mut cand = vec![0u8; total];
    // Point-wise per pixel: banding cannot change any result.
    crate::parallel::map_row_bands(&mut cand, w, |y0, band| {
        for (i, slot) in band.iter_mut().enumerate() {
            let idx = y0 * w + i;
            let p = [raw[idx * 3], raw[idx * 3 + 1], raw[idx * 3 + 2]];
            if (paper_bg[idx] - lumas[idx]) >= 0.045 && rgb_saturation(p) <= 0.18 {
                *slot = 1;
            }
        }
    });

    let (major_mask, small) = label_components(&cand, w, h, max_area);
    if small.is_empty() {
        return img.clone();
    }

    let near_major = dilate_max_f32(&major_mask, w, h, 10);
    let max_dim = (max_area as f32).sqrt().ceil() as usize + 3;

    // One fill color per component. Components are disjoint pixel sets and each
    // one's internal visit order is unchanged, so computing them in parallel is
    // bit-exact. Local `own`/`seen` marks over the bbox expanded by one ring
    // pixel replace the former shared stamp planes (and their wrap guard).
    let compute_fill = |comp: &SmallComponent| -> Option<Rgb<u8>> {
        let area = comp.pixels.len();
        let bbox_w = comp.max_x - comp.min_x + 1;
        let bbox_h = comp.max_y - comp.min_y + 1;
        if bbox_w > max_dim || bbox_h > max_dim {
            return None;
        }
        // Protect punctuation, dakuten, decimal points, and thin ruby near major ink.
        if area >= 3 && comp.pixels.iter().any(|&idx| near_major[idx] > 0.0) {
            return None;
        }
        let gw = bbox_w + 2;
        let gh = bbox_h + 2;
        let mut own = vec![false; gw * gh];
        let mut seen = vec![false; gw * gh];
        for &idx in &comp.pixels {
            let gx = idx % w + 1 - comp.min_x;
            let gy = idx / w + 1 - comp.min_y;
            own[gy * gw + gx] = true;
        }

        let mut sum_luma = 0.0f32;
        let mut min_luma = 1.0f32;
        let mut max_sat = 0.0f32;
        let mut sum_r = 0u32;
        let mut sum_g = 0u32;
        let mut sum_b = 0u32;
        let mut ring_count = 0usize;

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
                    let g = (ny + 1 - comp.min_y) * gw + (nx + 1 - comp.min_x);
                    if own[g] || seen[g] {
                        continue;
                    }
                    seen[g] = true;
                    ring_count += 1;
                    let p = (row + nx) * 3;
                    let l = lumas[row + nx];
                    sum_luma += l;
                    min_luma = min_luma.min(l);
                    max_sat = max_sat.max(rgb_saturation([raw[p], raw[p + 1], raw[p + 2]]));
                    sum_r += u32::from(raw[p]);
                    sum_g += u32::from(raw[p + 1]);
                    sum_b += u32::from(raw[p + 2]);
                }
            }
        }

        if ring_count == 0 {
            return None;
        }
        let mean_luma = sum_luma / ring_count as f32;
        if mean_luma < 0.80 || min_luma < 0.65 || max_sat > 0.18 {
            return None;
        }
        let n = ring_count as u32;
        Some(Rgb([
            ((sum_r + n / 2) / n) as u8,
            ((sum_g + n / 2) / n) as u8,
            ((sum_b + n / 2) / n) as u8,
        ]))
    };
    let fills = crate::parallel::map_items(&small, MIN_PAR_COMPONENTS, compute_fill);

    // Scattered writes over a tiny fraction of pixels: applying the fills
    // sequentially keeps the parallel section free of shared mutable state.
    let mut out = img.clone();
    let out_raw: &mut [u8] = &mut out;
    for (comp, fill) in small.iter().zip(fills) {
        if let Some(fill) = fill {
            for &idx in &comp.pixels {
                out_raw[idx * 3] = fill[0];
                out_raw[idx * 3 + 1] = fill[1];
                out_raw[idx * 3 + 2] = fill[2];
            }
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

/// Box-blurs the R, G, and B channels of `img` into normalized `0.0..=1.0` planes.
pub(crate) fn blurred_rgb_planes(img: &RgbImage, radius: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let raw = img.as_raw();
    let unpack = |channel: usize| {
        let mut plane = vec![0.0f32; w * h];
        crate::parallel::map_row_bands(&mut plane, w, |y0, band| {
            for (i, slot) in band.iter_mut().enumerate() {
                *slot = f32::from(raw[(y0 * w + i) * 3 + channel]) / 255.0;
            }
        });
        plane
    };
    let (r, g, b) = (unpack(0), unpack(1), unpack(2));
    (
        box_blur_f32(&r, w, h, radius),
        box_blur_f32(&g, w, h, radius),
        box_blur_f32(&b, w, h, radius),
    )
}

/// Separable box blur over a single-channel `f32` plane stored in row-major order.
pub(crate) fn box_blur_f32(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    debug_assert_eq!(
        src.len(),
        width * height,
        "plane length must match width * height"
    );
    // Horizontal pass: per-row prefix sums keep every access row-contiguous.
    // Window sizes only vary near the borders, so a per-column reciprocal turns
    // the per-pixel division into a multiply.
    let inv_width: Vec<f32> = (0..width)
        .map(|x| {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(width);
            1.0 / (hi - lo) as f32
        })
        .collect();
    let mut horiz = vec![0.0f32; width * height];
    // Rows are independent (each recomputes its own prefix), so the horizontal
    // pass parallelizes with bit-identical results.
    crate::parallel::map_row_bands(&mut horiz, width, |y0, band| {
        let mut prefix = vec![0.0f32; width + 1];
        let rows = band.len() / width;
        for y in y0..y0 + rows {
            let row = &src[y * width..(y + 1) * width];
            prefix[0] = 0.0;
            for (x, &v) in row.iter().enumerate() {
                prefix[x + 1] = prefix[x] + v;
            }
            let out_row = &mut band[(y - y0) * width..(y - y0 + 1) * width];
            for (x, slot) in out_row.iter_mut().enumerate() {
                let lo = x.saturating_sub(radius);
                let hi = (x + radius + 1).min(width);
                *slot = (prefix[hi] - prefix[lo]) * inv_width[x];
            }
        }
    });
    // Vertical pass: sliding per-column sums updated with O(1) row add/subtract so
    // every access stays contiguous in memory (the previous column-prefix walk was
    // strided by `width` and missed cache on almost every pixel).
    let mut out = vec![0.0f32; width * height];
    let mut col_sum = vec![0.0f32; width];
    let mut window = 0usize;
    let mut next_add = 0usize;
    let mut lo = 0usize;
    for y in 0..height {
        let new_lo = y.saturating_sub(radius);
        let hi = (y + radius + 1).min(height);
        while lo < new_lo {
            let row = &horiz[lo * width..(lo + 1) * width];
            for (sum, &v) in col_sum.iter_mut().zip(row.iter()) {
                *sum -= v;
            }
            lo += 1;
            window -= 1;
        }
        while next_add < hi {
            let row = &horiz[next_add * width..(next_add + 1) * width];
            for (sum, &v) in col_sum.iter_mut().zip(row.iter()) {
                *sum += v;
            }
            next_add += 1;
            window += 1;
        }
        debug_assert!(window >= 1, "vertical window must never be empty");
        let cnt = window as f32;
        let out_row = &mut out[y * width..(y + 1) * width];
        for (slot, &s) in out_row.iter_mut().zip(col_sum.iter()) {
            *slot = s / cnt;
        }
    }
    out
}

/// Vertical sliding-window max over `horiz` for output rows `[y_start, y_end)`,
/// written into the matching rows of `out` (a row band slice).
///
/// The per-column deque state is re-seeded from `y_start.saturating_sub(radius)`.
/// Because max is an exact operation, each output value depends only on its
/// clamped window contents, never on push history, so band-local runs are
/// bit-identical to a single sequential pass over the whole plane. (Contrast
/// with `box_blur_f32`, whose vertical pass carries floating-point sums whose
/// history-dependent rounding forbids banding.)
fn dilate_max_vertical_band(
    horiz: &[f32],
    out: &mut [f32],
    width: usize,
    height: usize,
    radius: usize,
    y_start: usize,
    y_end: usize,
) {
    // One monotonic deque per column in a flat ring buffer so row pushes and
    // window reads stay contiguous. Ring positions wrap with a conditional
    // subtract; `%` here would cost a hardware division per pixel.
    let cap = radius * 2 + 2;
    let cap_u = cap as u32;
    let mut ring_val = vec![0.0f32; width * cap];
    let mut ring_row = vec![0u32; width * cap];
    let mut head = vec![0u32; width];
    let mut count = vec![0u32; width];
    let mut pushed_row = y_start.saturating_sub(radius);
    for y in y_start..y_end {
        let lo = y.saturating_sub(radius);
        let hi = (y + radius).min(height - 1);
        // Push every column's value for newly visible rows.
        while pushed_row <= hi {
            let row = &horiz[pushed_row * width..(pushed_row + 1) * width];
            for (x, &v) in row.iter().enumerate() {
                let base = x * cap;
                while count[x] > 0 {
                    let back = head[x] + count[x] - 1;
                    let back_pos = if back >= cap_u { back - cap_u } else { back };
                    if ring_val[base + back_pos as usize] <= v {
                        count[x] -= 1;
                    } else {
                        break;
                    }
                }
                let pos = head[x] + count[x];
                let push_pos = if pos >= cap_u { pos - cap_u } else { pos };
                ring_val[base + push_pos as usize] = v;
                ring_row[base + push_pos as usize] = pushed_row as u32;
                count[x] += 1;
            }
            pushed_row += 1;
        }
        let lo_u = lo as u32;
        let out_row = &mut out[(y - y_start) * width..(y - y_start + 1) * width];
        for (x, slot) in out_row.iter_mut().enumerate() {
            let base = x * cap;
            while count[x] > 0 && ring_row[base + head[x] as usize] < lo_u {
                let next = head[x] + 1;
                head[x] = if next >= cap_u { next - cap_u } else { next };
                count[x] -= 1;
            }
            debug_assert!(count[x] > 0, "vertical window must never be empty");
            *slot = ring_val[base + head[x] as usize];
        }
    }
}

/// O(N) separable sliding-window maximum filter over a single-channel `f32` plane.
pub(crate) fn dilate_max_f32(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    debug_assert_eq!(
        src.len(),
        width * height,
        "plane length must match width * height"
    );
    let mut horiz = vec![0.0f32; width * height];
    // Rows are independent (per-row deque), so the horizontal pass parallelizes
    // with bit-identical results (max is exact and row-local).
    crate::parallel::map_row_bands(&mut horiz, width, |y0, band| {
        let mut dq: VecDeque<usize> = VecDeque::with_capacity(radius * 2 + 2);
        let rows = band.len() / width;
        for y in y0..y0 + rows {
            let row = &src[y * width..(y + 1) * width];
            let out_row = &mut band[(y - y0) * width..(y - y0 + 1) * width];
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
    });

    // The vertical pass parallelizes across taller row bands: max is exact, so
    // band-local deques re-seeded from `y0 - radius` produce bit-identical
    // windows (unlike the box blur's vertical pass, no FP accumulation history
    // is involved). 256-row bands amortize the per-band ring allocation.
    const VERTICAL_BAND_ROWS: usize = 256;
    let mut out = vec![0.0f32; width * height];
    crate::parallel::map_row_bands_sized(&mut out, width, VERTICAL_BAND_ROWS, |y0, band| {
        let rows = band.len() / width;
        dilate_max_vertical_band(&horiz, band, width, height, radius, y0, y0 + rows);
    });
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

fn restore_classical_with_scale(
    img: &RgbImage,
    cfg: &ClassicalConfig,
    scale_factor: usize,
    precomputed_bg: Option<&[f32]>,
    precomputed_lumas: Option<&[f32]>,
) -> RgbImage {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let owned_lumas: Vec<f32>;
    let lumas: &[f32] = match precomputed_lumas {
        Some(lumas) => {
            debug_assert_eq!(lumas.len(), w * h);
            lumas
        }
        None => {
            owned_lumas = img.pixels().map(|p| rgb_luma(p.0)).collect();
            &owned_lumas
        }
    };
    let owned_bg;
    let paper_bg = match precomputed_bg {
        Some(bg) => bg,
        None => {
            owned_bg = estimate_paper_bg_f32(lumas, w, h, cfg.blur_radius * scale_factor.max(1));
            &owned_bg
        }
    };

    let white_clip = 1.0 - 0.10 * cfg.whiten_strength;
    let black_lift = 0.28 * cfg.darken_strength;
    let denom = (white_clip - black_lift).max(0.10);
    let gamma = 1.0 + cfg.darken_strength * 1.4;

    // Fixed gamma curve over a clamped [0, 1] input: a small interpolated lookup
    // table replaces one `powf` per pixel (max error ~2e-8, far below the final
    // 1/255 quantization step) while staying deterministic for a given config.
    const LUT_BITS: u32 = 12;
    const LUT_N: usize = 1 << LUT_BITS;
    let lut_n = LUT_N as f32;
    let mut gamma_lut = vec![0.0f32; LUT_N + 1];
    for (i, slot) in gamma_lut.iter_mut().enumerate() {
        *slot = (i as f32 / lut_n).powf(gamma);
    }

    let mut darkened_plane = vec![0.0f32; w * h];
    // Point-wise per pixel: banding cannot change any result.
    crate::parallel::map_row_bands(&mut darkened_plane, w, |y0, band| {
        for (i, slot) in band.iter_mut().enumerate() {
            let idx = y0 * w + i;
            let l = lumas[idx];
            let local_bg = paper_bg[idx].max(0.25);
            let normalized = (l / local_bg).clamp(0.0, 1.0);
            let whitened = l * (1.0 - cfg.whiten_strength) + normalized * cfg.whiten_strength;
            let stretched = ((whitened - black_lift) / denom).clamp(0.0, 1.0);
            let t = stretched * lut_n;
            let i = (t as usize).min(LUT_N - 1);
            let frac = t - i as f32;
            *slot = gamma_lut[i] + (gamma_lut[i + 1] - gamma_lut[i]) * frac;
        }
    });

    // Scale-aware unsharp mask on the darkened luminance plane so 2x edges sharpen crisply.
    let fine = box_blur_f32(&darkened_plane, w, h, scale_factor.max(1));

    let mut out = RgbImage::new(w_u32, h_u32);
    let img_raw = img.as_raw();
    {
        let out_raw: &mut [u8] = &mut out;
        crate::parallel::map_row_bands(out_raw, w * 3, |y0, band| {
            for (i, slot) in band.chunks_exact_mut(3).enumerate() {
                let idx = y0 * w + i;
                let darkened = darkened_plane[idx];
                let detail = darkened - fine[idx];
                let edge_delta = if detail.abs() > cfg.noise_deadzone {
                    detail * cfg.sharpen_amount
                } else {
                    0.0
                };
                let target_l = (darkened + edge_delta).clamp(0.0, 1.0);
                let delta = target_l - lumas[idx];
                let p = idx * 3;
                let r = (f32::from(img_raw[p]) / 255.0 + delta).clamp(0.0, 1.0);
                let g = (f32::from(img_raw[p + 1]) / 255.0 + delta).clamp(0.0, 1.0);
                let b = (f32::from(img_raw[p + 2]) / 255.0 + delta).clamp(0.0, 1.0);
                slot[0] = (r * 255.0).round() as u8;
                slot[1] = (g * 255.0).round() as u8;
                slot[2] = (b * 255.0).round() as u8;
            }
        });
    }
    out
}

/// Print-like deterministic classical enhancement at 1x resolution.
pub(crate) fn restore_classical_1x(
    img: &RgbImage,
    cfg: &ClassicalConfig,
    precomputed_lumas: Option<&[f32]>,
) -> RgbImage {
    restore_classical_with_scale(img, cfg, 1, None, precomputed_lumas)
}

/// Print-like deterministic classical enhancement at 2x resolution.
pub(crate) fn restore_classical_2x(
    img: &RgbImage,
    cfg: &ClassicalConfig,
    precomputed_lumas_1x: Option<&[f32]>,
) -> RgbImage {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let owned_lumas_1x: Vec<f32>;
    let lumas_1x: &[f32] = match precomputed_lumas_1x {
        Some(lumas) => {
            debug_assert_eq!(lumas.len(), w * h);
            lumas
        }
        None => {
            owned_lumas_1x = img.pixels().map(|p| rgb_luma(p.0)).collect();
            &owned_lumas_1x
        }
    };
    let bg_1x = estimate_paper_bg_f32(lumas_1x, w, h, cfg.blur_radius);
    let bg_2x = upsample_bilinear_f32(&bg_1x, w, h, w * 2, h * 2);
    let upscaled = resize(img, w_u32 * 2, h_u32 * 2, FilterType::CatmullRom);
    restore_classical_with_scale(&upscaled, cfg, 2, Some(&bg_2x), None)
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
        let out_a = restore_classical_1x(&input, &cfg, None);
        let out_b = restore_classical_1x(&input, &cfg, None);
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
        let mild = restore_classical_1x(
            &input,
            &ClassicalConfig::from_preset(ClassicalPreset::Mild),
            None,
        )
        .get_pixel(20, 12)[0];
        let std_v = restore_classical_1x(
            &input,
            &ClassicalConfig::from_preset(ClassicalPreset::Standard),
            None,
        )
        .get_pixel(20, 12)[0];
        let crisp = restore_classical_1x(
            &input,
            &ClassicalConfig::from_preset(ClassicalPreset::Crisp),
            None,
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
        let out = restore_classical_2x(&input, &cfg, None);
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
    fn dilate_max_f32_parallel_matches_sequential() {
        // >= 64Ki elements so bands engage, and tall enough (> 256 rows) that
        // the vertical pass actually splits into multiple re-seeded bands.
        let (w, h) = (307usize, 333usize);
        let src: Vec<f32> = (0..(w * h))
            .map(|i| ((i * 2654435761) % 1000) as f32 / 1000.0)
            .collect();
        for radius in [1usize, 6, 12, 28] {
            let sequential = dilate_max_f32(&src, w, h, radius);
            let parallel = {
                let _guard = crate::parallel::RowParallelGuard::enable();
                dilate_max_f32(&src, w, h, radius)
            };
            assert_eq!(
                sequential, parallel,
                "radius={radius}: vertical banding must be bit-exact"
            );
        }
    }

    #[test]
    fn box_blur_f32_matches_brute_force() {
        let w = 37usize;
        let h = 23usize;
        let src: Vec<f32> = (0..(w * h))
            .map(|i| ((i * 13) % 29) as f32 / 29.0)
            .collect();
        for radius in [1usize, 2, 4, 9] {
            let got = box_blur_f32(&src, w, h, radius);
            for y in 0..h {
                for x in 0..w {
                    let mut sum = 0.0f32;
                    let mut count = 0usize;
                    for ky in y.saturating_sub(radius)..=(y + radius).min(h - 1) {
                        for kx in x.saturating_sub(radius)..=(x + radius).min(w - 1) {
                            sum += src[ky * w + kx];
                            count += 1;
                        }
                    }
                    let want = sum / count as f32;
                    assert!(
                        (got[y * w + x] - want).abs() < 2e-4,
                        "radius={radius} at ({x},{y}): got={}, want={want}",
                        got[y * w + x]
                    );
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
    fn despeckle_parallel_matches_sequential_with_many_specks() {
        // 100 isolated 2x2 specks so the >= 64 component threshold clears and
        // the per-component fill computation actually runs in parallel.
        let mut img = RgbImage::from_pixel(320, 320, Rgb([244, 244, 240]));
        for k in 0..100u32 {
            let x = 8 + (k % 10) * 30;
            let y = 8 + (k / 10) * 30;
            for dy in 0..2 {
                for dx in 0..2 {
                    img.put_pixel(x + dx, y + dy, Rgb([95, 95, 95]));
                }
            }
        }
        let sequential = despeckle_isolated_paper_specks(&img, 9);
        let parallel = {
            let _guard = crate::parallel::RowParallelGuard::enable();
            despeckle_isolated_paper_specks(&img, 9)
        };
        assert_eq!(sequential.as_raw(), parallel.as_raw());
        // Sanity: specks are actually despeckled.
        assert!(sequential.get_pixel(8, 8)[0] >= 230);
    }

    #[test]
    fn blurred_rgb_planes_preserve_channel_order_and_normalization() {
        let img = RgbImage::from_pixel(4, 3, Rgb([100, 150, 200]));
        let (r, g, b) = blurred_rgb_planes(&img, 1);
        assert_eq!(r.len(), 12);
        for i in 0..12 {
            assert!((r[i] - 100.0 / 255.0).abs() < 1e-6);
            assert!((g[i] - 150.0 / 255.0).abs() < 1e-6);
            assert!((b[i] - 200.0 / 255.0).abs() < 1e-6);
        }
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
            assert_eq!(restore_classical_1x(&tiny, &cfg, None).dimensions(), (w, h));
            assert_eq!(
                restore_classical_2x(&tiny, &cfg, None).dimensions(),
                (w * 2, h * 2)
            );
        }
    }
}
