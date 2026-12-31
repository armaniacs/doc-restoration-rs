use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use doc_restoration::{MaskStats, Restorer, RestorerConfig};
use image::codecs::jpeg::JpegEncoder;
use image::{ColorType, DynamicImage, GrayImage, ImageFormat, Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::error::AppError;
use crate::options::{
    detect_input_format, detect_output_format, parse_page_range, InputFormat, MethodChoice,
    OutputFormat, ProgressEvent, RestoreOptions,
};
use crate::pdf::{write_pdf_from_pages, DocumentInfo, PageGeometry, PageInfo, PdfSession};

/// Output of restoring one page for interactive preview (used by PBI-36 GUI).
#[derive(Debug, Clone)]
pub struct PagePreview {
    pub image: DynamicImage,
    pub mask: Option<GrayImage>,
    pub elapsed_ms: u64,
    pub mask_stats: Option<MaskStats>,
    pub fallback_triggered: bool,
    pub fallback_reason: Option<String>,
}

/// Summary returned after `restore_file` completes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreSummary {
    pub input_format: InputFormat,
    pub output_format: OutputFormat,
    pub output_path: PathBuf,
    pub processed_pages: usize,
    pub fallback_pages: Vec<usize>,
    pub elapsed_ms: u64,
}

/// Summary returned after `compare_file` completes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareSummary {
    pub output_dir: PathBuf,
    pub pages: usize,
    pub method_labels: Vec<String>,
    pub written_files: Vec<PathBuf>,
    pub elapsed_ms: u64,
}

/// An opened PDF/JPEG/PNG/WebP input that can be inspected and read page by page
/// without re-parsing the underlying document for every page.
pub enum InputDocument {
    Pdf(Box<PdfSession>),
    Image {
        path: PathBuf,
        format: InputFormat,
        estimated_bytes: usize,
    },
}

impl InputDocument {
    /// Opens an input file once, validating format and (for PDFs) parsing the document.
    pub fn open(path: &Path) -> Result<Self, AppError> {
        let format = detect_input_format(path)?;
        match format {
            InputFormat::Pdf => Ok(Self::Pdf(Box::new(PdfSession::open(path)?))),
            InputFormat::Png | InputFormat::Jpeg | InputFormat::WebP => {
                if !path.is_file() {
                    return Err(AppError::InvalidInput(format!(
                        "file not found: {}",
                        path.display()
                    )));
                }
                let estimated_bytes = fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
                Ok(Self::Image {
                    path: path.to_path_buf(),
                    format,
                    estimated_bytes,
                })
            }
        }
    }

    /// Approximate retained size in bytes for cache budgeting.
    pub fn estimated_bytes(&self) -> usize {
        match self {
            Self::Pdf(session) => session.estimated_bytes(),
            Self::Image {
                estimated_bytes, ..
            } => *estimated_bytes,
        }
    }

    /// Returns document/page metadata using the opened session.
    pub fn info(&self) -> Result<DocumentInfo, AppError> {
        match self {
            Self::Pdf(session) => session.info(),
            Self::Image { path, format, .. } => {
                let (w, h) = image::image_dimensions(path)
                    .map_err(|e| AppError::InvalidInput(format!("failed to read image: {e}")))?;
                Ok(DocumentInfo {
                    format: *format,
                    page_count: 1,
                    pages: vec![PageInfo {
                        page_number: 1,
                        width_pt: w as f32,
                        height_pt: h as f32,
                        rotation_deg: 0,
                        single_scan_image: true,
                        embedded_image_size: Some((w, h)),
                        estimated_dpi: None,
                    }],
                })
            }
        }
    }

    /// Loads one 1-based page as RGB `DynamicImage` plus physical geometry.
    pub fn load_page(
        &self,
        page_number: usize,
        dpi: f32,
        max_input_pixels: u64,
    ) -> Result<(DynamicImage, PageGeometry), AppError> {
        match self {
            Self::Pdf(session) => session.load_page(page_number, dpi, max_input_pixels),
            Self::Image { path, .. } => {
                if page_number != 1 {
                    return Err(AppError::InvalidInput(format!(
                        "image input only has page 1, requested {page_number}"
                    )));
                }
                let (w, h) = image::image_dimensions(path)
                    .map_err(|e| AppError::InvalidInput(format!("failed to read image: {e}")))?;
                let pixels = u64::from(w) * u64::from(h);
                if pixels > max_input_pixels {
                    return Err(doc_restoration::RestorationError::ImageTooLarge {
                        width: w,
                        height: h,
                        pixels,
                        max_pixels: max_input_pixels,
                    }
                    .into());
                }
                let img = image::open(path)
                    .map_err(|e| AppError::InvalidInput(format!("failed to decode image: {e}")))?;
                let geom = PageGeometry {
                    width_pt: w as f32,
                    height_pt: h as f32,
                    rotation_deg: 0,
                };
                Ok((img, geom))
            }
        }
    }
}

/// Inspects a PDF, JPEG, PNG, or WebP input file.
pub fn inspect_input(path: &Path) -> Result<DocumentInfo, AppError> {
    InputDocument::open(path)?.info()
}

/// Loads one 1-based page from PDF, JPEG, PNG, or WebP as RGB `DynamicImage` plus geometry.
pub fn load_page(
    path: &Path,
    page_number: usize,
    dpi: f32,
    max_input_pixels: u64,
) -> Result<(DynamicImage, PageGeometry), AppError> {
    InputDocument::open(path)?.load_page(page_number, dpi, max_input_pixels)
}

/// Restores an in-memory page image for live GUI preview, optionally returning the text mask.
pub fn preview_page(
    restorer: &Restorer,
    img: &DynamicImage,
    opts: &RestoreOptions,
    include_mask: bool,
) -> Result<PagePreview, AppError> {
    let req = opts.to_restore_request()?;
    let res = restorer.restore_image(img, &req)?;
    let mask = if include_mask { res.used_mask } else { None };
    Ok(PagePreview {
        image: res.image,
        mask,
        elapsed_ms: res.elapsed.as_millis() as u64,
        mask_stats: res.mask_stats,
        fallback_triggered: res.fallback_triggered,
        fallback_reason: res.fallback_reason,
    })
}

/// Restores a PDF, JPEG, PNG, or WebP file atomically with progress reporting and cancellation support.
pub fn restore_file<F>(
    input: &Path,
    output: &Path,
    opts: &RestoreOptions,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<RestoreSummary, AppError>
where
    F: FnMut(ProgressEvent),
{
    let start = Instant::now();
    let req = opts.to_restore_request()?;
    let input_format = detect_input_format(input)?;
    let output_format = detect_output_format(output)?;
    let document = InputDocument::open(input)?;
    let info = document.info()?;
    let selected_pages = resolve_pages(&opts.pages, info.page_count)?;

    if matches!(
        output_format,
        OutputFormat::Png | OutputFormat::Jpeg | OutputFormat::WebP
    ) && selected_pages.len() != 1
    {
        return Err(AppError::InvalidInput(format!(
            "image output ({output_format:?}) requires exactly 1 page; specify --pages <n> (selected {})",
            selected_pages.len()
        )));
    }

    let restorer = Restorer::new(RestorerConfig {
        max_input_pixels: opts.max_input_pixels,
        ..RestorerConfig::default()
    })?;

    ensure_parent_dir(output)?;

    let mut rendered_pages: Vec<(RgbImage, PageGeometry)> =
        Vec::with_capacity(selected_pages.len());
    let mut fallback_pages = Vec::new();
    let total = selected_pages.len();

    for (idx, &page_num) in selected_pages.iter().enumerate() {
        check_cancelled(cancel)?;
        on_progress(ProgressEvent {
            current_page: idx + 1,
            total_pages: total,
            phase: format!("restoring page {page_num}"),
            elapsed_ms: start.elapsed().as_millis() as u64,
        });
        let (img, geom) = document.load_page(page_num, opts.dpi, opts.max_input_pixels)?;
        let res = restorer.restore_image(&img, &req)?;
        if res.fallback_triggered {
            fallback_pages.push(page_num);
        }
        rendered_pages.push((res.image.to_rgb8(), geom));
    }

    check_cancelled(cancel)?;
    on_progress(ProgressEvent {
        current_page: total,
        total_pages: total,
        phase: "writing output".to_string(),
        elapsed_ms: start.elapsed().as_millis() as u64,
    });

    match output_format {
        OutputFormat::Pdf => write_pdf_from_pages(&rendered_pages, output, opts.jpeg_quality)?,
        OutputFormat::Png | OutputFormat::Jpeg | OutputFormat::WebP => {
            save_image_atomic(
                &rendered_pages[0].0,
                output,
                output_format,
                opts.jpeg_quality,
                opts.webp_quality,
            )?;
        }
    }

    Ok(RestoreSummary {
        input_format,
        output_format,
        output_path: output.to_path_buf(),
        processed_pages: total,
        fallback_pages,
        elapsed_ms: start.elapsed().as_millis() as u64,
    })
}

/// Runs multiple restoration methods on selected pages and writes per-method and side-by-side PNGs.
pub fn compare_file<F>(
    input: &Path,
    output_dir: &Path,
    methods: &[(String, MethodChoice)],
    opts: &RestoreOptions,
    mut on_progress: F,
) -> Result<CompareSummary, AppError>
where
    F: FnMut(ProgressEvent),
{
    let start = Instant::now();
    if methods.is_empty() {
        return Err(AppError::InvalidInput(
            "at least one comparison method is required".to_string(),
        ));
    }
    opts.validate()?;
    let document = InputDocument::open(input)?;
    let info = document.info()?;
    let selected_pages = resolve_pages(&opts.pages, info.page_count)?;
    fs::create_dir_all(output_dir)?;

    let restorer = Restorer::new(RestorerConfig {
        max_input_pixels: opts.max_input_pixels,
        ..RestorerConfig::default()
    })?;

    let mut written_files = Vec::new();
    let total = selected_pages.len();
    for (idx, &page_num) in selected_pages.iter().enumerate() {
        on_progress(ProgressEvent {
            current_page: idx + 1,
            total_pages: total,
            phase: format!("comparing page {page_num}"),
            elapsed_ms: start.elapsed().as_millis() as u64,
        });
        let (img, _geom) = document.load_page(page_num, opts.dpi, opts.max_input_pixels)?;
        let mut panels = Vec::with_capacity(methods.len());
        for (label, choice) in methods {
            let req = opts.build_request_for_method(choice);
            let res = restorer.restore_image(&img, &req)?;
            let rgb = res.image.to_rgb8();
            let safe_label = sanitize_label(label);
            let file_path = output_dir.join(format!("page-{page_num:04}-{safe_label}.png"));
            save_image_atomic(
                &rgb,
                &file_path,
                OutputFormat::Png,
                100,
                RestoreOptions::default().webp_quality,
            )?;
            written_files.push(file_path);
            panels.push(rgb);
        }
        let strip = build_side_by_side_strip(&panels);
        let strip_path = output_dir.join(format!("page-{page_num:04}-compare.png"));
        save_image_atomic(
            &strip,
            &strip_path,
            OutputFormat::Png,
            100,
            RestoreOptions::default().webp_quality,
        )?;
        written_files.push(strip_path);
    }

    Ok(CompareSummary {
        output_dir: output_dir.to_path_buf(),
        pages: total,
        method_labels: methods.iter().map(|(l, _)| l.clone()).collect(),
        written_files,
        elapsed_ms: start.elapsed().as_millis() as u64,
    })
}

/// Saves an RGB image atomically via temporary file + persist.
pub fn save_image_atomic(
    img: &RgbImage,
    output: &Path,
    format: OutputFormat,
    jpeg_quality: u8,
    webp_quality: u8,
) -> Result<(), AppError> {
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let tmp = NamedTempFile::new_in(parent)?;
    {
        let mut writer = BufWriter::new(tmp.as_file());
        match format {
            OutputFormat::Png => {
                DynamicImage::ImageRgb8(img.clone())
                    .write_to(&mut writer, ImageFormat::Png)
                    .map_err(|e| AppError::InvalidInput(format!("PNG encode failed: {e}")))?;
            }
            OutputFormat::Jpeg => {
                let mut encoder = JpegEncoder::new_with_quality(&mut writer, jpeg_quality);
                encoder
                    .encode(
                        img.as_raw(),
                        img.width(),
                        img.height(),
                        ColorType::Rgb8.into(),
                    )
                    .map_err(|e| AppError::InvalidInput(format!("JPEG encode failed: {e}")))?;
            }
            OutputFormat::WebP => {
                let config = webp_lossy::Config::new(f32::from(webp_quality)).with_method(1);
                let bytes = webp_lossy::Encoder::new(config)
                    .encode_rgb(img.width(), img.height(), img.as_raw())
                    .map_err(|e| AppError::InvalidInput(format!("WebP encode failed: {e}")))?;
                writer.write_all(&bytes)?;
            }
            OutputFormat::Pdf => {
                return Err(AppError::InvalidInput(
                    "use write_pdf_from_pages for PDF output".to_string(),
                ));
            }
        }
    }
    tmp.persist(output).map_err(|e| e.error)?;
    Ok(())
}

fn build_side_by_side_strip(panels: &[RgbImage]) -> RgbImage {
    let gap = 8u32;
    let max_h = panels.iter().map(|p| p.height()).max().unwrap_or(1);
    let total_w =
        panels.iter().map(|p| p.width()).sum::<u32>() + gap * panels.len().saturating_sub(1) as u32;
    let mut strip = RgbImage::from_pixel(total_w.max(1), max_h.max(1), Rgb([210, 210, 210]));
    let mut offset_x = 0u32;
    for panel in panels {
        for y in 0..panel.height() {
            for x in 0..panel.width() {
                strip.put_pixel(offset_x + x, y, *panel.get_pixel(x, y));
            }
        }
        offset_x += panel.width() + gap;
    }
    strip
}

fn resolve_pages(spec: &Option<String>, total_pages: usize) -> Result<Vec<usize>, AppError> {
    match spec {
        Some(raw) => parse_page_range(raw, total_pages),
        None => Ok((1..=total_pages).collect()),
    }
}

fn ensure_parent_dir(output: &Path) -> Result<(), AppError> {
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

fn check_cancelled(cancel: Option<&AtomicBool>) -> Result<(), AppError> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(AppError::Cancelled);
    }
    Ok(())
}

fn sanitize_label(label: &str) -> String {
    label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::{pdf_session_open_count, reset_pdf_session_open_count, PDF_SESSION_TEST_LOCK};
    use image::Rgb;
    use tempfile::tempdir;

    fn write_two_page_pdf(path: &Path) {
        let geom = PageGeometry {
            width_pt: 100.0,
            height_pt: 150.0,
            rotation_deg: 0,
        };
        let page = RgbImage::from_pixel(64, 96, Rgb([90, 90, 90]));
        write_pdf_from_pages(&[(page.clone(), geom), (page.clone(), geom)], path, 90)
            .expect("write synthetic pdf");
    }

    #[test]
    fn input_document_reuses_session_across_pages() {
        let _guard = PDF_SESSION_TEST_LOCK.lock().unwrap();
        let dir = tempdir().unwrap();
        let path = dir.path().join("two.pdf");
        write_two_page_pdf(&path);

        reset_pdf_session_open_count();
        let doc = InputDocument::open(&path).unwrap();
        let info = doc.info().unwrap();
        assert_eq!(info.page_count, 2);
        let (img1, geom1) = doc.load_page(1, 150.0, 25_000_000).unwrap();
        let (img2, _) = doc.load_page(2, 150.0, 25_000_000).unwrap();
        assert_eq!((img1.width(), img1.height()), (64, 96));
        assert_eq!((img2.width(), img2.height()), (64, 96));
        assert!((geom1.width_pt - 100.0).abs() < 1e-3);
        assert_eq!(pdf_session_open_count(), 1);
        assert!(doc.estimated_bytes() > 0);
    }

    #[test]
    fn restore_file_opens_pdf_session_once_for_multiple_pages() {
        let _guard = PDF_SESSION_TEST_LOCK.lock().unwrap();
        let dir = tempdir().unwrap();
        let input = dir.path().join("two.pdf");
        let output = dir.path().join("out.pdf");
        write_two_page_pdf(&input);

        reset_pdf_session_open_count();
        let summary = restore_file(&input, &output, &RestoreOptions::default(), None, |_| {})
            .expect("restore");
        assert_eq!(summary.processed_pages, 2);
        assert_eq!(
            pdf_session_open_count(),
            1,
            "restore_file must parse the PDF once for all pages"
        );
        assert!(output.exists());
    }

    fn synthetic_webp_source() -> RgbImage {
        let (w, h) = (160u32, 120u32);
        let mut img = RgbImage::from_pixel(w, h, Rgb([238, 236, 231]));
        for row in (12..h - 10).step_by(18) {
            for x in (10..w - 20).step_by(10) {
                for dy in 0..9 {
                    img.put_pixel(x, row + dy, Rgb([70, 70, 70]));
                    img.put_pixel(x + 1, row + dy, Rgb([75, 75, 75]));
                }
            }
        }
        for y in 78..112 {
            for x in 95..152 {
                let r = (140 + (x - 95) * 2).min(245) as u8;
                let g = (70 + (y - 78) * 2).min(220) as u8;
                img.put_pixel(x, y, Rgb([r, g, 55]));
            }
        }
        img
    }

    fn encode_webp_bytes(img: &RgbImage, quality: u8) -> Vec<u8> {
        let config = webp_lossy::Config::new(f32::from(quality)).with_method(1);
        webp_lossy::Encoder::new(config)
            .encode_rgb(img.width(), img.height(), img.as_raw())
            .expect("encode synthetic webp")
    }

    fn image_psnr_mad(a: &RgbImage, b: &RgbImage) -> (f64, f64) {
        assert_eq!(a.dimensions(), b.dimensions());
        let mut sq = 0.0f64;
        let mut abs = 0.0f64;
        let n = (a.as_raw().len()) as f64;
        for (&x, &y) in a.as_raw().iter().zip(b.as_raw()) {
            let d = f64::from(x) - f64::from(y);
            sq += d * d;
            abs += d.abs();
        }
        let mse = sq / n;
        let psnr = if mse == 0.0 {
            f64::INFINITY
        } else {
            10.0 * (255.0 * 255.0 / mse).log10()
        };
        (psnr, abs / n)
    }

    #[test]
    fn bdd_webp_input_inspect_restore_and_quality() {
        let dir = tempdir().unwrap();
        let src = synthetic_webp_source();
        let input = dir.path().join("scan.webp");
        fs::write(&input, encode_webp_bytes(&src, 95)).unwrap();

        let info = inspect_input(&input).expect("inspect webp");
        assert_eq!(info.format, InputFormat::WebP);
        assert_eq!(info.page_count, 1);
        assert_eq!(info.pages[0].embedded_image_size, Some((160, 120)));

        let opts = RestoreOptions {
            method: MethodChoice::Original,
            background: doc_restoration::BackgroundPolicy::KeepOriginal,
            ..RestoreOptions::default()
        };
        let out_webp = dir.path().join("restored.webp");
        let summary = restore_file(&input, &out_webp, &opts, None, |_| {}).unwrap();
        assert_eq!(summary.input_format, InputFormat::WebP);
        assert_eq!(summary.output_format, OutputFormat::WebP);
        assert_eq!(summary.processed_pages, 1);
        assert!(out_webp.is_file());
        let decoded = image::open(&out_webp)
            .expect("decode output webp")
            .to_rgb8();
        assert_eq!(decoded.dimensions(), src.dimensions());
        let (psnr, mad) = image_psnr_mad(&src, &decoded);
        assert!(psnr > 30.0, "quality 90 webp PSNR too low: {psnr}");
        assert!(mad < 8.0, "quality 90 webp MAD too high: {mad}");

        // WebP input -> PNG and PNG input -> WebP both round-trip through the shared pipeline.
        let out_png = dir.path().join("restored.png");
        let summary_png = restore_file(&input, &out_png, &opts, None, |_| {}).unwrap();
        assert_eq!(summary_png.output_format, OutputFormat::Png);
        let png_img = image::open(&out_png).unwrap();
        assert_eq!(png_img.width(), 160);
        assert_eq!(png_img.height(), 120);
        let out_from_png = dir.path().join("from-png.webp");
        restore_file(&out_png, &out_from_png, &opts, None, |_| {}).unwrap();
        let from_png = image::open(&out_from_png).unwrap();
        assert_eq!((from_png.width(), from_png.height()), (160, 120));

        // Lower quality must produce a smaller file and not better fidelity.
        let out_low = dir.path().join("low.webp");
        let opts_low = RestoreOptions {
            webp_quality: 50,
            ..opts.clone()
        };
        restore_file(&out_png, &out_low, &opts_low, None, |_| {}).unwrap();
        let low_bytes = fs::metadata(&out_low).unwrap().len();
        let high_bytes = fs::metadata(&out_from_png).unwrap().len();
        assert!(
            low_bytes < high_bytes,
            "quality 50 file ({low_bytes} B) must be smaller than quality 90 ({high_bytes} B)"
        );
        let low_img = image::open(&out_low).unwrap().to_rgb8();
        let png_src = image::open(&out_png).unwrap().to_rgb8();
        let (low_psnr, low_mad) = image_psnr_mad(&png_src, &low_img);
        let (high_psnr, high_mad) = image_psnr_mad(&png_src, &decoded);
        assert!(low_psnr < high_psnr + 1.0 && low_mad > high_mad - 0.25);
    }

    #[test]
    fn bdd_webp_rejects_multipage_pdf_and_corrupt_input() {
        let _guard = PDF_SESSION_TEST_LOCK.lock().unwrap();
        let dir = tempdir().unwrap();
        let pdf = dir.path().join("two.pdf");
        write_two_page_pdf(&pdf);
        let out_webp = dir.path().join("multi.webp");
        let err = restore_file(&pdf, &out_webp, &RestoreOptions::default(), None, |_| {})
            .expect_err("multi-page image output must be rejected");
        let msg = err.to_string();
        assert!(msg.contains("exactly 1 page"), "unexpected error: {msg}");
        assert!(!out_webp.exists());

        let corrupt = dir.path().join("corrupt.webp");
        fs::write(&corrupt, b"not a webp file").unwrap();
        assert!(inspect_input(&corrupt).is_err());
        let out_png = dir.path().join("corrupt.png");
        assert!(
            restore_file(&corrupt, &out_png, &RestoreOptions::default(), None, |_| {}).is_err()
        );
        assert!(!out_png.exists());
    }
}
