//! Shared bilinear interpolation helpers for `f32` single-channel planes.

/// Samples one pixel of `plane` at destination coordinates using bilinear interpolation.
#[inline]
pub(crate) fn sample_bilinear(
    plane: &[f32],
    src_w: usize,
    src_h: usize,
    dst_x: usize,
    dst_y: usize,
    dst_w: usize,
    dst_h: usize,
) -> f32 {
    if src_w == dst_w && src_h == dst_h {
        return plane[dst_y * src_w + dst_x];
    }
    let fx =
        ((dst_x as f32 + 0.5) * (src_w as f32 / dst_w as f32) - 0.5).clamp(0.0, (src_w - 1) as f32);
    let fy =
        ((dst_y as f32 + 0.5) * (src_h as f32 / dst_h as f32) - 0.5).clamp(0.0, (src_h - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(src_w - 1);
    let y1 = (y0 + 1).min(src_h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let v00 = plane[y0 * src_w + x0];
    let v10 = plane[y0 * src_w + x1];
    let v01 = plane[y1 * src_w + x0];
    let v11 = plane[y1 * src_w + x1];
    let top = v00 + (v10 - v00) * tx;
    let bot = v01 + (v11 - v01) * tx;
    top + (bot - top) * ty
}

/// Bilinearly resamples a whole `f32` plane to `dst_w` x `dst_h`.
pub(crate) fn upsample_bilinear_f32(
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
    for y in 0..dst_h {
        for x in 0..dst_w {
            out[y * dst_w + x] = sample_bilinear(src, src_w, src_h, x, y, dst_w, dst_h);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_bilinear_identity_and_upsample_corners_match() {
        let plane = [0.0f32, 0.25, 0.5, 0.75];
        for y in 0..2 {
            for x in 0..2 {
                assert_eq!(sample_bilinear(&plane, 2, 2, x, y, 2, 2), plane[y * 2 + x]);
            }
        }
        let up = upsample_bilinear_f32(&plane, 2, 2, 4, 4);
        assert_eq!(up.len(), 16);
        assert_eq!(up[0], 0.0);
        assert_eq!(up[15], 0.75);
        assert!(up.iter().all(|v| (0.0..=0.75).contains(v)));
        assert!(upsample_bilinear_f32(&plane, 2, 2, 0, 4).is_empty());
    }
}
