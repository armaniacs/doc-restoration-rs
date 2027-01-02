//! Pure-Rust print-ready paper background estimation and protection-aware whitening.
//!
//! Separates a scanned page into:
//! - blank paper margins / scanner shading (whitened to pure `RGB(255, 255, 255)`),
//! - protected regions (saturated graphics, colored marks, dense halftones, shaded gray fills),
//! - dark ink strokes (left for text-path restoration without bleaching).

use image::RgbImage;

use crate::classical::{
    box_blur_binary_u8_f32, box_blur_f32, box_blur_horizontal_f32, box_blur_vertical_band,
    dilate_binary_u8, dilate_max_f32, estimate_paper_bg_f32, rgb_luma, unpack_rgb_planes,
    BOX_BLUR_BAND_ROWS,
};
use crate::interp::BilinearMap;
#[allow(unused_imports)]
use crate::profile_scope;
use crate::types::ScaleMode;

/// Full-resolution (1x input grid) paper surface and figure-protection analysis.
pub(crate) struct PaperAnalysis {
    pub paper_surface: Vec<f32>,
    pub protect: Vec<f32>,
    pub noise_sigma: f32,
    pub width: usize,
    pub height: usize,
}

#[inline]
fn smoothstep(x: f32, edge0: f32, edge1: f32) -> f32 {
    let span = (edge1 - edge0).max(1e-6);
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Computes the box-blurred RGB planes' chroma and color-protection planes in
/// one fused vertical pass: the three horizontal blur results feed a shared
/// sliding window and the chroma formulas, so the full-resolution blurred RGB
/// planes are never materialized. Every per-channel operation matches
/// `blurred_rgb_planes` + the pointwise chroma map bit-for-bit.
fn blurred_rgb_chroma_planes(img: &RgbImage, radius: usize) -> (Vec<f32>, Vec<f32>) {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let total = w * h;
    if w == 0 || h == 0 {
        return (Vec::new(), Vec::new());
    }
    let (r, g, b) = unpack_rgb_planes(img);
    // Release each source plane as soon as its horizontal pass finishes so the
    // peak stays at four live planes instead of six.
    let hr = box_blur_horizontal_f32(&r, w, h, radius);
    drop(r);
    let hg = box_blur_horizontal_f32(&g, w, h, radius);
    drop(g);
    let hb = box_blur_horizontal_f32(&b, w, h, radius);
    drop(b);

    let mut chroma = vec![0.0f32; total];
    let mut p_color = vec![0.0f32; total];
    profile_scope!("analysis.blurred_rgb_vertical", {
        crate::parallel::for_row_bands_fixed2(
            &mut chroma,
            &mut p_color,
            w,
            BOX_BLUR_BAND_ROWS,
            |y0, band_c, band_p| {
                let y1 = y0 + band_c.len() / w;
                // Shared band-local vertical sliding window (same seed/slide
                // order as `box_blur_vertical_f32`).
                box_blur_vertical_band(
                    [hr.as_slice(), hg.as_slice(), hb.as_slice()],
                    w,
                    h,
                    radius,
                    y0,
                    y1,
                    |y, sums, cnt| {
                        let off = (y - y0) * w;
                        let (sr, sg, sb) = (&sums[0], &sums[1], &sums[2]);
                        for x in 0..w {
                            let mr = sr[x] / cnt;
                            let mg = sg[x] / cnt;
                            let mb = sb[x] / cnt;
                            let max_c = mr.max(mg).max(mb);
                            let min_c = mr.min(mg).min(mb);
                            let ch_val = max_c - min_c;
                            let sat = ch_val / max_c.max(0.01);
                            band_c[off + x] = ch_val;
                            band_p[off + x] =
                                smoothstep(ch_val, 0.045, 0.095).max(smoothstep(sat, 0.09, 0.16));
                        }
                    },
                );
            },
        );
    });
    (chroma, p_color)
}

fn erode_min_f32(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let neg: Vec<f32> = src.iter().map(|&v| -v).collect();
    dilate_max_f32(&neg, width, height, radius)
        .into_iter()
        .map(|v| -v)
        .collect()
}

fn solve_3x3(m: [[f64; 3]; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let det = |a: [[f64; 3]; 3]| -> f64 {
        a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
            - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
            + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
    };
    let d = det(m);
    if d.abs() < 1e-9 {
        return None;
    }
    let mut mx = m;
    let mut my = m;
    let mut mz = m;
    for r in 0..3 {
        mx[r][0] = rhs[r];
        my[r][1] = rhs[r];
        mz[r][2] = rhs[r];
    }
    Some([det(mx) / d, det(my) / d, det(mz) / d])
}

fn fit_plane(samples: &[(f64, f64, f64)]) -> [f64; 3] {
    if samples.len() < 4 {
        if samples.is_empty() {
            return [1.0, 0.0, 0.0];
        }
        let mut vals: Vec<f64> = samples.iter().map(|s| s.2).collect();
        vals.sort_by(|a, b| a.total_cmp(b));
        return [vals[vals.len() / 2], 0.0, 0.0];
    }
    let mut s00 = 0.0;
    let mut s01 = 0.0;
    let mut s02 = 0.0;
    let mut s11 = 0.0;
    let mut s12 = 0.0;
    let mut s22 = 0.0;
    let mut r0 = 0.0;
    let mut r1 = 0.0;
    let mut r2 = 0.0;
    for &(x, y, z) in samples {
        s00 += 1.0;
        s01 += x;
        s02 += y;
        s11 += x * x;
        s12 += x * y;
        s22 += y * y;
        r0 += z;
        r1 += x * z;
        r2 += y * z;
    }
    let m = [[s00, s01, s02], [s01, s11, s12], [s02, s12, s22]];
    solve_3x3(m, [r0, r1, r2]).unwrap_or_else(|| {
        let mut vals: Vec<f64> = samples.iter().map(|s| s.2).collect();
        vals.sort_by(|a, b| a.total_cmp(b));
        [vals[vals.len() / 2], 0.0, 0.0]
    })
}

fn percentile_sorted(vals: &mut [f32], q: f32) -> f32 {
    if vals.is_empty() {
        return 1.0;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let idx = ((vals.len() - 1) as f32 * q.clamp(0.0, 1.0)).round() as usize;
    vals[idx.min(vals.len() - 1)]
}

fn estimate_plane_coarse(
    luma_smooth: &[f32],
    chroma_c: &[f32],
    halftone_c: &[bool],
    cw: usize,
    ch: usize,
) -> Vec<f32> {
    let gx = 8usize.min(cw);
    let gy = 8usize.min(ch);
    let mut samples: Vec<(f64, f64, f64)> = Vec::with_capacity(gx * gy);
    let mut vals: Vec<f32> = Vec::new();

    for by in 0..gy {
        let y0 = by * ch / gy;
        let y1 = ((by + 1) * ch / gy).max(y0 + 1).min(ch);
        for bx in 0..gx {
            let x0 = bx * cw / gx;
            let x1 = ((bx + 1) * cw / gx).max(x0 + 1).min(cw);
            vals.clear();
            let mut sx = 0.0f64;
            let mut sy = 0.0f64;
            let mut n = 0usize;
            for cy in y0..y1 {
                let row = cy * cw;
                for cx in x0..x1 {
                    let i = row + cx;
                    if chroma_c[i] <= 0.05 && !halftone_c[i] {
                        vals.push(luma_smooth[i]);
                        sx += (cx as f64 + 0.5) / cw as f64 - 0.5;
                        sy += (cy as f64 + 0.5) / ch as f64 - 0.5;
                        n += 1;
                    }
                }
            }
            if n > 0 {
                let p85 = percentile_sorted(&mut vals, 0.85) as f64;
                samples.push((sx / n as f64, sy / n as f64, p85));
            }
        }
    }

    let first = fit_plane(&samples);
    let kept: Vec<(f64, f64, f64)> = samples
        .iter()
        .copied()
        .filter(|&(x, y, z)| z - (first[0] + first[1] * x + first[2] * y) >= -0.035)
        .collect();
    let coeff = if kept.len() >= 4 {
        fit_plane(&kept)
    } else {
        first
    };

    let mut plane = vec![0.0f32; cw * ch];
    for cy in 0..ch {
        let ny = (cy as f64 + 0.5) / ch as f64 - 0.5;
        let row = cy * cw;
        for cx in 0..cw {
            let nx = (cx as f64 + 0.5) / cw as f64 - 0.5;
            plane[row + cx] = (coeff[0] + coeff[1] * nx + coeff[2] * ny) as f32;
        }
    }
    plane
}

fn detect_shaded_boxes_coarse(
    luma_c: &[f32],
    plane: &[f32],
    chroma_c: &[f32],
    ink_frac_c: &[f32],
    halftone_c: &[bool],
    cw: usize,
    ch: usize,
) -> Vec<f32> {
    let total = cw * ch;
    let mut cand = vec![false; total];
    for i in 0..total {
        let drop = plane[i] - luma_c[i];
        let is_shaded = (0.032..=0.95).contains(&drop)
            && chroma_c[i] <= 0.06
            && (drop >= 0.35 || ink_frac_c[i] < 0.22);
        if is_shaded {
            cand[i] = true;
        }
    }

    let mut visited = vec![false; total];
    let mut kept_raw = vec![0.0f32; total];
    let mut queue = Vec::new();
    for start in 0..total {
        if !cand[start] || visited[start] {
            continue;
        }
        visited[start] = true;
        queue.clear();
        queue.push(start);
        let mut head = 0usize;
        let sx = start % cw;
        let sy = start / cw;
        let mut min_x = sx;
        let mut max_x = sx;
        let mut min_y = sy;
        let mut max_y = sy;
        let mut touch_left = false;
        let mut touch_right = false;
        let mut touch_top = false;
        let mut touch_bottom = false;
        let mut adj_halftone = false;
        let mut jump_sum = 0.0f32;
        let mut jump_count = 0usize;

        while head < queue.len() {
            let cur = queue[head];
            head += 1;
            let cx = cur % cw;
            let cy = cur / cw;
            min_x = min_x.min(cx);
            max_x = max_x.max(cx);
            min_y = min_y.min(cy);
            max_y = max_y.max(cy);
            if cx == 0 {
                touch_left = true;
            }
            if cx + 1 == cw {
                touch_right = true;
            }
            if cy == 0 {
                touch_top = true;
            }
            if cy + 1 == ch {
                touch_bottom = true;
            }

            let nbrs = [
                (cy > 0).then(|| cur - cw),
                (cy + 1 < ch).then(|| cur + cw),
                (cx > 0).then(|| cur - 1),
                (cx + 1 < cw).then(|| cur + 1),
            ];
            for n in nbrs.into_iter().flatten() {
                if halftone_c[n] {
                    adj_halftone = true;
                }
                if cand[n] {
                    if !visited[n] {
                        visited[n] = true;
                        queue.push(n);
                    }
                } else if chroma_c[n] <= 0.06 {
                    jump_sum += luma_c[n] - luma_c[cur];
                    jump_count += 1;
                }
            }
        }

        let area = queue.len();
        let bbox_w = max_x - min_x + 1;
        let bbox_h = max_y - min_y + 1;
        if area < 20 || bbox_w < 4 || bbox_h < 4 {
            continue;
        }
        let spans_opposite = (touch_left && touch_right) || (touch_top && touch_bottom);
        let mean_jump = if jump_count > 0 {
            jump_sum / jump_count as f32
        } else {
            0.0
        };
        if adj_halftone || (!spans_opposite && mean_jump >= 0.022) {
            for &idx in &queue {
                kept_raw[idx] = 1.0;
            }
        }
    }

    if !kept_raw.iter().any(|&v| v > 0.0) {
        return kept_raw;
    }
    // Close small interior gaps inside shaded fills/stipples without bloating outer margins.
    erode_min_f32(&dilate_max_f32(&kept_raw, cw, ch, 2), cw, ch, 2)
}

fn estimate_noise_sigma(lumas: &[f32], paper_surface: &[f32], protect: &[f32]) -> f32 {
    let mut devs = Vec::new();
    let step = (lumas.len() / 16_384).max(1);
    for i in (0..lumas.len()).step_by(step) {
        if protect[i] < 0.05 {
            let diff = paper_surface[i] - lumas[i];
            if diff.abs() <= 0.12 {
                devs.push(diff.abs());
            }
        }
    }
    if devs.len() < 16 {
        return 0.015;
    }
    devs.sort_by(|a, b| a.total_cmp(b));
    let mad = devs[devs.len() / 2];
    (1.4826 * mad).clamp(0.005, 0.06)
}

/// Analyzes page-scale illumination and protects color graphics, dense halftones,
/// and interior light-gray shaded boxes from paper whitening.
/// `local_bg` may carry a shared radius-8 background plane computed by the caller.
pub(crate) fn analyze_paper_and_protection(
    img: &RgbImage,
    lumas: &[f32],
    halftone_guard: &[bool],
    local_bg: Option<&[f32]>,
) -> PaperAnalysis {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let total = w * h;
    if w < 8 || h < 8 || total == 0 {
        return PaperAnalysis {
            paper_surface: vec![1.0; total],
            protect: vec![1.0; total],
            noise_sigma: 0.015,
            width: w,
            height: h,
        };
    }
    debug_assert_eq!(lumas.len(), total);
    debug_assert_eq!(halftone_guard.len(), total);

    let owned_bg;
    let local_bg_1x: &[f32] = match local_bg {
        Some(bg) => {
            debug_assert_eq!(bg.len(), total);
            bg
        }
        None => {
            owned_bg = profile_scope!(
                "analysis.bg_estimate",
                estimate_paper_bg_f32(lumas, w, h, 8)
            );
            &owned_bg
        }
    };

    let (chroma_1x, p_color_raw) = profile_scope!(
        "analysis.blurred_rgb_chroma",
        blurred_rgb_chroma_planes(img, 2)
    );
    let p_color_dil = profile_scope!(
        "analysis.p_color_dilate",
        dilate_max_f32(&p_color_raw, w, h, 1)
    );
    let p_color_blur = profile_scope!("analysis.p_color_blur", box_blur_f32(&p_color_dil, w, h, 1));

    let ht_halo = profile_scope!("analysis.ht_halo", {
        if halftone_guard.iter().any(|&v| v) {
            // The guard plane is binary, so dilation r1 is an exact bitset OR;
            // blur the resulting {0,1} plane and keep it as f32 for the combine.
            let guard_u8: Vec<u8> = halftone_guard.iter().map(|&v| u8::from(v)).collect();
            let exp = dilate_binary_u8(&guard_u8, w, h, 1);
            box_blur_binary_u8_f32(&exp, w, h, 2)
        } else {
            vec![0.0; total]
        }
    });

    let long_side = w.max(h);
    let down = (long_side as f32 / 128.0).max(1.0);
    let cw = ((w as f32 / down).round() as usize).clamp(8, w);
    let ch = ((h as f32 / down).round() as usize).clamp(8, h);
    let ctotal = cw * ch;

    // One coarse cell per element: each cell sums a fixed pixel range in
    // row-major order, so per-cell accumulation is independent of scheduling
    // and the reduction stays bit-identical to the sequential double loop. The
    // cells partition the image, so results do not depend on the banding.
    #[derive(Clone, Copy)]
    struct CoarseCell {
        luma: f32,
        chroma: f32,
        ink_frac: f32,
        halftone: bool,
    }
    let mut cells = vec![
        CoarseCell {
            luma: 0.0,
            chroma: 0.0,
            ink_frac: 0.0,
            halftone: false,
        };
        ctotal
    ];
    profile_scope!("analysis.coarse.cells", {
        crate::parallel::map_row_bands_min(&mut cells, cw, total, |cy0, band| {
            let cell_rows = band.len() / cw;
            for cy in cy0..cy0 + cell_rows {
                let y0 = cy * h / ch;
                let y1 = ((cy + 1) * h / ch).max(y0 + 1).min(h);
                for cx in 0..cw {
                    let x0 = cx * w / cw;
                    let x1 = ((cx + 1) * w / cw).max(x0 + 1).min(w);
                    let mut sum_l = 0.0f32;
                    let mut sum_c = 0.0f32;
                    let mut ink_cnt = 0usize;
                    let mut ht_any = false;
                    let mut n = 0usize;
                    for y in y0..y1 {
                        let row = y * w;
                        for x in x0..x1 {
                            let i = row + x;
                            sum_l += lumas[i];
                            sum_c += chroma_1x[i];
                            if local_bg_1x[i] - lumas[i] >= 0.24 {
                                ink_cnt += 1;
                            }
                            if halftone_guard[i] {
                                ht_any = true;
                            }
                            n += 1;
                        }
                    }
                    let inv = 1.0 / n as f32;
                    band[(cy - cy0) * cw + cx] = CoarseCell {
                        luma: sum_l * inv,
                        chroma: sum_c * inv,
                        ink_frac: ink_cnt as f32 * inv,
                        halftone: ht_any,
                    };
                }
            }
        });
    });
    let mut luma_c = Vec::with_capacity(ctotal);
    let mut chroma_c = Vec::with_capacity(ctotal);
    let mut ink_frac_c = Vec::with_capacity(ctotal);
    let mut halftone_c = Vec::with_capacity(ctotal);
    for cell in &cells {
        luma_c.push(cell.luma);
        chroma_c.push(cell.chroma);
        ink_frac_c.push(cell.ink_frac);
        halftone_c.push(cell.halftone);
    }

    let luma_smooth_c = profile_scope!("analysis.coarse.blur", box_blur_f32(&luma_c, cw, ch, 1));
    let plane_c = profile_scope!(
        "analysis.coarse.plane_fit",
        estimate_plane_coarse(&luma_smooth_c, &chroma_c, &halftone_c, cw, ch)
    );
    let paper_surface_c: Vec<f32> = profile_scope!("analysis.coarse.det_morph", {
        let det_c: Vec<f32> = luma_smooth_c
            .iter()
            .zip(plane_c.iter())
            .map(|(&l, &p)| l - p)
            .collect();
        let r_loc = (cw.max(ch) / 16).clamp(2, 8);
        let dilated_det = dilate_max_f32(&det_c, cw, ch, r_loc);
        let eroded_det = erode_min_f32(&dilated_det, cw, ch, r_loc);
        let closed_det = box_blur_f32(&eroded_det, cw, ch, 2);
        plane_c
            .iter()
            .zip(closed_det.iter())
            .map(|(&p, &d)| (p + d).clamp(0.25, 1.0))
            .collect()
    });

    let shaded_c = profile_scope!(
        "analysis.coarse.shaded",
        detect_shaded_boxes_coarse(
            &luma_c,
            &plane_c,
            &chroma_c,
            &ink_frac_c,
            &halftone_c,
            cw,
            ch,
        )
    );

    let mut paper_surface = vec![0.0f32; total];
    let mut protect = vec![0.0f32; total];
    let fullres_map = profile_scope!("analysis.fullres.map_new", BilinearMap::new(cw, ch, w, h));
    // Point-wise per pixel: banding cannot change any result.
    profile_scope!("analysis.fullres.pass", {
        crate::parallel::map_row_bands2(
            &mut paper_surface,
            &mut protect,
            w,
            |y0, band_s, band_p| {
                let rows = band_s.len() / w;
                for yy in 0..rows {
                    let y = y0 + yy;
                    let row = yy * w;
                    for x in 0..w {
                        let idx = y * w + x;
                        let (surface, p_box) =
                            fullres_map.sample2(&paper_surface_c, &shaded_c, cw, x, y);
                        band_s[row + x] = surface;
                        let p_col = p_color_dil[idx].max(p_color_blur[idx]);
                        let ht_core_v = if halftone_guard[idx] { 1.0f32 } else { 0.0f32 };
                        let p_ht = ht_core_v.max(ht_halo[idx]);
                        let combined = p_col.max(p_ht).max(p_box).clamp(0.0, 1.0);
                        band_p[row + x] = if combined >= 0.99 { 1.0 } else { combined };
                    }
                }
            },
        );
    });

    let noise_sigma = profile_scope!(
        "analysis.noise",
        estimate_noise_sigma(lumas, &paper_surface, &protect)
    );
    PaperAnalysis {
        paper_surface,
        protect,
        noise_sigma,
        width: w,
        height: h,
    }
}

/// Normalizes unprotected blank paper margins and scanner shading to pure white
/// (`RGB(255, 255, 255)`), preserving protected graphics verbatim.
pub(crate) fn whiten_paper_background(
    bg: &RgbImage,
    analysis: &PaperAnalysis,
    scale: ScaleMode,
) -> RgbImage {
    let (ow_u32, oh_u32) = bg.dimensions();
    let (ow, oh) = (ow_u32 as usize, oh_u32 as usize);
    let _ = scale;
    let white_point = (1.0 - (3.0 * analysis.noise_sigma).max(0.08)).clamp(0.82, 0.93);
    let low_edge = white_point - 0.12;
    let mut out = RgbImage::new(ow_u32, oh_u32);
    // 1x (analysis plane size == output size): the bilinear map would be the
    // identity, so read the analysis planes directly. For 1x, tx = ty = 0 in
    // `BilinearMap::sample`, so this is bit-identical to sampling.
    let identity = analysis.width == ow && analysis.height == oh;
    let map = (!identity).then(|| {
        profile_scope!(
            "whiten.map_new",
            BilinearMap::new(analysis.width, analysis.height, ow, oh)
        )
    });
    let src = bg.as_raw();
    debug_assert_eq!(src.len(), ow * oh * 3);

    // Point-wise per pixel: banding cannot change any result.
    let out_raw: &mut [u8] = &mut out;
    profile_scope!("whiten.pass", {
        crate::parallel::map_row_bands(out_raw, ow * 3, |y0, band| {
            let rows = band.len() / (ow * 3);
            for yy in 0..rows {
                let oy = y0 + yy;
                for x in 0..ow {
                    let idx = oy * ow + x;
                    let slot = &mut band[(yy * ow + x) * 3..(yy * ow + x) * 3 + 3];
                    let p0 = src[idx * 3];
                    let p1 = src[idx * 3 + 1];
                    let p2 = src[idx * 3 + 2];
                    let (prot, p) = match map.as_ref() {
                        Some(map) => map.sample2(
                            &analysis.protect,
                            &analysis.paper_surface,
                            analysis.width,
                            x,
                            oy,
                        ),
                        None => (analysis.protect[idx], analysis.paper_surface[idx]),
                    };
                    let allow = 1.0 - prot;
                    if allow <= 0.001 {
                        slot[0] = p0;
                        slot[1] = p1;
                        slot[2] = p2;
                        continue;
                    }
                    let p = p.max(0.25);
                    let l = rgb_luma([p0, p1, p2]);
                    let rel = (l / p).clamp(0.0, 1.2);
                    let w_white = smoothstep(rel, low_edge, white_point);
                    let eff_white = allow * w_white;
                    let eff_norm = allow * (1.0 - w_white);

                    let inv_p = 1.0 / p;
                    let orig = [f32::from(p0), f32::from(p1), f32::from(p2)];
                    for (s, &o) in slot.iter_mut().zip(orig.iter()) {
                        let norm = (o * inv_p).clamp(0.0, 255.0);
                        let lifted = o * (1.0 - eff_norm) + norm * eff_norm;
                        let final_v = lifted * (1.0 - eff_white) + 255.0 * eff_white;
                        *s = final_v.round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        });
    });
    out
}

/// Gently snaps near-white neutral pixels in unprotected regions to exact `RGB(255, 255, 255)`
/// so restored text halos and `FullPage` margins print cleanly without faint toner dots.
pub(crate) fn snap_near_white_paper(
    img: &mut RgbImage,
    analysis: &PaperAnalysis,
    scale: ScaleMode,
) {
    let (ow_u32, oh_u32) = img.dimensions();
    let (ow, oh) = (ow_u32 as usize, oh_u32 as usize);
    let _ = scale;
    // See `whiten_paper_background`: for 1x the map is the identity.
    let identity = analysis.width == ow && analysis.height == oh;
    let map = (!identity).then(|| {
        profile_scope!(
            "snap.map_new",
            BilinearMap::new(analysis.width, analysis.height, ow, oh)
        )
    });
    // Point-wise per pixel: banding cannot change any result.
    let img_raw: &mut [u8] = img;
    profile_scope!("snap.pass", {
        crate::parallel::map_row_bands(img_raw, ow * 3, |y0, band| {
            let rows = band.len() / (ow * 3);
            for yy in 0..rows {
                let oy = y0 + yy;
                for x in 0..ow {
                    let idx = oy * ow + x;
                    let slot = &mut band[(yy * ow + x) * 3..(yy * ow + x) * 3 + 3];
                    let prot = match map.as_ref() {
                        Some(map) => map.sample(&analysis.protect, analysis.width, x, oy),
                        None => analysis.protect[idx],
                    };
                    let allow = 1.0 - prot;
                    if allow <= 0.001 {
                        continue;
                    }
                    let (p0, p1, p2) = (slot[0], slot[1], slot[2]);
                    let max_c = p0.max(p1).max(p2);
                    let min_c = p0.min(p1).min(p2);
                    if f32::from(max_c - min_c) / 255.0 > 0.06 {
                        continue;
                    }
                    let l = rgb_luma([p0, p1, p2]);
                    if l < 0.86 {
                        continue;
                    }
                    let t = smoothstep(l, 0.86, 0.93) * allow;
                    slot[0] = (f32::from(p0) * (1.0 - t) + 255.0 * t)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    slot[1] = (f32::from(p1) * (1.0 - t) + 255.0 * t)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    slot[2] = (f32::from(p2) * (1.0 - t) + 255.0 * t)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mask::estimate_halftone_guard;
    use image::Rgb;

    fn run_whiten(img: &RgbImage) -> (RgbImage, PaperAnalysis) {
        let (w, h) = (img.width() as usize, img.height() as usize);
        let lumas: Vec<f32> = img.pixels().map(|p| rgb_luma(p.0)).collect();
        let (_, guard) = estimate_halftone_guard(&lumas, w, h);
        let analysis = analyze_paper_and_protection(img, &lumas, &guard, None);
        let out = whiten_paper_background(img, &analysis, ScaleMode::X1);
        (out, analysis)
    }

    #[test]
    fn blurred_rgb_chroma_planes_matches_separate_stages_bits() {
        let (w, h) = (37u32, 23u32);
        let mut img = RgbImage::new(w, h);
        let mut seed = 7u32;
        for y in 0..h {
            for x in 0..w {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let r = (seed >> 24) as u8;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let g = (seed >> 24) as u8;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let b = (seed >> 24) as u8;
                img.put_pixel(x, y, Rgb([r, g, b]));
            }
        }
        let (chroma, p_color) = blurred_rgb_chroma_planes(&img, 2);
        let (mr, mg, mb) = crate::classical::blurred_rgb_planes(&img, 2);
        for i in 0..(w * h) as usize {
            let max_c = mr[i].max(mg[i]).max(mb[i]);
            let min_c = mr[i].min(mg[i]).min(mb[i]);
            let ch_val = max_c - min_c;
            let sat = ch_val / max_c.max(0.01);
            let p = smoothstep(ch_val, 0.045, 0.095).max(smoothstep(sat, 0.09, 0.16));
            assert_eq!(chroma[i].to_bits(), ch_val.to_bits(), "chroma i={i}");
            assert_eq!(p_color[i].to_bits(), p.to_bits(), "p_color i={i}");
        }
    }

    #[test]
    fn blurred_rgb_chroma_planes_matches_separate_stages_across_bands_and_threads() {
        // 131x513 = 67,203 elements clears MIN_PAR_ELEMENTS (65,536) and spans
        // three BOX_BLUR_BAND_ROWS (256) bands with a 1-row final band.
        let (w, h) = (131u32, 513u32);
        assert!((w * h) as usize >= 1 << 16 && h as usize > BOX_BLUR_BAND_ROWS);
        let mut img = RgbImage::new(w, h);
        let mut seed = 17u32;
        for y in 0..h {
            for x in 0..w {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let r = (seed >> 24) as u8;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let g = (seed >> 24) as u8;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let b = (seed >> 24) as u8;
                img.put_pixel(x, y, Rgb([r, g, b]));
            }
        }
        // Reference separation must run without the row-parallel guard.
        let (mr, mg, mb) = crate::classical::blurred_rgb_planes(&img, 2);
        let mut want_chroma = vec![0.0f32; (w * h) as usize];
        let mut want_p = vec![0.0f32; (w * h) as usize];
        for i in 0..(w * h) as usize {
            let max_c = mr[i].max(mg[i]).max(mb[i]);
            let min_c = mr[i].min(mg[i]).min(mb[i]);
            let ch_val = max_c - min_c;
            let sat = ch_val / max_c.max(0.01);
            want_chroma[i] = ch_val;
            want_p[i] = smoothstep(ch_val, 0.045, 0.095).max(smoothstep(sat, 0.09, 0.16));
        }
        for parallel in [false, true] {
            let (chroma, p_color) = {
                let _guard = if parallel {
                    Some(crate::parallel::RowParallelGuard::enable())
                } else {
                    None
                };
                blurred_rgb_chroma_planes(&img, 2)
            };
            for i in 0..(w * h) as usize {
                assert_eq!(
                    chroma[i].to_bits(),
                    want_chroma[i].to_bits(),
                    "chroma parallel={parallel} i={i}"
                );
                assert_eq!(
                    p_color[i].to_bits(),
                    want_p[i].to_bits(),
                    "p_color parallel={parallel} i={i}"
                );
            }
        }
        // Zero-dimension guards must not panic.
        let empty = RgbImage::new(0, 0);
        let (c, p) = blurred_rgb_chroma_planes(&empty, 2);
        assert!(c.is_empty() && p.is_empty());
    }

    #[test]
    fn shaded_noisy_ramp_whitened_to_pure_white() {
        let (w, h) = (240u32, 160u32);
        let mut img = RgbImage::new(w, h);
        let mut seed = 42u32;
        for y in 0..h {
            for x in 0..w {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let n = ((seed >> 24) as i32 - 128) / 28; // about +-4 luma noise
                let base = 170.0 + 70.0 * (x as f32 / (w - 1) as f32);
                let v = (base + n as f32).clamp(0.0, 255.0) as u8;
                img.put_pixel(x, y, Rgb([v, v, v]));
            }
        }
        let (out, _) = run_whiten(&img);
        for (x, y) in [(4, 80), (60, 80), (120, 80), (230, 80)] {
            let p = out.get_pixel(x, y).0;
            assert!(
                p[0] >= 252 && p[1] >= 252 && p[2] >= 252,
                "expected near/pure white at ({x},{y}), got {p:?}"
            );
        }
    }

    #[test]
    fn saturated_photo_and_yellow_box_preserved_verbatim() {
        let mut img = RgbImage::from_pixel(240, 160, Rgb([238, 236, 230]));
        for y in 50..120 {
            for x in 30..100 {
                img.put_pixel(x, y, Rgb([240, 230, 40]));
            }
            for x in 130..210 {
                img.put_pixel(x, y, Rgb([195, 75, 45]));
            }
        }
        let (out, _) = run_whiten(&img);
        assert_eq!(out.get_pixel(10, 10).0, [255, 255, 255]);
        assert_eq!(out.get_pixel(65, 85).0, [240, 230, 40]);
        assert_eq!(out.get_pixel(170, 85).0, [195, 75, 45]);
    }

    #[test]
    fn dense_monochrome_halftone_map_stays_protected() {
        let mut img = RgbImage::from_pixel(220, 160, Rgb([240, 240, 236]));
        for y in 40..120u32 {
            for x in 60..160u32 {
                let v = if (x * 7 + y * 13) % 3 == 0 { 125 } else { 60 };
                img.put_pixel(x, y, Rgb([v, v, v]));
            }
        }
        let (out, _) = run_whiten(&img);
        assert_eq!(out.get_pixel(10, 10).0, [255, 255, 255]);
        assert_eq!(out.get_pixel(110, 80).0, img.get_pixel(110, 80).0);
    }

    #[test]
    fn interior_light_gray_shaded_box_is_protected() {
        let mut img = RgbImage::from_pixel(240, 180, Rgb([250, 250, 248]));
        for y in 60..145 {
            for x in 30..120 {
                img.put_pixel(x, y, Rgb([232, 232, 232]));
            }
        }
        let (out, _) = run_whiten(&img);
        assert_eq!(out.get_pixel(10, 10).0, [255, 255, 255]);
        let box_px = out.get_pixel(75, 100).0;
        assert!(
            box_px[0] <= 238,
            "light gray shaded box must not be bleached to white, got {box_px:?}"
        );
    }

    #[test]
    fn tiny_images_do_not_panic() {
        for (w, h) in [(1, 1), (4, 3)] {
            let tiny = RgbImage::from_pixel(w, h, Rgb([220, 220, 220]));
            let (out, _) = run_whiten(&tiny);
            assert_eq!(out.dimensions(), (w, h));
        }
    }
}
