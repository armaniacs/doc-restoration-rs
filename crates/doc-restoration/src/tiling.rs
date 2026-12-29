use std::collections::BTreeSet;

use image::RgbImage;

use crate::error::RestorationError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TileCorner {
    pub y: usize,
    pub x: usize,
}

fn starts(length: usize, tile: usize, stride: usize) -> Vec<usize> {
    if length <= tile {
        return vec![0];
    }
    let mut out = Vec::new();
    let mut pos = 0;
    while pos <= length - tile {
        out.push(pos);
        pos += stride;
    }
    if out.last().copied() != Some(length - tile) {
        out.push(length - tile);
    }
    out
}

pub(crate) fn validate_tiling(tile: usize, overlap: usize) -> Result<(), RestorationError> {
    match crate::types::validate_tile_overlap(tile, overlap) {
        Ok(()) => Ok(()),
        Err(crate::types::TilingError::TileTooSmall { tile_size }) => {
            Err(RestorationError::InvalidInput(format!(
                "tile size must be at least 8 pixels, got {tile_size}"
            )))
        }
        Err(crate::types::TilingError::OverlapTooLarge { tile_size, overlap }) => {
            Err(RestorationError::InvalidInput(format!(
                "overlap ({overlap}) must be < tile / 2 ({})",
                tile_size / 2
            )))
        }
    }
}

pub(crate) fn plan_tiles(
    height: usize,
    width: usize,
    tile: usize,
    overlap: usize,
) -> Result<Vec<TileCorner>, RestorationError> {
    validate_tiling(tile, overlap)?;
    if height == 0 || width == 0 {
        return Err(RestorationError::InvalidInput("empty image".to_string()));
    }
    let ph = height.max(tile);
    let pw = width.max(tile);
    let stride = tile - overlap;
    let ys = starts(ph, tile, stride);
    let xs = starts(pw, tile, stride);
    let mut corners = Vec::with_capacity(ys.len() * xs.len());
    for &y in &ys {
        for &x in &xs {
            corners.push(TileCorner { y, x });
        }
    }
    Ok(corners)
}

fn reflect_index(idx: usize, len: usize) -> usize {
    if idx < len {
        return idx;
    }
    if len <= 1 {
        return 0;
    }
    let period = 2 * (len - 1);
    let r = idx % period;
    if r < len {
        r
    } else {
        period - r
    }
}

/// Splits an RGB image into NCHW `f32` tiles in `0.0..=1.0`, reflect-padding smaller images.
pub(crate) fn split_rgb_tiles(
    img: &RgbImage,
    tile: usize,
    overlap: usize,
) -> Result<(Vec<Vec<f32>>, Vec<TileCorner>), RestorationError> {
    let (w_u32, h_u32) = img.dimensions();
    let (w, h) = (w_u32 as usize, h_u32 as usize);
    let corners = plan_tiles(h, w, tile, overlap)?;
    let area = tile * tile;
    let raw = img.as_raw();
    // Tiles write independent buffers, so the split parallelizes with
    // bit-identical results. It runs strictly between inference batches (see
    // `run_tiled`), so this cannot oversubscribe the model runtime's threads.
    const MIN_PAR_TILES: usize = 8;
    let tiles = crate::parallel::map_items(&corners, MIN_PAR_TILES, |c| {
        let mut buf = vec![0.0f32; 3 * area];
        // Reflect maps for the tile's rows/columns, computed once per
        // coordinate instead of once per pixel (removes `%` and bounds checks
        // from the inner loops).
        let rows: Vec<usize> = (0..tile).map(|ty| reflect_index(c.y + ty, h)).collect();
        let cols: Vec<usize> = (0..tile).map(|tx| reflect_index(c.x + tx, w)).collect();
        for (ty, &sy) in rows.iter().enumerate() {
            let src_row = sy * w;
            for (tx, &sx) in cols.iter().enumerate() {
                let p = (src_row + sx) * 3;
                let off = ty * tile + tx;
                buf[off] = f32::from(raw[p]) / 255.0;
                buf[area + off] = f32::from(raw[p + 1]) / 255.0;
                buf[2 * area + off] = f32::from(raw[p + 2]) / 255.0;
            }
        }
        buf
    });
    Ok((tiles, corners))
}

fn ramp(length: usize, overlap: usize, first: bool, last: bool) -> Vec<f64> {
    let mut w = vec![1.0f64; length];
    if overlap > 0 {
        for i in 0..overlap {
            let up = (i as f64 + 1.0) / (overlap as f64 + 1.0);
            if !first {
                w[i] = up;
            }
            if !last {
                w[length - 1 - i] = up;
            }
        }
    }
    w
}

/// Blends NCHW `f32` tiles back into an RGB image at `scale` (1 or 2) with linear ramps.
pub(crate) fn merge_rgb_tiles(
    tiles: &[Vec<f32>],
    corners: &[TileCorner],
    out_height: usize,
    out_width: usize,
    out_tile: usize,
    out_overlap: usize,
    scale: usize,
) -> Result<RgbImage, RestorationError> {
    if tiles.len() != corners.len() || corners.is_empty() {
        return Err(RestorationError::InferenceError(
            "tile batch does not match tile plan".to_string(),
        ));
    }
    let area = out_tile * out_tile;
    let ph = out_height.max(out_tile);
    let pw = out_width.max(out_tile);
    let mut acc = vec![0.0f64; ph * pw * 3];
    let mut weights = vec![0.0f64; ph * pw];

    let ys: BTreeSet<usize> = corners.iter().map(|c| c.y).collect();
    let xs: BTreeSet<usize> = corners.iter().map(|c| c.x).collect();
    let y_first = *ys.first().unwrap();
    let y_last = *ys.last().unwrap();
    let x_first = *xs.first().unwrap();
    let x_last = *xs.last().unwrap();

    for (tile, c) in tiles.iter().zip(corners.iter()) {
        if tile.len() != 3 * area {
            return Err(RestorationError::InferenceError(format!(
                "expected tile length {}, got {}",
                3 * area,
                tile.len()
            )));
        }
        if tile.iter().any(|v| !v.is_finite()) {
            return Err(RestorationError::InferenceError(
                "model output contains non-finite values".to_string(),
            ));
        }
        let wy = ramp(out_tile, out_overlap, c.y == y_first, c.y == y_last);
        let wx = ramp(out_tile, out_overlap, c.x == x_first, c.x == x_last);
        let oy = c.y * scale;
        let ox = c.x * scale;
        for (ty, &wy_v) in wy.iter().enumerate().take(out_tile) {
            let py = oy + ty;
            if py >= ph {
                continue;
            }
            for (tx, &wx_v) in wx.iter().enumerate().take(out_tile) {
                let px = ox + tx;
                if px >= pw {
                    continue;
                }
                let w2 = wy_v * wx_v;
                let dst = py * pw + px;
                let off = ty * out_tile + tx;
                acc[dst * 3] += f64::from(tile[off]) * w2;
                acc[dst * 3 + 1] += f64::from(tile[area + off]) * w2;
                acc[dst * 3 + 2] += f64::from(tile[2 * area + off]) * w2;
                weights[dst] += w2;
            }
        }
    }

    let mut out = RgbImage::new(out_width as u32, out_height as u32);
    // Point-wise per output pixel: banding cannot change any result. The f64
    // accumulation above stays sequential because tile order defines its
    // summation order (determinism / release-output compatibility).
    let out_raw: &mut [u8] = &mut out;
    crate::parallel::map_row_bands(out_raw, out_width * 3, |y0, band| {
        for (i, slot) in band.chunks_exact_mut(3).enumerate() {
            let y = y0 + i / out_width;
            let x = i % out_width;
            let idx = y * pw + x;
            let w = weights[idx].max(1e-12);
            let r = (acc[idx * 3] / w).clamp(0.0, 1.0);
            let g = (acc[idx * 3 + 1] / w).clamp(0.0, 1.0);
            let b = (acc[idx * 3 + 2] / w).clamp(0.0, 1.0);
            slot[0] = (r * 255.0).round() as u8;
            slot[1] = (g * 255.0).round() as u8;
            slot[2] = (b * 255.0).round() as u8;
        }
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn pattern_image(w: u32, h: u32) -> RgbImage {
        let mut img = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.put_pixel(
                    x,
                    y,
                    Rgb([
                        ((x * 7 + y * 3) % 256) as u8,
                        ((x * 5 + y * 11) % 256) as u8,
                        ((x * 13 + y * 2) % 256) as u8,
                    ]),
                );
            }
        }
        img
    }

    #[test]
    fn validate_tiling_checks_bounds() {
        assert!(validate_tiling(8, 0).is_ok());
        assert!(validate_tiling(16, 4).is_ok());
        assert!(validate_tiling(7, 0).is_err());
        assert!(validate_tiling(16, 8).is_err());
    }

    #[test]
    fn small_image_reflect_pads_and_round_trips_1x() {
        let img = pattern_image(11, 9);
        let (tiles, corners) = split_rgb_tiles(&img, 16, 4).unwrap();
        assert_eq!(corners.len(), 1);
        let merged = merge_rgb_tiles(&tiles, &corners, 9, 11, 16, 4, 1).unwrap();
        assert_eq!(merged.as_raw(), img.as_raw());
    }

    #[test]
    fn odd_size_image_round_trips_1x_and_merges_2x() {
        let img = pattern_image(45, 37);
        let (tiles, corners) = split_rgb_tiles(&img, 16, 4).unwrap();
        let merged = merge_rgb_tiles(&tiles, &corners, 37, 45, 16, 4, 1).unwrap();
        assert_eq!(merged.dimensions(), (45, 37));
        let max_err = img
            .as_raw()
            .iter()
            .zip(merged.as_raw())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(max_err <= 1, "max_err={max_err}");

        // Nearest-neighbor 2x tiles to verify 2x coordinate mapping.
        let tiles_2x: Vec<Vec<f32>> = tiles
            .iter()
            .map(|t| {
                let mut out = vec![0.0f32; 3 * 32 * 32];
                for c in 0..3 {
                    for y in 0..16 {
                        for x in 0..16 {
                            let v = t[c * 256 + y * 16 + x];
                            for dy in 0..2 {
                                for dx in 0..2 {
                                    out[c * 1024 + (y * 2 + dy) * 32 + (x * 2 + dx)] = v;
                                }
                            }
                        }
                    }
                }
                out
            })
            .collect();
        let merged_2x = merge_rgb_tiles(&tiles_2x, &corners, 74, 90, 32, 8, 2).unwrap();
        assert_eq!(merged_2x.dimensions(), (90, 74));
    }

    #[test]
    fn merge_rejects_non_finite_values() {
        let corner = [TileCorner { y: 0, x: 0 }];
        let mut tile = vec![0.5f32; 3 * 8 * 8];
        tile[10] = f32::NAN;
        let err = merge_rgb_tiles(&[tile], &corner, 8, 8, 8, 0, 1).unwrap_err();
        assert!(matches!(err, RestorationError::InferenceError(_)));
    }

    #[test]
    fn tiling_parallel_matches_sequential() {
        // 12 tiles (>= 8 threshold) and a 30000-pixel output (>= 64Ki elements
        // over 3 channels) so both split and merge parallel paths engage.
        let img = pattern_image(200, 150);
        let sequential = {
            let (tiles, corners) = split_rgb_tiles(&img, 64, 16).unwrap();
            let merged = merge_rgb_tiles(&tiles, &corners, 150, 200, 64, 16, 1).unwrap();
            (tiles, corners, merged)
        };
        let parallel = {
            let _guard = crate::parallel::RowParallelGuard::enable();
            let (tiles, corners) = split_rgb_tiles(&img, 64, 16).unwrap();
            let merged = merge_rgb_tiles(&tiles, &corners, 150, 200, 64, 16, 1).unwrap();
            (tiles, corners, merged)
        };
        assert_eq!(sequential.0, parallel.0, "tile bytes must be identical");
        assert_eq!(sequential.1, parallel.1, "tile plan must be identical");
        assert_eq!(
            sequential.2.as_raw(),
            parallel.2.as_raw(),
            "merged output must be bit-identical"
        );
    }
}
