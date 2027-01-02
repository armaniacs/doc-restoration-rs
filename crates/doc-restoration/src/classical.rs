use image::{Rgb, RgbImage};

use crate::interp::upsample_bilinear_f32;
#[allow(unused_imports)]
use crate::profile_scope;
use crate::types::ClassicalConfig;

/// Catmull-Rom cubic basis (a = -0.5), the standard image-spline kernel.
#[inline]
fn catrom_kernel(t: f32) -> f32 {
    let a = t.abs();
    if a < 1.0 {
        1.5 * a * a * a - 2.5 * a * a + 1.0
    } else if a < 2.0 {
        -0.5 * a * a * a + 2.5 * a * a - 4.0 * a + 2.0
    } else {
        0.0
    }
}

/// Precomputed 4-tap Catmull-Rom sampling for one axis of a 2x upscale:
/// destination index -> clamped source taps + weights.
fn catrom_taps_2x(n: usize) -> (Vec<[u32; 4]>, Vec<[f32; 4]>) {
    let mut idx = Vec::with_capacity(n * 2);
    let mut wts = Vec::with_capacity(n * 2);
    for x in 0..n * 2 {
        // Destination pixel center mapped into source coordinates.
        let sx = (x as f32 + 0.5) / 2.0 - 0.5;
        let base = sx.floor();
        let base = base as i64;
        let mut taps = [0u32; 4];
        let mut ws = [0.0f32; 4];
        for (k, slot) in taps.iter_mut().enumerate() {
            let tap = (base + k as i64 - 1).clamp(0, n as i64 - 1) as u32;
            let weight = catrom_kernel(sx - tap as f32);
            *slot = tap;
            ws[k] = weight;
        }
        idx.push(taps);
        wts.push(ws);
    }
    (idx, wts)
}

/// Catmull-Rom (bicubic, a = -0.5) 2x upscale of an RGB image, separable into
/// two row-parallel passes with precomputed per-column / per-row tap weights.
///
/// Replaces the `image` crate's single-threaded `resize(.., CatmullRom)` for
/// the fixed 2x case. v0.4.0: output pixels may differ from the crate sampler
/// by rounding; bit-exactness across thread counts is preserved because every
/// output pixel is an independent fixed-weight convolution.
pub(crate) fn upscale_rgb_catrom_2x(img: &RgbImage) -> RgbImage {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let src = img.as_raw();
    let (taps_x, wts_x) = catrom_taps_2x(w);
    let (taps_y, wts_y) = catrom_taps_2x(h);

    // Horizontal pass: (w, h) -> (2w, h) intermediate in f32 so the two passes
    // compose without intermediate quantization.
    let mut mid = vec![0.0f32; w * 2 * h * 3];
    crate::parallel::map_row_bands(&mut mid, w * 6, |y0, band| {
        let rows = band.len() / (w * 6);
        for y in y0..y0 + rows {
            let src_row = &src[y * w * 3..(y + 1) * w * 3];
            for x2 in 0..w * 2 {
                let taps = &taps_x[x2];
                let ws = &wts_x[x2];
                let mut acc = [0.0f32; 3];
                for (k, &tap) in taps.iter().enumerate() {
                    let p = &src_row[tap as usize * 3..tap as usize * 3 + 3];
                    let wk = ws[k];
                    acc[0] += f32::from(p[0]) * wk;
                    acc[1] += f32::from(p[1]) * wk;
                    acc[2] += f32::from(p[2]) * wk;
                }
                let mid_row = &mut band[(y - y0) * w * 6..];
                mid_row[x2 * 3..x2 * 3 + 3].copy_from_slice(&acc);
            }
        }
    });

    // Vertical pass: (2w, h) -> (2w, 2h), rounding once to u8.
    let mut out = RgbImage::new(w_u32 * 2, h_u32 * 2);
    let out_raw: &mut [u8] = &mut out;
    crate::parallel::map_row_bands(out_raw, w * 6, |y0, band| {
        let rows = band.len() / (w * 6);
        for y2 in y0..y0 + rows {
            let taps = &taps_y[y2];
            let ws = &wts_y[y2];
            let out_row = &mut band[(y2 - y0) * w * 6..];
            for x2 in 0..w * 2 {
                let mut acc = [0.0f32; 3];
                for (k, &tap) in taps.iter().enumerate() {
                    let p = &mid[tap as usize * w * 6 + x2 * 3..tap as usize * w * 6 + x2 * 3 + 3];
                    let wk = ws[k];
                    acc[0] += p[0] * wk;
                    acc[1] += p[1] * wk;
                    acc[2] += p[2] * wk;
                }
                for c in 0..3 {
                    out_row[x2 * 3 + c] = acc[c].round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    });
    out
}

/// Upscale baseline used when `RestorationMethod::Original` is requested with `ScaleMode::X2`.
pub(crate) fn upscale_original_2x(img: &RgbImage) -> RgbImage {
    upscale_rgb_catrom_2x(img)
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

/// Horizontal run span (inclusive), in global scan order.
#[derive(Clone, Copy)]
struct RunSpan {
    y: u32,
    x0: u32,
    x1: u32,
}

/// Union-find root lookup with full path compression.
fn uf_find(parent: &mut [u32], mut i: usize) -> usize {
    let mut root = i;
    while parent[root] as usize != root {
        root = parent[root] as usize;
    }
    while parent[i] as usize != root {
        let next = parent[i] as usize;
        parent[i] = root as u32;
        i = next;
    }
    root
}

#[inline]
fn spans_touch(a: &RunSpan, b: &RunSpan) -> bool {
    // 8-adjacency between consecutive rows: the x ranges may overlap or abut.
    (a.x0 as i64) <= b.x1 as i64 + 1 && (b.x0 as i64) <= a.x1 as i64 + 1
}

/// 8-connected component labeling of a binary mask via row-band parallel
/// union-find over horizontal runs. Replaces the former sequential BFS flood
/// fill: every output (per-pixel component membership and size) is a pure
/// function of the mask, so threading cannot change it. (v0.4.0: the order in
/// which a component's pixels are enumerated changed from BFS to scan order.)
struct ComponentLabeling {
    /// Per run: the pixel count of its component.
    comp_size: Vec<u32>,
    /// Per run: its component's representative run (fully compressed).
    root_of_run: Vec<u32>,
    /// Horizontal foreground runs in global scan order (row, then x).
    runs: Vec<RunSpan>,
}

const LABEL_BAND_ROWS: usize = 256;

fn label_components_union_find(mask: &[u8], width: usize, height: usize) -> ComponentLabeling {
    let total = width * height;
    // Phase 1: per band, find horizontal runs (scan order) and union runs of
    // adjacent rows inside the band with a band-local union-find.
    let bands: Vec<(Vec<RunSpan>, Vec<u32>)> =
        crate::parallel::map_bands_collect(height, total, LABEL_BAND_ROWS, |y0, y1| {
            let mut runs: Vec<RunSpan> = Vec::new();
            let mut parent: Vec<u32> = Vec::new();
            let (mut prev_start, mut prev_end) = (0usize, 0usize);
            for y in y0..y1 {
                let row = y * width;
                let mut x = 0usize;
                let row_first_run = runs.len();
                while x < width {
                    if mask[row + x] == 0 {
                        x += 1;
                        continue;
                    }
                    let x0 = x;
                    while x < width && mask[row + x] != 0 {
                        x += 1;
                    }
                    let id = runs.len();
                    runs.push(RunSpan {
                        y: y as u32,
                        x0: x0 as u32,
                        x1: (x - 1) as u32,
                    });
                    parent.push(id as u32);
                    if y > y0 {
                        // Union with overlapping/adjacent runs of the previous
                        // row (both lists are sorted by x0). The current run's
                        // span is runs[id].
                        let mut bi = prev_start;
                        while bi < prev_end {
                            if (runs[bi].x1 as i64) + 1 < x0 as i64 {
                                bi += 1;
                                continue;
                            }
                            if (runs[bi].x0 as i64) > runs[id].x1 as i64 + 1 {
                                break;
                            }
                            let ra = uf_find(&mut parent, bi);
                            let rb = uf_find(&mut parent, id);
                            if ra != rb {
                                parent[ra.max(rb)] = ra.min(rb) as u32;
                            }
                            bi += 1;
                        }
                    }
                }
                prev_start = row_first_run;
                prev_end = runs.len();
            }
            (runs, parent)
        });

    // Global run ids: bands concatenate in scan order.
    let mut offsets = Vec::with_capacity(bands.len() + 1);
    let mut acc = 0u32;
    for (runs, _) in &bands {
        offsets.push(acc);
        acc += runs.len() as u32;
    }
    offsets.push(acc);
    let n_runs = acc as usize;

    // Global parent: map each run through its band-local root. Bands touch
    // only their own run ranges, so the mapping is independent per band; take
    // ownership of the local parents to compress them in place.
    let mut band_runs: Vec<Vec<RunSpan>> = Vec::with_capacity(bands.len());
    let mut parent: Vec<u32> = Vec::with_capacity(n_runs);
    for (bi, (runs, mut local_parent)) in bands.into_iter().enumerate() {
        for i in 0..runs.len() {
            let local_root = uf_find(&mut local_parent, i);
            parent.push(offsets[bi] + local_root as u32);
        }
        band_runs.push(runs);
    }

    let mut runs_all: Vec<RunSpan> = Vec::with_capacity(n_runs);
    for runs in &band_runs {
        runs_all.extend_from_slice(runs);
    }

    // Merge bands: union runs of each band's last row with touching runs of
    // the next band's first row (sequential, O(runs on the boundary)). Row
    // ranges come from the fixed grid, not from run presence, because a band
    // (or its boundary row) may have no runs at all.
    for bi in 0..band_runs.len().saturating_sub(1) {
        let yb = ((bi + 1) * LABEL_BAND_ROWS).min(height) - 1;
        let runs_a = &band_runs[bi];
        let runs_b = &band_runs[bi + 1];
        let a_start = runs_a.partition_point(|r| (r.y as usize) < yb);
        let b_end = runs_b.partition_point(|r| (r.y as usize) <= yb + 1);
        let mut ai = a_start;
        let mut bj = 0usize;
        let base_a = offsets[bi];
        let base_b = offsets[bi + 1];
        while ai < runs_a.len() && bj < b_end {
            if spans_touch(&runs_a[ai], &runs_b[bj]) {
                let ra = uf_find(&mut parent, base_a as usize + ai);
                let rb = uf_find(&mut parent, base_b as usize + bj);
                if ra != rb {
                    parent[ra.max(rb)] = ra.min(rb) as u32;
                }
            }
            if runs_a[ai].x1 <= runs_b[bj].x1 {
                ai += 1;
            } else {
                bj += 1;
            }
        }
    }

    // Component sizes, then full path compression (sequential over runs; a
    // realistic mask has far fewer runs than pixels).
    let mut comp_size = vec![0u32; n_runs];
    for (i, r) in runs_all.iter().enumerate() {
        let root = uf_find(&mut parent, i);
        comp_size[root] += r.x1 - r.x0 + 1;
    }
    let root_of_run: Vec<u32> = (0..n_runs)
        .map(|i| uf_find(&mut parent, i) as u32)
        .collect();

    ComponentLabeling {
        comp_size,
        root_of_run,
        runs: runs_all,
    }
}

/// Labels connected components of a binary mask, returning `(major_mask, small)`.
///
/// `major_mask` is a `{0,1}` `u8` plane (components larger than `max_area`),
/// consumed only by binary dilation. `small` components are grouped in
/// first-pixel scan order with their pixels in scan order; both are pure
/// functions of the mask. Iterating runs directly avoids materializing a
/// per-pixel run-id plane.
fn label_components(
    mask: &[u8],
    width: usize,
    height: usize,
    max_area: usize,
) -> (Vec<u8>, Vec<SmallComponent>) {
    let total = width * height;
    if total == 0 {
        return (Vec::new(), Vec::new());
    }
    let labeling = label_components_union_find(mask, width, height);

    let mut major_mask = vec![0u8; total];
    let mut small: Vec<SmallComponent> = Vec::new();
    let mut slot_of_root: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for (run_idx, r) in labeling.runs.iter().enumerate() {
        let root = labeling.root_of_run[run_idx];
        let row = r.y as usize * width;
        let x0 = r.x0 as usize;
        let x1 = r.x1 as usize;
        if labeling.comp_size[root as usize] > max_area as u32 {
            major_mask[row + x0..=row + x1].fill(1);
        } else {
            let slot = match slot_of_root.get(&root) {
                Some(&s) => s,
                None => {
                    small.push(SmallComponent {
                        pixels: Vec::new(),
                        min_x: usize::MAX,
                        max_x: 0,
                        min_y: usize::MAX,
                        max_y: 0,
                    });
                    slot_of_root.insert(root, small.len() - 1);
                    small.len() - 1
                }
            };
            let comp = &mut small[slot];
            comp.pixels.extend(row + x0..=row + x1);
            let y = r.y as usize;
            comp.min_x = comp.min_x.min(x0);
            comp.max_x = comp.max_x.max(x1);
            comp.min_y = comp.min_y.min(y);
            comp.max_y = comp.max_y.max(y);
        }
    }

    (major_mask, small)
}

/// Components below this count stay sequential; per-component parallel dispatch
/// would cost more than the ring aggregation it saves.
const MIN_PAR_COMPONENTS: usize = 64;

/// Precomputed planes produced while despeckling, reusable only when the
/// returned image is pixel-identical to the input (no speck was removed).
pub(crate) struct DespecklePlanes {
    pub lumas: Vec<f32>,
    pub paper_bg12: Vec<f32>,
}

/// Result of despeckling: the output image plus the planes computed on its way
/// when the image was returned unchanged.
pub(crate) struct DespeckleResult {
    pub image: RgbImage,
    pub unchanged_planes: Option<DespecklePlanes>,
}

/// Removes isolated tiny dark achromatic components surrounded by bright neutral paper,
/// preserving real text strokes, nearby punctuation/dakuten, and photos/halftones.
///
/// Additionally returns the luma plane and radius-12 paper background plane
/// when the image was returned unchanged so the caller can reuse them instead
/// of recomputing the same work.
pub(crate) fn despeckle_isolated_paper_specks_with_planes(
    img: &RgbImage,
    max_area: usize,
) -> DespeckleResult {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    if max_area == 0 || w < 8 || h < 8 {
        return DespeckleResult {
            image: img.clone(),
            unchanged_planes: None,
        };
    }

    let total = w * h;
    let raw = img.as_raw();
    let lumas = profile_scope!("despeckle.luma", {
        let mut lumas = vec![0.0f32; total];
        // Point-wise per pixel: banding cannot change any result.
        crate::parallel::map_row_bands(&mut lumas, w, |y0, band| {
            for (i, slot) in band.iter_mut().enumerate() {
                let p = (y0 * w + i) * 3;
                *slot = rgb_luma([raw[p], raw[p + 1], raw[p + 2]]);
            }
        });
        lumas
    });
    let paper_bg = profile_scope!("despeckle.bg12", estimate_paper_bg_f32(&lumas, w, h, 12));
    let cand = profile_scope!("despeckle.cand", {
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
        cand
    });

    let (major_mask, small) =
        profile_scope!("despeckle.label", label_components(&cand, w, h, max_area));
    if small.is_empty() {
        return DespeckleResult {
            image: img.clone(),
            unchanged_planes: Some(DespecklePlanes {
                lumas,
                paper_bg12: paper_bg,
            }),
        };
    }

    let near_major = profile_scope!(
        "despeckle.dilate_r10",
        dilate_binary_u8(&major_mask, w, h, 10)
    );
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
        if area >= 3 && comp.pixels.iter().any(|&idx| near_major[idx] != 0) {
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
    let fills = profile_scope!(
        "despeckle.fill_eval",
        crate::parallel::map_items(&small, MIN_PAR_COMPONENTS, compute_fill)
    );

    // Scattered writes over a tiny fraction of pixels: applying the fills
    // sequentially keeps the parallel section free of shared mutable state.
    let mut out = img.clone();
    let out_raw: &mut [u8] = &mut out;
    profile_scope!("despeckle.fill_apply", {
        for (comp, fill) in small.iter().zip(fills) {
            if let Some(fill) = fill {
                for &idx in &comp.pixels {
                    out_raw[idx * 3] = fill[0];
                    out_raw[idx * 3 + 1] = fill[1];
                    out_raw[idx * 3 + 2] = fill[2];
                }
            }
        }
    });
    DespeckleResult {
        image: out,
        unchanged_planes: None,
    }
}

/// Filters isolated tiny components from a binary `{0,1}` `u8` mask when no
/// major component lies nearby. Non-zero bytes are treated as foreground.
pub(crate) fn filter_isolated_binary_specks(
    binary: &[u8],
    width: usize,
    height: usize,
    max_area: usize,
    protect_radius: usize,
) -> Vec<u8> {
    if max_area == 0 || width == 0 || height == 0 {
        return binary.to_vec();
    }
    let (major_mask, small) = profile_scope!(
        "specks.label",
        label_components(binary, width, height, max_area)
    );
    if small.is_empty() {
        return binary.to_vec();
    }
    let near_major = profile_scope!(
        "specks.dilate_r10",
        dilate_binary_u8(&major_mask, width, height, protect_radius)
    );
    let mut out = binary.to_vec();
    profile_scope!("specks.apply", {
        for comp in &small {
            if comp.pixels.iter().all(|&idx| near_major[idx] == 0) {
                for &idx in &comp.pixels {
                    out[idx] = 0;
                }
            }
        }
    });
    out
}

/// Unpacks an RGB image into three normalized `0.0..=1.0` f32 planes in one
/// pass over the interleaved bytes. Shared by the separate and fused RGB blur
/// paths so their normalization and scan order cannot diverge.
pub(crate) fn unpack_rgb_planes(img: &RgbImage) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let total = w * h;
    let mut r = vec![0.0f32; total];
    let mut g = vec![0.0f32; total];
    let mut b = vec![0.0f32; total];
    if w == 0 || h == 0 {
        return (r, g, b);
    }
    let raw = img.as_raw();
    crate::parallel::map_row_bands3(&mut r, &mut g, &mut b, w, |y0, br, bg, bb| {
        let rows = br.len() / w;
        for yy in 0..rows {
            let row = (y0 + yy) * w;
            let out = yy * w;
            for x in 0..w {
                let p = (row + x) * 3;
                br[out + x] = f32::from(raw[p]) / 255.0;
                bg[out + x] = f32::from(raw[p + 1]) / 255.0;
                bb[out + x] = f32::from(raw[p + 2]) / 255.0;
            }
        }
    });
    (r, g, b)
}

/// Box-blurs the R, G, and B channels of `img` into normalized `0.0..=1.0` planes.
///
/// Note: a fused variant that computed horizontal prefix sums directly from
/// the strided RGB bytes (skipping the unpack planes) was measured slower
/// (7.96ms vs 5.93ms for 1240x1754, in-process interleaved A/B) because the
/// strided byte reads cost more than the contiguous-plane read-back. Keep the
/// unpack-then-blur shape.
pub(crate) fn blurred_rgb_planes(img: &RgbImage, radius: usize) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (r, g, b) = unpack_rgb_planes(img);
    (
        box_blur_f32(&r, w, h, radius),
        box_blur_f32(&g, w, h, radius),
        box_blur_f32(&b, w, h, radius),
    )
}

/// Fixed vertical band height shared by every separable box-blur pass. The
/// band-local re-seeding makes outputs depend on these band boundaries, so all
/// blur callers (including fused variants) must use the same constant.
pub(crate) const BOX_BLUR_BAND_ROWS: usize = 256;

/// Horizontal pass of the separable box blur (row-parallel, bit-exact).
///
/// Degenerate inputs (`radius == 0`, zero width or height) return `src`
/// unchanged, matching `box_blur_f32` and `box_blur_binary_u8_f32`.
pub(crate) fn box_blur_horizontal_f32(
    src: &[f32],
    width: usize,
    height: usize,
    radius: usize,
) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    box_blur_horizontal_impl(src, width, height, radius, |v| v)
}

/// Separable box blur of a binary `{0,1}` `u8` plane, returning `f32`. Reads the
/// compact byte plane directly into the prefix sums instead of converting it to
/// an intermediate `f32` plane first; the arithmetic matches blurring the
/// equivalent `f32` plane bit-for-bit.
pub(crate) fn box_blur_binary_u8_f32(
    src: &[u8],
    width: usize,
    height: usize,
    radius: usize,
) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return src.iter().map(|&v| f32::from(v)).collect();
    }
    debug_assert_eq!(src.len(), width * height);
    let horiz = box_blur_horizontal_impl(src, width, height, radius, f32::from);
    box_blur_vertical_f32(&horiz, width, height, radius)
}

fn box_blur_horizontal_impl<T: Copy + Sync>(
    src: &[T],
    width: usize,
    height: usize,
    radius: usize,
    to_f32: impl Fn(T) -> f32 + Sync,
) -> Vec<f32> {
    debug_assert!(radius > 0 && width > 0 && height > 0);
    debug_assert_eq!(src.len(), width * height);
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
    profile_scope!("box_blur.horiz", {
        crate::parallel::map_row_bands(&mut horiz, width, |y0, band| {
            let rows = band.len() / width;
            let inv_full = 1.0f32 / (2 * radius + 1) as f32;
            // The prefix accumulation is a serial FP dependency chain per row.
            // Interleaving four independent rows hides the add latency while
            // keeping each row's exact summation order, so the result stays
            // bit-identical to the single-row loop.
            let left_end = radius.min(width);
            let right_start = width.saturating_sub(radius).max(left_end);
            let mut prefixes = vec![0.0f32; 4 * (width + 1)];
            let mut y_off = 0usize;
            while y_off < rows {
                if y_off + 4 <= rows {
                    let base = (y0 + y_off) * width;
                    let (s0, rest) = src[base..].split_at(width);
                    let (s1, rest) = rest.split_at(width);
                    let (s2, rest) = rest.split_at(width);
                    let s3 = &rest[..width];
                    let (p0, rest) = prefixes.split_at_mut(width + 1);
                    let (p1, rest) = rest.split_at_mut(width + 1);
                    let (p2, rest) = rest.split_at_mut(width + 1);
                    let p3 = &mut rest[..width + 1];
                    p0[0] = 0.0;
                    p1[0] = 0.0;
                    p2[0] = 0.0;
                    p3[0] = 0.0;
                    for x in 0..width {
                        p0[x + 1] = p0[x] + to_f32(s0[x]);
                        p1[x + 1] = p1[x] + to_f32(s1[x]);
                        p2[x + 1] = p2[x] + to_f32(s2[x]);
                        p3[x + 1] = p3[x] + to_f32(s3[x]);
                    }
                    let (o0, rest) = band[y_off * width..].split_at_mut(width);
                    let (o1, rest) = rest.split_at_mut(width);
                    let (o2, rest) = rest.split_at_mut(width);
                    let (o3, _) = rest.split_at_mut(width);
                    let groups: [(&[f32], &mut [f32]); 4] =
                        [(p0, o0), (p1, o1), (p2, o2), (p3, o3)];
                    for (prefix, out_row) in groups {
                        for x in 0..left_end {
                            let hi = (x + radius + 1).min(width);
                            out_row[x] = (prefix[hi] - prefix[0]) * inv_width[x];
                        }
                        for x in left_end..right_start {
                            out_row[x] = (prefix[x + radius + 1] - prefix[x - radius]) * inv_full;
                        }
                        for x in right_start..width {
                            let lo = x.saturating_sub(radius);
                            out_row[x] = (prefix[width] - prefix[lo]) * inv_width[x];
                        }
                    }
                    y_off += 4;
                } else {
                    let y = y0 + y_off;
                    let prefix = &mut prefixes[..width + 1];
                    let row = &src[y * width..(y + 1) * width];
                    prefix[0] = 0.0;
                    for (x, v) in row.iter().enumerate() {
                        prefix[x + 1] = prefix[x] + to_f32(*v);
                    }
                    let out_row = &mut band[y_off * width..(y_off + 1) * width];
                    for x in 0..width {
                        let lo = x.saturating_sub(radius);
                        let hi = (x + radius + 1).min(width);
                        out_row[x] = (prefix[hi] - prefix[lo]) * inv_width[x];
                    }
                    y_off += 1;
                }
            }
        });
    });
    horiz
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
    let horiz = box_blur_horizontal_f32(src, width, height, radius);
    box_blur_vertical_f32(&horiz, width, height, radius)
}

/// Runs the band-local vertical sliding-window accumulation shared by every
/// separable box blur (`box_blur_vertical_f32` and the fused RGB/chroma pass).
///
/// Each band re-seeds its per-channel column sums by adding the first window's
/// rows in ascending order, then slides with O(1) row add/subtract in the exact
/// same order. `for_row_bands_fixed` keeps the same fixed band boundaries in
/// sequential and parallel modes, so results stay bit-identical; callers only
/// supply the per-row output computation via `emit(y, sums, cnt)`.
///
/// (v0.4.0: band-local re-seeding replaced the one sliding history over the
/// whole plane, so outputs differ from v0.3.x by floating-point rounding only,
/// within the brute-force test tolerance.)
pub(crate) fn box_blur_vertical_band<const N: usize, F>(
    horiz: [&[f32]; N],
    width: usize,
    height: usize,
    radius: usize,
    y0: usize,
    y1: usize,
    mut emit: F,
) where
    F: FnMut(usize, &[Vec<f32>; N], f32),
{
    for h in &horiz {
        debug_assert_eq!(h.len(), width * height);
    }
    let mut sums: [Vec<f32>; N] = std::array::from_fn(|_| vec![0.0f32; width]);
    let mut lo = y0.saturating_sub(radius);
    let seed_end = (y0 + radius + 1).min(height);
    for row_idx in lo..seed_end {
        let base = row_idx * width;
        for (sum, h) in sums.iter_mut().zip(horiz.iter()) {
            let row = &h[base..base + width];
            for (s, &v) in sum.iter_mut().zip(row.iter()) {
                *s += v;
            }
        }
    }
    let mut window = seed_end - lo;
    let mut next_add = seed_end;
    for y in y0..y1 {
        let new_lo = y.saturating_sub(radius);
        let hi = (y + radius + 1).min(height);
        while lo < new_lo {
            let base = lo * width;
            for (sum, h) in sums.iter_mut().zip(horiz.iter()) {
                let row = &h[base..base + width];
                for (s, &v) in sum.iter_mut().zip(row.iter()) {
                    *s -= v;
                }
            }
            lo += 1;
            window -= 1;
        }
        while next_add < hi {
            let base = next_add * width;
            for (sum, h) in sums.iter_mut().zip(horiz.iter()) {
                let row = &h[base..base + width];
                for (s, &v) in sum.iter_mut().zip(row.iter()) {
                    *s += v;
                }
            }
            next_add += 1;
            window += 1;
        }
        debug_assert!(window >= 1, "vertical window must never be empty");
        let cnt = window as f32;
        emit(y, &sums, cnt);
    }
}

/// Vertical pass of the separable box blur over a horizontal-pass plane.
pub(crate) fn box_blur_vertical_f32(
    horiz: &[f32],
    width: usize,
    height: usize,
    radius: usize,
) -> Vec<f32> {
    debug_assert_eq!(horiz.len(), width * height);
    let mut out = vec![0.0f32; width * height];
    profile_scope!("box_blur.vert", {
        crate::parallel::for_row_bands_fixed(&mut out, width, BOX_BLUR_BAND_ROWS, |y0, band| {
            let y1 = y0 + band.len() / width;
            box_blur_vertical_band([horiz], width, height, radius, y0, y1, |y, sums, cnt| {
                let out_row = &mut band[(y - y0) * width..(y + 1 - y0) * width];
                for (slot, &s) in out_row.iter_mut().zip(sums[0].iter()) {
                    *slot = s / cnt;
                }
            });
        });
    });
    out
}

/// Horizontal sliding-window maximum of one row (`radius` clamped at edges).
/// The interior uses a fixed tap count per radius so LLVM can vectorize across
/// uncompressed columns. Inputs are finite f32 planes.
#[inline]
fn dilate_max_row(src_row: &[f32], out_row: &mut [f32], radius: usize) {
    let width = src_row.len();
    debug_assert_eq!(width, out_row.len());
    if width <= 2 * radius {
        for (x, slot) in out_row.iter_mut().enumerate() {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(width);
            let mut m = src_row[lo];
            for &v in &src_row[lo..hi] {
                if v > m {
                    m = v;
                }
            }
            *slot = m;
        }
        return;
    }
    for (x, slot) in out_row.iter_mut().enumerate().take(radius) {
        let hi = x + radius + 1;
        let mut m = src_row[0];
        for &v in &src_row[..hi] {
            if v > m {
                m = v;
            }
        }
        *slot = m;
    }
    let inner_end = width - radius;
    match radius {
        1 => {
            for x in 1..inner_end {
                let a = src_row[x - 1].max(src_row[x]);
                out_row[x] = a.max(src_row[x + 1]);
            }
        }
        2 => {
            for x in 2..inner_end {
                let a = src_row[x - 2].max(src_row[x - 1]);
                let b = src_row[x].max(src_row[x + 1]);
                out_row[x] = a.max(b).max(src_row[x + 2]);
            }
        }
        3 => {
            for x in 3..inner_end {
                let a = src_row[x - 3].max(src_row[x - 2]).max(src_row[x - 1]);
                let b = src_row[x].max(src_row[x + 1]).max(src_row[x + 2]);
                out_row[x] = a.max(b).max(src_row[x + 3]);
            }
        }
        _ => {
            for x in radius..inner_end {
                let mut m = src_row[x - radius];
                for k in 1..=2 * radius {
                    let v = src_row[x - radius + k];
                    if v > m {
                        m = v;
                    }
                }
                out_row[x] = m;
            }
        }
    }
    for (x, slot) in out_row.iter_mut().enumerate().skip(inner_end) {
        let lo = x - radius;
        let mut m = src_row[lo];
        for &v in &src_row[lo..] {
            if v > m {
                m = v;
            }
        }
        *slot = m;
    }
}

/// Direct separable maximum filter for small radii (`1..=3`): one fused pass
/// per row band that first max-combines `2r+1` horizontal taps into extended
/// band rows, then reduces `2r+1` of those rows vertically. For tiny windows
/// this beats the van Herk block decomposition because it skips the two
/// auxiliary full planes and the separate combine pass (~3x less memory
/// traffic). Max is exact, so any banding or visit order is bit-identical.
fn dilate_max_f32_small(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    debug_assert!((1..=3).contains(&radius));
    let mut out = vec![0.0f32; width * height];
    const BAND_ROWS: usize = 256;
    crate::parallel::map_row_bands_sized(&mut out, width, BAND_ROWS, |y0, band| {
        let rows = band.len() / width;
        // Extended row range covering every window that touches [y0, y0+rows).
        let y_lo = y0.saturating_sub(radius);
        let y_hi = (y0 + rows + radius).min(height);
        let ext = y_hi - y_lo;
        // hrows[i] = horizontal window max of source row y_lo + i.
        let mut hrows = vec![0.0f32; ext * width];
        for (i, y) in (y_lo..y_hi).enumerate() {
            let src_row = &src[y * width..(y + 1) * width];
            let h_row = &mut hrows[i * width..(i + 1) * width];
            dilate_max_row(src_row, h_row, radius);
        }
        // Vertical reduce over the (clamped) 2r+1 hrows rows per output row.
        for y in y0..y0 + rows {
            let lo_i = y.saturating_sub(radius) - y_lo;
            let hi_i = (y + radius + 1).min(height) - y_lo;
            let out_row = &mut band[(y - y0) * width..(y + 1 - y0) * width];
            out_row.copy_from_slice(&hrows[lo_i * width..(lo_i + 1) * width]);
            for i in lo_i + 1..hi_i {
                let h_row = &hrows[i * width..(i + 1) * width];
                for (slot, &v) in out_row.iter_mut().zip(h_row.iter()) {
                    if v > *slot {
                        *slot = v;
                    }
                }
            }
        }
    });
    out
}

/// O(N) separable sliding-window maximum filter over a single-channel `f32`
/// plane (van Herk / Gil-Werman block decomposition, row-parallel).
///
/// Both passes replace monotonic deques with 2r+1-sized block prefix/suffix
/// maxima. Max is exact, so every evaluation order is bit-identical, and the
/// block decomposition covers each clamped window exactly (see the vertical
/// pass comment): with block height equal to the window size, a window either
/// coincides with a block or crosses exactly one boundary, where the suffix of
/// the lower row and the prefix of the upper row meet with no slack.
pub(crate) fn dilate_max_f32(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || width == 0 || height == 0 {
        return src.to_vec();
    }
    debug_assert_eq!(
        src.len(),
        width * height,
        "plane length must match width * height"
    );
    if radius <= 3 {
        return profile_scope!(
            "dilate.small",
            dilate_max_f32_small(src, width, height, radius)
        );
    }
    dilate_max_f32_vhg(src, width, height, radius)
}

/// Binary dilation (separable max filter on `{0,1}`) returning `{0,1}`.
///
/// Thresholding commutes with max, so for a binary plane an exact morphological
/// dilation is just "any nonzero pixel in the window". Both passes operate on a
/// packed bitset of `ceil(width / 64)` `u64` words per row:
/// - horizontal: OR each row with its own bit shifts `1..=radius` (including
///   the carry bits that cross word boundaries), `radius * words` word ops per
///   row;
/// - vertical: OR the clamped `2 * radius + 1` rows word-wise, `(2 * radius + 1)
///   * words` word ops per row;
/// - unpack the result back to `u8` `{0, 1}`.
///
/// Total cost is `O(radius * ceil(width / 64) * height)` 64-bit word
/// operations (not radius-independent `O(N)`), with row bands parallelized
/// against the source pixel count. Non-zero input bytes are treated as set
/// bits.
pub(crate) fn dilate_binary_u8(src: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    debug_assert_eq!(src.len(), width * height);
    if radius == 0 {
        return src.iter().map(|&v| u8::from(v != 0)).collect();
    }
    let words = width.div_ceil(64);
    // Horizontal pass: 64-bit rows, dilation = OR over bit shifts 1..=r.
    // The bitset plane has far fewer elements than pixels, so gate parallelism
    // on the source pixel work instead of the output element count.
    let mut hbits = vec![0u64; words * height];
    crate::parallel::map_row_bands_min(&mut hbits, words, src.len(), |y0, band| {
        let rows = band.len() / words;
        let mut inw = vec![0u64; words];
        for yy in 0..rows {
            let y = y0 + yy;
            let srow = &src[y * width..(y + 1) * width];
            inw.fill(0);
            for (x, &v) in srow.iter().enumerate() {
                if v != 0 {
                    inw[x >> 6] |= 1u64 << (x & 63);
                }
            }
            let out = &mut band[yy * words..(yy + 1) * words];
            out.copy_from_slice(&inw);
            for s in 1..=radius {
                let wo = s / 64;
                let bs = s % 64;
                for i in 0..words {
                    let left = if i >= wo {
                        let mut v = inw[i - wo] << bs;
                        if bs > 0 && i > wo {
                            v |= inw[i - wo - 1] >> (64 - bs);
                        }
                        v
                    } else {
                        0
                    };
                    let right = if i + wo < words {
                        let mut v = inw[i + wo] >> bs;
                        if bs > 0 && i + wo + 1 < words {
                            v |= inw[i + wo + 1] << (64 - bs);
                        }
                        v
                    } else {
                        0
                    };
                    out[i] |= left | right;
                }
            }
        }
    });
    // Vertical pass: word-parallel OR over the clamped row window.
    let mut vbits = vec![0u64; words * height];
    crate::parallel::map_row_bands_min(&mut vbits, words, src.len(), |y0, band| {
        let rows = band.len() / words;
        for yy in 0..rows {
            let y = y0 + yy;
            let lo = y.saturating_sub(radius);
            let hi = (y + radius + 1).min(height);
            let out = &mut band[yy * words..(yy + 1) * words];
            out.fill(0);
            for ky in lo..hi {
                let row = &hbits[ky * words..(ky + 1) * words];
                for (o, &v) in out.iter_mut().zip(row.iter()) {
                    *o |= v;
                }
            }
        }
    });
    let mut out = vec![0u8; width * height];
    crate::parallel::map_row_bands(&mut out, width, |y0, band| {
        let rows = band.len() / width;
        for yy in 0..rows {
            let y = y0 + yy;
            let row = &vbits[y * words..(y + 1) * words];
            let orow = &mut band[yy * width..(yy + 1) * width];
            for x in 0..width {
                orow[x] = u8::from((row[x >> 6] >> (x & 63)) & 1 != 0);
            }
        }
    });
    out
}

/// van Herk / Gil-Werman block-decomposition maximum filter (any radius).
fn dilate_max_f32_vhg(src: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let block = radius * 2 + 1;
    // Band height for every plane pass: tall enough to amortize per-band
    // re-reads (< block rows) and dispatches, fine enough for load balance.
    const VERTICAL_BAND_ROWS: usize = 256;

    // Horizontal pass: rows are independent, so banding stays bit-exact. The
    // block boundary walks with a countdown instead of `%` (a hardware
    // division per pixel would dominate at these sizes). 256-row bands keep
    // the dispatch count low; rows own all their state either way.
    let mut horiz = vec![0.0f32; width * height];
    profile_scope!("dilate.horiz", {
        crate::parallel::map_row_bands_sized(&mut horiz, width, VERTICAL_BAND_ROWS, |y0, band| {
            let rows = band.len() / width;
            // Rightmost block length (the last block may be partial).
            let first_countdown = if width % block == 0 {
                block
            } else {
                width % block
            };
            let last_block_start = (width - 1) / block * block;
            // Combine: with block == window size, max(suffix[lo], prefix[hi])
            // covers the clamped window exactly (see the vertical pass).
            let combine = |suffix: &[f32], prefix: &[f32], out_row: &mut [f32]| {
                for x in 0..width {
                    if x >= radius && x + radius < width {
                        let s = suffix[x - radius];
                        let p = prefix[x + radius];
                        out_row[x] = if s >= p { s } else { p };
                    } else if x + radius < width {
                        // Left edge (x < r): lo clamps to 0 and x + r < 2r + 1 ==
                        // block, so prefix[x + r] is exactly the clamped window.
                        out_row[x] = prefix[x + radius];
                    } else if x >= radius {
                        // Right edge: suffix[x - r] already covers the whole
                        // clamped window when x - r is in the last block;
                        // otherwise prefix[width - 1] supplies the lower part.
                        let s = suffix[x - radius];
                        if x - radius >= last_block_start {
                            out_row[x] = s;
                        } else {
                            let p = prefix[width - 1];
                            out_row[x] = if s >= p { s } else { p };
                        }
                    } else {
                        // Narrow row (width <= 2r): the window is the whole row
                        // and one block spans it, so suffix[0] is exact.
                        out_row[x] = suffix[0];
                    }
                }
            };
            // Interleave four independent rows in the suffix/prefix sweeps so the
            // serial max dependency chain is hidden. Each row keeps its exact
            // per-element comparison order, so the result stays bit-identical.
            const G: usize = 4;
            let mut suffix = vec![0.0f32; G * width];
            let mut prefix = vec![0.0f32; G * width];
            let mut y_off = 0usize;
            while y_off < rows {
                if y_off + G <= rows {
                    let base = (y0 + y_off) * width;
                    let src_g = &src[base..base + G * width];
                    // suffix[x] = max of row[x..=block_end(x)-1], the last block
                    // clamped to width - 1.
                    let mut running = [0.0f32; G];
                    let mut countdown = first_countdown;
                    for x in (0..width).rev() {
                        if countdown == 0 {
                            for g in 0..G {
                                running[g] = src_g[g * width + x];
                            }
                            countdown = block;
                        } else {
                            let first = countdown == first_countdown && x == width - 1;
                            for g in 0..G {
                                let v = src_g[g * width + x];
                                if first || v > running[g] {
                                    running[g] = v;
                                }
                            }
                        }
                        countdown -= 1;
                        for g in 0..G {
                            suffix[g * width + x] = running[g];
                        }
                    }
                    // prefix[x] = max of row[block_start(x)..=x].
                    let mut running = [0.0f32; G];
                    let mut countdown = block;
                    for x in 0..width {
                        let reset = countdown == block;
                        for g in 0..G {
                            let v = src_g[g * width + x];
                            if reset || v > running[g] {
                                running[g] = v;
                            }
                        }
                        countdown -= 1;
                        if countdown == 0 {
                            countdown = block;
                        }
                        for g in 0..G {
                            prefix[g * width + x] = running[g];
                        }
                    }
                    for g in 0..G {
                        let s = &suffix[g * width..(g + 1) * width];
                        let p = &prefix[g * width..(g + 1) * width];
                        let out_row = &mut band[(y_off + g) * width..(y_off + g + 1) * width];
                        combine(s, p, out_row);
                    }
                    y_off += G;
                } else {
                    let suffix = &mut suffix[..width];
                    let prefix = &mut prefix[..width];
                    let y = y0 + y_off;
                    let row = &src[y * width..(y + 1) * width];
                    let out_row = &mut band[y_off * width..(y_off + 1) * width];
                    let mut running = 0.0f32;
                    let mut countdown = first_countdown;
                    for x in (0..width).rev() {
                        if countdown == 0 {
                            running = row[x];
                            countdown = block;
                        } else if (countdown == first_countdown && x == width - 1)
                            || row[x] > running
                        {
                            running = row[x];
                        }
                        countdown -= 1;
                        suffix[x] = running;
                    }
                    countdown = block;
                    for x in 0..width {
                        if countdown == block || row[x] > running {
                            running = row[x];
                        }
                        countdown -= 1;
                        if countdown == 0 {
                            countdown = block;
                        }
                        prefix[x] = running;
                    }
                    combine(suffix, prefix, out_row);
                    y_off += 1;
                }
            }
        });
    });

    // Vertical pass, fused per band: each band owns out rows [y0, y1) and
    // recomputes the (< 2r+1 rows of) prefix/suffix state it needs from the
    // read-only `horiz` plane, so no full prefix/suffix planes and no separate
    // combine pass are required. Block argument (rotated from the horizontal
    // pass): with block height == window size, the clamped window [y - r,
    // y + r] either coincides with a block or crosses exactly one boundary,
    // where suffix[y - r] (upper part) meets prefix[y + r] (lower part) with
    // no slack. Max is exact, so banding cannot change any output value.
    //
    // Per band: a down-sweep fills a band-local prefix buffer for rows
    // [sweep_lo, sweep_hi); an up-sweep maintains run_up = suffix[y] and
    // immediately emits out[y + r]. Emission rows y = ty - r for ty in
    // [y0, y1) all lie at or below the first block end at-or-below sweep_hi -
    // 1 (the partial top block starts at >= y1 - r), so run_up is a true
    // suffix at every emitted row. Top-edge rows ty < r (and narrow planes,
    // height <= 2r, where suffix[0] == prefix[height - 1] because one block
    // spans the plane) are emitted from the finished prefix buffer.
    let mut out = vec![0.0f32; width * height];
    let last_block_start = (height - 1) / block * block;
    profile_scope!("dilate.vert", {
        crate::parallel::map_row_bands_sized(&mut out, width, VERTICAL_BAND_ROWS, |y0, band| {
            let rows = band.len() / width;
            let y1 = y0 + rows;
            let sweep_hi = (y1 + radius).min(height);
            let sweep_lo = (y0.saturating_sub(radius) / block) * block;
            let ext = sweep_hi - sweep_lo;
            let mut pre = vec![0.0f32; ext * width];
            let mut run_down = vec![0.0f32; width];
            for y in sweep_lo..sweep_hi {
                let row = &horiz[y * width..(y + 1) * width];
                if y % block == 0 {
                    run_down.copy_from_slice(row);
                } else {
                    for (slot, &v) in run_down.iter_mut().zip(row.iter()) {
                        if v > *slot {
                            *slot = v;
                        }
                    }
                }
                let dst = (y - sweep_lo) * width;
                pre[dst..dst + width].copy_from_slice(&run_down);
            }
            let pre_row = |py: usize| -> &[f32] {
                let base = (py - sweep_lo) * width;
                &pre[base..base + width]
            };
            let mut run_up = vec![0.0f32; width];
            for y in (sweep_lo..sweep_hi).rev() {
                let row = &horiz[y * width..(y + 1) * width];
                if (y + 1) % block == 0 || y == sweep_hi - 1 {
                    run_up.copy_from_slice(row);
                } else {
                    for (slot, &v) in run_up.iter_mut().zip(row.iter()) {
                        if v > *slot {
                            *slot = v;
                        }
                    }
                }
                // Emit out[y + r] from suffix[y] (run_up) and prefix[y + r].
                let ty = y + radius;
                if ty < y0 || ty >= y1 || ty < radius {
                    // Rows below [y0, y1) belong to other bands; ty < r rows are
                    // top-edge rows handled after the sweeps.
                    continue;
                }
                let out_row = &mut band[(ty - y0) * width..(ty + 1 - y0) * width];
                if ty + radius < height {
                    let p_row = pre_row(ty + radius);
                    for ((slot, &s), &p) in out_row.iter_mut().zip(run_up.iter()).zip(p_row.iter())
                    {
                        *slot = if s >= p { s } else { p };
                    }
                } else {
                    // Bottom edge (ty + r >= height): the window clamps to
                    // [ty - r, height - 1].
                    if ty - radius >= last_block_start {
                        out_row.copy_from_slice(&run_up);
                    } else {
                        let last_row = pre_row(height - 1);
                        for ((slot, &s), &p) in
                            out_row.iter_mut().zip(run_up.iter()).zip(last_row.iter())
                        {
                            *slot = if s >= p { s } else { p };
                        }
                    }
                }
            }
            // Top-edge rows ty ∈ [y0, min(y1, radius)): the window clamps to
            // [0, ty + r]; a narrow plane (ty + r >= height) reduces to
            // prefix[height - 1].
            for ty in y0..y1.min(radius) {
                let out_row = &mut band[(ty - y0) * width..(ty + 1 - y0) * width];
                if ty + radius < height {
                    out_row.copy_from_slice(pre_row(ty + radius));
                } else {
                    out_row.copy_from_slice(pre_row(height - 1));
                }
            }
        });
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
    let dilated = profile_scope!(
        "paper_bg.dilate",
        dilate_max_f32(lumas, width, height, radius)
    );
    profile_scope!(
        "paper_bg.blur",
        box_blur_f32(&dilated, width, height, radius)
    )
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
            owned_lumas = profile_scope!(
                "classical.lumas",
                img.pixels().map(|p| rgb_luma(p.0)).collect()
            );
            &owned_lumas
        }
    };
    let owned_bg;
    let paper_bg = match precomputed_bg {
        Some(bg) => bg,
        None => {
            owned_bg = profile_scope!(
                "classical.bg_estimate",
                estimate_paper_bg_f32(lumas, w, h, cfg.blur_radius * scale_factor.max(1))
            );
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

    let darkened_plane = profile_scope!("classical.darken", {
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
        darkened_plane
    });

    // Scale-aware unsharp mask on the darkened luminance plane so 2x edges sharpen crisply.
    let fine = profile_scope!(
        "classical.fine_blur",
        box_blur_f32(&darkened_plane, w, h, scale_factor.max(1))
    );

    let mut out = RgbImage::new(w_u32, h_u32);
    let img_raw = img.as_raw();
    profile_scope!("classical.sharpen_out", {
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
    });
    out
}

/// Print-like deterministic classical enhancement at 1x resolution.
pub(crate) fn restore_classical_1x(
    img: &RgbImage,
    cfg: &ClassicalConfig,
    precomputed_lumas: Option<&[f32]>,
    precomputed_bg: Option<&[f32]>,
) -> RgbImage {
    restore_classical_with_scale(img, cfg, 1, precomputed_bg, precomputed_lumas)
}

/// Print-like deterministic classical enhancement at 2x resolution.
/// `precomputed_bg_1x` may carry a radius-`cfg.blur_radius` background plane on
/// the 1x input grid (e.g. reused from despeckle) to skip the background estimate.
pub(crate) fn restore_classical_2x(
    img: &RgbImage,
    cfg: &ClassicalConfig,
    precomputed_lumas_1x: Option<&[f32]>,
    precomputed_bg_1x: Option<&[f32]>,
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
    let owned_bg_1x;
    let bg_1x: &[f32] = match precomputed_bg_1x {
        Some(bg) => {
            debug_assert_eq!(bg.len(), w * h);
            bg
        }
        None => {
            owned_bg_1x = profile_scope!(
                "classical.bg_estimate",
                estimate_paper_bg_f32(lumas_1x, w, h, cfg.blur_radius)
            );
            &owned_bg_1x
        }
    };
    let bg_2x = profile_scope!(
        "classical.bg_upsample",
        upsample_bilinear_f32(bg_1x, w, h, w * 2, h * 2)
    );
    let upscaled = profile_scope!("classical.upscale2x", upscale_rgb_catrom_2x(img));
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
        let out_a = restore_classical_1x(&input, &cfg, None, None);
        let out_b = restore_classical_1x(&input, &cfg, None, None);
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
            None,
        )
        .get_pixel(20, 12)[0];
        let std_v = restore_classical_1x(
            &input,
            &ClassicalConfig::from_preset(ClassicalPreset::Standard),
            None,
            None,
        )
        .get_pixel(20, 12)[0];
        let crisp = restore_classical_1x(
            &input,
            &ClassicalConfig::from_preset(ClassicalPreset::Crisp),
            None,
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
        let out = restore_classical_2x(&input, &cfg, None, None);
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
    fn dilate_max_row_matches_naive_for_edges_and_narrow_rows() {
        for width in [1usize, 2, 3, 5, 9, 37] {
            let row: Vec<f32> = (0..width)
                .map(|i| ((i * 7 + 3) % 11) as f32 / 11.0)
                .collect();
            for radius in [1usize, 2, 3, 4] {
                let mut out = vec![0.0f32; width];
                dilate_max_row(&row, &mut out, radius);
                for (x, &got) in out.iter().enumerate() {
                    let lo = x.saturating_sub(radius);
                    let hi = (x + radius + 1).min(width);
                    let want = row[lo..hi]
                        .iter()
                        .copied()
                        .fold(f32::NEG_INFINITY, f32::max);
                    assert_eq!(got, want, "width={width} radius={radius} x={x}");
                }
            }
        }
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
    fn box_blur_horizontal_f32_handles_edges_narrow_widths_and_degenerate_inputs() {
        // Degenerate inputs return `src` unchanged, matching `box_blur_f32`.
        assert!(box_blur_horizontal_f32(&[], 0, 0, 3).is_empty());
        assert!(box_blur_horizontal_f32(&[], 0, 5, 3).is_empty());
        assert!(box_blur_horizontal_f32(&[], 5, 0, 3).is_empty());
        let one = [0.25f32, 0.5, 0.75];
        assert_eq!(box_blur_horizontal_f32(&one, 1, 3, 0).len(), 3);
        assert_eq!(box_blur_horizontal_f32(&one, 3, 1, 0), one.to_vec());

        for width in [1usize, 2, 3, 5, 37] {
            for height in [1usize, 4, 5] {
                let src: Vec<f32> = (0..(width * height))
                    .map(|i| ((i * 17 + 5) % 31) as f32 / 31.0)
                    .collect();
                let mut radii = vec![0usize, 1, 2, 3];
                radii.extend([width - 1, width, width + 2]);
                for radius in radii {
                    let got = box_blur_horizontal_f32(&src, width, height, radius);
                    if radius == 0 {
                        assert_eq!(
                            got.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                            src.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                            "width={width} height={height} radius=0"
                        );
                        continue;
                    }
                    for y in 0..height {
                        for x in 0..width {
                            let lo = x.saturating_sub(radius);
                            let hi = (x + radius + 1).min(width);
                            let want = src[y * width + lo..y * width + hi].iter().sum::<f32>()
                                / (hi - lo) as f32;
                            let g = got[y * width + x];
                            assert!(
                                (g - want).abs() < 2e-4,
                                "width={width} height={height} radius={radius} at ({x},{y}): got={g}, want={want}"
                            );
                        }
                    }
                }
            }
        }

        // The 4-row ILP body and the scalar tail row must produce identical bits
        // for identical input rows (height 5 = one 4-row group + one tail row).
        let (w, h) = (37usize, 5usize);
        let row: Vec<f32> = (0..w).map(|x| ((x * 11 + 3) % 23) as f32 / 23.0).collect();
        let stacked: Vec<f32> = row.iter().copied().cycle().take(w * h).collect();
        for radius in [1usize, 2, 9, 20] {
            let got = box_blur_horizontal_f32(&stacked, w, h, radius);
            for x in 0..w {
                for y in 1..h {
                    assert_eq!(
                        got[x].to_bits(),
                        got[y * w + x].to_bits(),
                        "ILP row 0 vs row {y} at x={x}, radius={radius}"
                    );
                }
            }
        }
    }

    #[test]
    fn box_blur_horizontal_f32_parallel_matches_sequential_bits_across_bands() {
        // >= 64Ki elements and > 256 rows with a partial final band that mixes
        // 4-row groups and tail rows; radius >= width is also included.
        let (w, h) = (260usize, 261usize);
        assert!(w * h >= 1 << 16 && h > BOX_BLUR_BAND_ROWS);
        let src: Vec<f32> = (0..(w * h))
            .map(|i| ((i * 2654435761usize) % 997) as f32 / 997.0)
            .collect();
        for radius in [1usize, 9, 130, 260, 300] {
            let sequential = box_blur_horizontal_f32(&src, w, h, radius);
            let parallel = {
                let _guard = crate::parallel::RowParallelGuard::enable();
                box_blur_horizontal_f32(&src, w, h, radius)
            };
            assert_eq!(
                sequential.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                parallel.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                "radius={radius}: horizontal band split must stay bit-exact"
            );
        }
    }

    #[test]
    fn box_blur_binary_u8_f32_matches_f32_plane_blur_bits() {
        let (w, h) = (67usize, 29usize);
        let mask: Vec<u8> = (0..(w * h))
            .map(|i| u8::from((i * 2654435761usize) % 7 == 0))
            .collect();
        let src_f32: Vec<f32> = mask.iter().map(|&v| f32::from(v)).collect();
        for radius in [1usize, 2, 3, 8] {
            let want = box_blur_f32(&src_f32, w, h, radius);
            let got = box_blur_binary_u8_f32(&mask, w, h, radius);
            for i in 0..w * h {
                assert_eq!(got[i].to_bits(), want[i].to_bits(), "radius={radius} i={i}");
            }
        }
    }

    #[test]
    fn box_blur_binary_u8_f32_matches_f32_plane_blur_across_bands_and_threads() {
        // > 64Ki elements and > 256 rows so both horizontal bands and the
        // vertical re-seeded bands (256 rows) are exercised.
        let (w, h) = (256usize, 300usize);
        assert!(w * h >= 1 << 16 && h > BOX_BLUR_BAND_ROWS);
        let mask: Vec<u8> = (0..(w * h))
            .map(|i| u8::from((i * 2654435761usize) % 11 == 0))
            .collect();
        let src_f32: Vec<f32> = mask.iter().map(|&v| f32::from(v)).collect();
        for radius in [1usize, 2, 3, 8] {
            let want = box_blur_f32(&src_f32, w, h, radius);
            let got = box_blur_binary_u8_f32(&mask, w, h, radius);
            let (want_par, got_par) = {
                let _guard = crate::parallel::RowParallelGuard::enable();
                (
                    box_blur_f32(&src_f32, w, h, radius),
                    box_blur_binary_u8_f32(&mask, w, h, radius),
                )
            };
            for i in 0..w * h {
                assert_eq!(
                    got[i].to_bits(),
                    want[i].to_bits(),
                    "seq radius={radius} i={i}"
                );
                assert_eq!(
                    got_par[i].to_bits(),
                    want[i].to_bits(),
                    "parallel radius={radius} i={i}"
                );
                assert_eq!(
                    want_par[i].to_bits(),
                    want[i].to_bits(),
                    "parallel f32 reference radius={radius} i={i}"
                );
            }
        }
    }

    #[test]
    fn box_blur_f32_matches_brute_force_for_narrow_widths_and_large_radii() {
        // radius >= width collapses the interior loop; radius == 0 returns src.
        for width in [1usize, 2, 3, 5, 37] {
            let height = 5usize;
            let src: Vec<f32> = (0..(width * height))
                .map(|i| ((i * 19 + 7) % 23) as f32 / 23.0)
                .collect();
            for radius in [0usize, 1, width - 1, width, width + 2] {
                if radius == 0 {
                    assert_eq!(box_blur_f32(&src, width, height, radius), src);
                    continue;
                }
                let got = box_blur_f32(&src, width, height, radius);
                for y in 0..height {
                    for x in 0..width {
                        let mut sum = 0.0f32;
                        let mut count = 0usize;
                        for ky in y.saturating_sub(radius)..=(y + radius).min(height - 1) {
                            for kx in x.saturating_sub(radius)..=(x + radius).min(width - 1) {
                                sum += src[ky * width + kx];
                                count += 1;
                            }
                        }
                        let want = sum / count as f32;
                        assert!(
                            (got[y * width + x] - want).abs() < 2e-4,
                            "width={width} radius={radius} at ({x},{y}): got={}, want={want}",
                            got[y * width + x]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn dilate_binary_u8_matches_f32_max_and_threading() {
        let cases = [
            (1usize, 1usize, 1usize),
            (3, 5, 1),
            (31, 7, 2),
            (64, 9, 9),
            (65, 17, 9),
            (70, 13, 10),
            (129, 257, 10),
        ];
        for (w, h, r) in cases {
            let mask: Vec<u8> = (0..(w * h))
                .map(|i| u8::from((i * 2654435761usize + i / 7) % 5 == 0))
                .collect();
            let src_f32: Vec<f32> = mask.iter().map(|&v| f32::from(v)).collect();
            let want = dilate_max_f32(&src_f32, w, h, r);
            let got = dilate_binary_u8(&mask, w, h, r);
            let parallel = {
                let _guard = crate::parallel::RowParallelGuard::enable();
                dilate_binary_u8(&mask, w, h, r)
            };
            for i in 0..w * h {
                let want_bit = u8::from(want[i] > 0.5);
                assert_eq!(got[i], want_bit, "w={w} h={h} r={r} i={i}");
                assert_eq!(parallel[i], want_bit, "parallel w={w} h={h} r={r} i={i}");
            }
        }
    }

    #[test]
    fn dilate_binary_u8_parallel_gate_and_vertical_bands_are_bit_exact() {
        // All cases clear MIN_PAR_ELEMENTS (65,536 source pixels) so
        // map_row_bands_min takes its parallel branch, and h > 256 crosses
        // several vertical bands.
        let cases = [
            (257usize, 257usize, 9usize),
            (512, 300, 10),
            (320, 300, 3),
            (130, 513, 5),
        ];
        for (w, h, r) in cases {
            assert!(w * h >= 1 << 16, "w={w} h={h} must clear the gate");
            let mask: Vec<u8> = (0..(w * h))
                .map(|i| u8::from((i * 2654435761usize + i / 7) % 5 == 0))
                .collect();
            let src_f32: Vec<f32> = mask.iter().map(|&v| f32::from(v)).collect();
            let want = dilate_max_f32(&src_f32, w, h, r);
            let sequential = dilate_binary_u8(&mask, w, h, r);
            let parallel = {
                let _guard = crate::parallel::RowParallelGuard::enable();
                dilate_binary_u8(&mask, w, h, r)
            };
            assert_eq!(sequential, parallel, "w={w} h={h} r={r}");
            for i in 0..w * h {
                let want_bit = u8::from(want[i] > 0.5);
                assert_eq!(sequential[i], want_bit, "w={w} h={h} r={r} i={i}");
            }
        }
    }

    #[test]
    fn label_components_returns_major_pixels_and_small_components_in_scan_order() {
        let (w, h) = (19usize, 11usize);
        let mut mask = vec![0u8; w * h];
        // Major 6x7 block (area 42 > max_area 6).
        for y in 1..8 {
            for x in 2..8 {
                mask[y * w + x] = 1;
            }
        }
        // Two isolated horizontal small runs and one diagonal-connected small pair.
        for x in 12..15 {
            mask[2 * w + x] = 1;
        }
        mask[5 * w + 15] = 1;
        mask[6 * w + 16] = 1;
        let (major, small) = label_components(&mask, w, h, 6);
        for y in 0..h {
            for x in 0..w {
                let in_major = (1..8).contains(&y) && (2..8).contains(&x);
                assert_eq!(major[y * w + x] != 0, in_major, "at ({x},{y})");
            }
        }
        let pixels: Vec<Vec<usize>> = small.iter().map(|c| c.pixels.clone()).collect();
        assert_eq!(
            pixels,
            vec![
                (12..15).map(|x| 2 * w + x).collect::<Vec<_>>(),
                vec![5 * w + 15, 6 * w + 16],
            ]
        );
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

        let out = despeckle_isolated_paper_specks_with_planes(&img, 9).image;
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
    fn despeckle_returns_unchanged_planes_only_when_image_is_unchanged() {
        // Speck-free page: image is returned unchanged and planes are reusable.
        let mut clean = RgbImage::from_pixel(96, 80, Rgb([244, 244, 240]));
        for y in 20..60 {
            for x in 30..34 {
                clean.put_pixel(x, y, Rgb([50, 50, 50]));
            }
        }
        let result = despeckle_isolated_paper_specks_with_planes(&clean, 9);
        assert_eq!(result.image.as_raw(), clean.as_raw());
        let planes = result
            .unchanged_planes
            .expect("unchanged image must expose reusable planes");
        assert_eq!(planes.lumas.len(), 96 * 80);
        assert_eq!(planes.paper_bg12.len(), 96 * 80);
        // Planes must match the standalone computation bit for bit.
        let lumas: Vec<f32> = clean.pixels().map(|p| rgb_luma(p.0)).collect();
        assert_eq!(planes.lumas, lumas);
        assert_eq!(planes.paper_bg12, estimate_paper_bg_f32(&lumas, 96, 80, 12));

        // Speck present: image changes and planes must not be advertised as reusable.
        let mut speckled = clean.clone();
        speckled.put_pixel(8, 8, Rgb([90, 90, 90]));
        let result = despeckle_isolated_paper_specks_with_planes(&speckled, 9);
        assert!(result.image.get_pixel(8, 8)[0] >= 230);
        assert!(result.unchanged_planes.is_none());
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
        let sequential = despeckle_isolated_paper_specks_with_planes(&img, 9).image;
        let parallel = {
            let _guard = crate::parallel::RowParallelGuard::enable();
            despeckle_isolated_paper_specks_with_planes(&img, 9).image
        };
        assert_eq!(sequential.as_raw(), parallel.as_raw());
        // Sanity: specks are actually despeckled.
        assert!(sequential.get_pixel(8, 8)[0] >= 230);
    }

    /// Rebuilds the per-pixel run id from the stored runs (test-only helper).
    fn pixel_run_ids(labeling: &ComponentLabeling, width: usize, height: usize) -> Vec<u32> {
        let mut gid = vec![0u32; width * height];
        for (i, r) in labeling.runs.iter().enumerate() {
            let row = r.y as usize * width;
            for x in r.x0 as usize..=r.x1 as usize {
                gid[row + x] = i as u32;
            }
        }
        gid
    }

    #[test]
    fn label_components_union_find_matches_reference_bfs() {
        // Reference sequential BFS labeling (the pre-v0.4.0 algorithm), kept
        // here as the oracle for the parallel union-find rewrite.
        fn reference_label(mask: &[u8], width: usize, height: usize) -> Vec<u32> {
            let total = width * height;
            let mut comp = vec![u32::MAX; total];
            let mut next = 0u32;
            let mut queue = Vec::new();
            for start in 0..total {
                if mask[start] == 0 || comp[start] != u32::MAX {
                    continue;
                }
                comp[start] = next;
                queue.clear();
                queue.push(start);
                let mut head = 0;
                while head < queue.len() {
                    let cur = queue[head];
                    head += 1;
                    let cx = cur % width;
                    let cy = cur / width;
                    for ny in cy.saturating_sub(1)..=(cy + 1).min(height - 1) {
                        for nx in cx.saturating_sub(1)..=(cx + 1).min(width - 1) {
                            let n = ny * width + nx;
                            if mask[n] != 0 && comp[n] == u32::MAX {
                                comp[n] = next;
                                queue.push(n);
                            }
                        }
                    }
                }
                next += 1;
            }
            comp
        }

        // Deterministic pseudo-random masks with densities chosen to produce
        // many small components plus a few large ones.
        let cases: Vec<(usize, usize, u64)> = vec![
            (63, 511, 0xDEADBEEF), // 511 rows: exactly one 256-row band + remainder
            (511, 63, 0xC0FFEE),   // wide, crosses columns; single band
            (97, 769, 0x1234),     // 3 full bands + 1-row remainder
            (256, 256, 0xABCDEF),  // band boundary exactly at height edge
            (1, 600, 0x777),       // 1px wide: vertical runs only
            (600, 1, 0x999),       // 1px tall
            (300, 300, 0x5555),    // all-zero bands occur at low density
        ];
        for (wi, (w, h, seed)) in cases.into_iter().enumerate() {
            let mut state = seed;
            let mut next = move || {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state
            };
            let total = w * h;
            for density in [0.02f32, 0.35, 0.75] {
                let mask: Vec<u8> = (0..total)
                    .map(|_| {
                        if (next() % 1000) as f32 / 1000.0 < density {
                            1
                        } else {
                            0
                        }
                    })
                    .collect();
                let reference = reference_label(&mask, w, h);

                for &par in &[false, true] {
                    let _guard = if par {
                        Some(crate::parallel::RowParallelGuard::enable())
                    } else {
                        None
                    };
                    let labeling = label_components_union_find(&mask, w, h);
                    let gid_of_pixel = pixel_run_ids(&labeling, w, h);
                    // Every pixel must report its run, and runs of the same
                    // component must share a root; different components must
                    // not.
                    for idx in 0..total {
                        if mask[idx] == 0 {
                            continue;
                        }
                        let got_root = labeling.root_of_run[gid_of_pixel[idx] as usize];
                        for &nb in &[
                            idx.checked_sub(w + 1),
                            idx.checked_sub(w),
                            idx.checked_sub(w - 1),
                            Some(idx + w - 1).filter(|&v| v < total),
                            Some(idx + w).filter(|&v| v < total),
                            Some(idx + w + 1).filter(|&v| v < total),
                        ]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        {
                            if mask[nb] == 0 {
                                continue;
                            }
                            // Row/column adjacency guard for x-wrapping.
                            let (ax, ay) = (idx % w, idx / w);
                            let (bx, by) = (nb % w, nb / w);
                            if (ax as i64 - bx as i64).abs() > 1
                                || (ay as i64 - by as i64).abs() > 1
                            {
                                continue;
                            }
                            let nb_root = labeling.root_of_run[gid_of_pixel[nb] as usize];
                            assert_eq!(
                                got_root, nb_root,
                                "case {wi} density {density} par={par}: pixels {idx},{nb} must share a component"
                            );
                        }
                    }
                    // Component sizes must match the reference BFS exactly.
                    let mut size_by_comp: std::collections::HashMap<u32, u32> =
                        std::collections::HashMap::new();
                    for idx in 0..total {
                        if mask[idx] == 0 {
                            continue;
                        }
                        *size_by_comp.entry(reference[idx]).or_insert(0) += 1;
                    }
                    let mut size_by_root: std::collections::HashMap<u32, u32> =
                        std::collections::HashMap::new();
                    for idx in 0..total {
                        if mask[idx] == 0 {
                            continue;
                        }
                        let root = labeling.root_of_run[gid_of_pixel[idx] as usize];
                        *size_by_root.entry(root).or_insert(0) += 1;
                    }
                    let mut ref_sizes: Vec<u32> = size_by_comp.values().copied().collect();
                    let mut got_sizes: Vec<u32> = size_by_root.values().copied().collect();
                    ref_sizes.sort_unstable();
                    got_sizes.sort_unstable();
                    assert_eq!(
                        ref_sizes, got_sizes,
                        "case {wi} density {density} par={par}: component size multiset"
                    );
                }
            }
        }
    }

    #[test]
    fn label_components_connects_across_band_boundaries_and_skips_empty_bands() {
        // Height 520 = two 256-row bands + 8-row remainder. A diagonal stroke
        // crosses the 255/256 boundary, and an all-zero band sits between two
        // otherwise-connectable components.
        let (w, h) = (40usize, 520usize);
        let mut mask = vec![0u8; w * h];
        // Diagonal across the band boundary at rows 255..257.
        for d in 0..6 {
            mask[(253 + d) * w + 10 + d] = 1;
        }
        // Two stacks separated by an all-zero band (rows 300..=500 are zero):
        // they must remain distinct components.
        for y in 260..300 {
            mask[y * w + 5] = 1;
        }
        for y in 501..510 {
            mask[y * w + 5] = 1;
        }
        for &par in &[false, true] {
            let _guard = if par {
                Some(crate::parallel::RowParallelGuard::enable())
            } else {
                None
            };
            let labeling = label_components_union_find(&mask, w, h);
            let gid_of_pixel = pixel_run_ids(&labeling, w, h);
            let root = |idx: usize| labeling.root_of_run[gid_of_pixel[idx] as usize];
            // Diagonal is one component.
            for d in 1..6 {
                assert_eq!(
                    root((253 + d) * w + 10 + d),
                    root(253 * w + 10),
                    "par={par}: diagonal must stay connected across bands"
                );
            }
            // Zero-band separated stacks are distinct.
            assert_ne!(
                root(299 * w + 5),
                root(501 * w + 5),
                "par={par}: all-zero band must separate components"
            );
        }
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
        let out = despeckle_isolated_paper_specks_with_planes(&img, 0).image;
        assert_eq!(out.get_pixel(15, 15).0, [80, 80, 80]);
    }

    #[test]
    fn classical_handles_tiny_images_without_panicking() {
        let cfg = ClassicalConfig::default();
        for (w, h) in [(1, 1), (4, 3)] {
            let tiny = RgbImage::from_pixel(w, h, Rgb([200, 200, 200]));
            assert_eq!(
                restore_classical_1x(&tiny, &cfg, None, None).dimensions(),
                (w, h)
            );
            assert_eq!(
                restore_classical_2x(&tiny, &cfg, None, None).dimensions(),
                (w * 2, h * 2)
            );
        }
    }

    #[test]
    fn dilate_max_f32_matches_brute_force_on_boundary_shapes() {
        // Shapes around the VHG block boundaries (block = 2r+1), the parallel
        // band boundaries (64 / 256 rows) and degenerate planes.
        let cases = [
            (26usize, 29usize, 6usize), // 3 blocks, partial last
            (26, 27, 6),                // exact 2 blocks + 1
            (26, 13, 6),                // height == block
            (26, 5, 6),                 // height < block
            (26, 1, 6),                 // single row
            (26, 26, 6),                // exactly 2 blocks
            (13, 26, 6),                // width == block, tall
            (1, 40, 3),                 // single column
            (40, 100, 1),               // block = 3
            (40, 100, 19),              // block = 39 < height
            // Small-radius direct path (r <= 3) around band boundaries.
            (40, 255, 1),
            (40, 256, 1),
            (40, 257, 2),
            (40, 511, 2),
            (40, 512, 3),
            (40, 513, 3),
            (3, 9, 3),     // height == 2r + 1
            (9, 3, 3),     // width == 2r + 1
            (1, 1, 3),     // single pixel
            (63, 300, 5),  // below BAND_ROWS width
            (64, 300, 5),  // at BAND_ROWS width
            (65, 300, 5),  // above BAND_ROWS width
            (33, 255, 4),  // below VERTICAL_BAND_ROWS
            (33, 256, 4),  // at VERTICAL_BAND_ROWS
            (33, 257, 4),  // above VERTICAL_BAND_ROWS
            (33, 512, 28), // two full vertical bands
        ];
        for (w, h, r) in cases {
            let src: Vec<f32> = (0..(w * h))
                .map(|i| ((i * 2654435761) % 1000) as f32 / 1000.0)
                .collect();
            let got = dilate_max_f32(&src, w, h, r);
            let parallel = {
                let _guard = crate::parallel::RowParallelGuard::enable();
                dilate_max_f32(&src, w, h, r)
            };
            assert_eq!(
                got, parallel,
                "w={w} h={h} r={r}: parallel must match sequential"
            );
            for y in 0..h {
                for x in 0..w {
                    let mut m = 0.0f32;
                    for ky in y.saturating_sub(r)..=(y + r).min(h - 1) {
                        for kx in x.saturating_sub(r)..=(x + r).min(w - 1) {
                            m = m.max(src[ky * w + kx]);
                        }
                    }
                    assert!(
                        got[y * w + x] == m,
                        "w={w} h={h} r={r}: mismatch at ({x}, {y}): want {m} got {}",
                        got[y * w + x]
                    );
                }
            }
        }
    }
}
