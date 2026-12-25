//! Shared GUI test/smoke fixtures.

use std::path::Path;

use doc_restoration_cli::{write_pdf_from_pages, PageGeometry};
use image::{Rgb, RgbImage};

pub fn make_synthetic_exam_page(w: u32, h: u32, seed: u32) -> RgbImage {
    let mut img = RgbImage::from_pixel(w, h, Rgb([242, 240, 235]));
    let row_end = (h * 6) / 10;
    let y_start = 24 + (seed % 3) * 6;
    for y in (y_start..row_end).step_by(18) {
        for x in (20..w.saturating_sub(20)).step_by(10) {
            for dy in 0..10 {
                if y + dy < h {
                    img.put_pixel(x, y + dy, Rgb([45, 45, 45]));
                    if x + 1 < w {
                        img.put_pixel(x + 1, y + dy, Rgb([60, 60, 60]));
                    }
                }
            }
            if y + 4 < h && x + 6 < w {
                for dx in 0..6 {
                    img.put_pixel(x + dx, y + 4, Rgb([55, 55, 55]));
                }
            }
        }
    }
    let box_top = (h * 65) / 100;
    let box_bottom = (h * 88) / 100;
    let box_left = w / 5;
    let box_right = (w * 4) / 5;
    for y in box_top..box_bottom {
        for x in box_left..box_right {
            let shade = (140 + ((x + y + seed * 17) % 45)) as u8;
            img.put_pixel(x, y, Rgb([shade, shade.saturating_add(5), 210]));
        }
    }
    img
}

pub fn write_synthetic_pdf(path: &Path, pages: usize, w: u32, h: u32) -> Result<(), String> {
    let geom = PageGeometry {
        width_pt: 595.28,
        height_pt: 841.89,
        rotation_deg: 0,
    };
    let rendered: Vec<_> = (0..pages)
        .map(|i| (make_synthetic_exam_page(w, h, i as u32), geom))
        .collect();
    write_pdf_from_pages(&rendered, path, 90).map_err(|e| format!("failed to write PDF: {e}"))
}
