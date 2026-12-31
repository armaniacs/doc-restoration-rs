//! Shared bilinear interpolation helpers for `f32` single-channel planes.

/// Precomputed separable bilinear coefficients for a fixed `(src -> dst)` geometry.
///
/// Building the map once turns per-pixel sampling into four loads and three
/// lerps instead of recomputing floor/clamp/scale per pixel.
pub(crate) struct BilinearMap {
    x0: Vec<u32>,
    x1: Vec<u32>,
    tx: Vec<f32>,
    y0: Vec<u32>,
    y1: Vec<u32>,
    ty: Vec<f32>,
    dst_w: usize,
    dst_h: usize,
}

impl BilinearMap {
    /// Precomputes coefficients for resampling a `src_w` x `src_h` plane to
    /// `dst_w` x `dst_h`. Both source dimensions must be non-zero.
    pub(crate) fn new(src_w: usize, src_h: usize, dst_w: usize, dst_h: usize) -> Self {
        assert!(src_w > 0 && src_h > 0, "source plane must be non-empty");
        assert!(dst_w > 0 && dst_h > 0, "destination must be non-empty");
        let mut x0 = Vec::with_capacity(dst_w);
        let mut x1 = Vec::with_capacity(dst_w);
        let mut tx = Vec::with_capacity(dst_w);
        for dx in 0..dst_w {
            let fx = ((dx as f32 + 0.5) * (src_w as f32 / dst_w as f32) - 0.5)
                .clamp(0.0, (src_w - 1) as f32);
            let base = fx.floor() as usize;
            x0.push(base as u32);
            x1.push((base + 1).min(src_w - 1) as u32);
            tx.push(fx - base as f32);
        }
        let mut y0 = Vec::with_capacity(dst_h);
        let mut y1 = Vec::with_capacity(dst_h);
        let mut ty = Vec::with_capacity(dst_h);
        for dy in 0..dst_h {
            let fy = ((dy as f32 + 0.5) * (src_h as f32 / dst_h as f32) - 0.5)
                .clamp(0.0, (src_h - 1) as f32);
            let base = fy.floor() as usize;
            y0.push(base as u32);
            y1.push((base + 1).min(src_h - 1) as u32);
            ty.push(fy - base as f32);
        }
        Self {
            x0,
            x1,
            tx,
            y0,
            y1,
            ty,
            dst_w,
            dst_h,
        }
    }

    /// Samples `plane` at destination coordinates `(dst_x, dst_y)`.
    #[inline]
    pub(crate) fn sample(&self, plane: &[f32], src_w: usize, dst_x: usize, dst_y: usize) -> f32 {
        let x0 = self.x0[dst_x] as usize;
        let x1 = self.x1[dst_x] as usize;
        let y0 = self.y0[dst_y] as usize;
        let y1 = self.y1[dst_y] as usize;
        let tx = self.tx[dst_x];
        let ty = self.ty[dst_y];
        let v00 = plane[y0 * src_w + x0];
        let v10 = plane[y0 * src_w + x1];
        let v01 = plane[y1 * src_w + x0];
        let v11 = plane[y1 * src_w + x1];
        let top = v00 + (v10 - v00) * tx;
        let bot = v01 + (v11 - v01) * tx;
        top + (bot - top) * ty
    }

    /// Samples two planes at the same destination coordinates, sharing the
    /// coefficient loads (callers that blend two analysis planes per pixel).
    #[inline]
    pub(crate) fn sample2(
        &self,
        plane_a: &[f32],
        plane_b: &[f32],
        src_w: usize,
        dst_x: usize,
        dst_y: usize,
    ) -> (f32, f32) {
        let x0 = self.x0[dst_x] as usize;
        let x1 = self.x1[dst_x] as usize;
        let y0 = self.y0[dst_y] as usize;
        let y1 = self.y1[dst_y] as usize;
        let tx = self.tx[dst_x];
        let ty = self.ty[dst_y];
        let a00 = plane_a[y0 * src_w + x0];
        let a10 = plane_a[y0 * src_w + x1];
        let a01 = plane_a[y1 * src_w + x0];
        let a11 = plane_a[y1 * src_w + x1];
        let atop = a00 + (a10 - a00) * tx;
        let abot = a01 + (a11 - a01) * tx;
        let b00 = plane_b[y0 * src_w + x0];
        let b10 = plane_b[y0 * src_w + x1];
        let b01 = plane_b[y1 * src_w + x0];
        let b11 = plane_b[y1 * src_w + x1];
        let btop = b00 + (b10 - b00) * tx;
        let bbot = b01 + (b11 - b01) * tx;
        (atop + (abot - atop) * ty, btop + (bbot - btop) * ty)
    }

    /// Resamples a whole `plane` (length `src_w * src_h`) to the map's destination size.
    pub(crate) fn resample(&self, plane: &[f32], src_w: usize, src_h: usize) -> Vec<f32> {
        debug_assert_eq!(
            plane.len(),
            src_w * src_h,
            "plane length must match src dimensions"
        );
        if self.dst_w == src_w && self.dst_h == src_h {
            return plane.to_vec();
        }
        let mut out = vec![0.0f32; self.dst_w * self.dst_h];
        // Point-wise per destination pixel: banding cannot change any result.
        crate::parallel::map_row_bands(&mut out, self.dst_w, |y0, band| {
            let rows = band.len() / self.dst_w;
            for y in y0..y0 + rows {
                let sy0 = self.y0[y] as usize;
                let sy1 = self.y1[y] as usize;
                let ty = self.ty[y];
                let row0 = sy0 * src_w;
                let row1 = sy1 * src_w;
                let out_row = &mut band[(y - y0) * self.dst_w..(y - y0 + 1) * self.dst_w];
                for (x, slot) in out_row.iter_mut().enumerate() {
                    let x0 = self.x0[x] as usize;
                    let x1 = self.x1[x] as usize;
                    let tx = self.tx[x];
                    let v00 = plane[row0 + x0];
                    let v10 = plane[row0 + x1];
                    let v01 = plane[row1 + x0];
                    let v11 = plane[row1 + x1];
                    let top = v00 + (v10 - v00) * tx;
                    let bot = v01 + (v11 - v01) * tx;
                    *slot = top + (bot - top) * ty;
                }
            }
        });
        out
    }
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
    BilinearMap::new(src_w, src_h, dst_w, dst_h).resample(src, src_w, src_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_map_sample_matches_direct_plane_bits() {
        let w = 7usize;
        let h = 5usize;
        let plane_a: Vec<f32> = (0..w * h)
            .map(|i| match i % 5 {
                0 => -0.0,
                1 => 0.0,
                2 => f32::from_bits(1), // smallest subnormal
                3 => (i as f32) * 0.125 - 1.5,
                _ => 1.0 - (i as f32) * 0.03125,
            })
            .collect();
        let plane_b: Vec<f32> = plane_a.iter().map(|v| v * 0.5 + 0.25).collect();
        let map = BilinearMap::new(w, h, w, h);
        // Sampling a fixed identity map preserves every finite value; the only
        // representational difference is that `-0.0 + 0.0` becomes `+0.0`,
        // which compares equal and maps to the same u8 in the pipelines.
        let same_value = |a: f32, b: f32| a == b || (a == 0.0 && b == 0.0);
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                let got = map.sample(&plane_a, w, x, y);
                assert!(same_value(got, plane_a[idx]));
                if plane_a[idx] != 0.0 {
                    assert_eq!(got.to_bits(), plane_a[idx].to_bits());
                }
                let (a, b) = map.sample2(&plane_a, &plane_b, w, x, y);
                assert!(same_value(a, plane_a[idx]));
                assert!(same_value(b, plane_b[idx]));
                if plane_a[idx] != 0.0 {
                    assert_eq!(a.to_bits(), plane_a[idx].to_bits());
                }
                if plane_b[idx] != 0.0 {
                    assert_eq!(b.to_bits(), plane_b[idx].to_bits());
                }
            }
        }
    }

    #[test]
    fn bilinear_identity_and_upsample_corners_match() {
        let plane = [0.0f32, 0.25, 0.5, 0.75];
        let map = BilinearMap::new(2, 2, 2, 2);
        for y in 0..2 {
            for x in 0..2 {
                assert_eq!(map.sample(&plane, 2, x, y), plane[y * 2 + x]);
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
