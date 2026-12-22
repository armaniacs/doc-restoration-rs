use std::fs;
use std::io::BufWriter;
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
use crate::pdf::{
    inspect_pdf, load_pdf_page_image, write_pdf_from_pages, DocumentInfo, PageGeometry, PageInfo,
};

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

/// Inspects a PDF, JPEG, or PNG input file.
pub fn inspect_input(path: &Path) -> Result<DocumentInfo, AppError> {
    let format = detect_input_format(path)?;
    match format {
        InputFormat::Pdf => inspect_pdf(path),
        InputFormat::Png | InputFormat::Jpeg => {
            if !path.is_file() {
                return Err(AppError::InvalidInput(format!(
                    "file not found: {}",
                    path.display()
                )));
            }
            let (w, h) = image::image_dimensions(path)
                .map_err(|e| AppError::InvalidInput(format!("failed to read image: {e}")))?;
            Ok(DocumentInfo {
                format,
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

/// Loads one 1-based page from PDF, JPEG, or PNG as RGB `DynamicImage` plus geometry.
pub fn load_page(
    path: &Path,
    page_number: usize,
    dpi: f32,
    max_input_pixels: u64,
) -> Result<(DynamicImage, PageGeometry), AppError> {
    let format = detect_input_format(path)?;
    match format {
        InputFormat::Pdf => load_pdf_page_image(path, page_number, dpi, max_input_pixels),
        InputFormat::Png | InputFormat::Jpeg => {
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

/// Restores an in-memory page image for live GUI preview, optionally returning the text mask.
pub fn preview_page(
    restorer: &Restorer,
    img: &DynamicImage,
    opts: &RestoreOptions,
    include_mask: bool,
) -> Result<PagePreview, AppError> {
    let req = opts.to_restore_request()?;
    let res = restorer.restore_image(img, &req)?;
    let mask = if include_mask {
        Some(restorer.estimate_text_mask(img, &opts.text_region)?)
    } else {
        None
    };
    Ok(PagePreview {
        image: res.image,
        mask,
        elapsed_ms: res.elapsed.as_millis() as u64,
        mask_stats: res.mask_stats,
        fallback_triggered: res.fallback_triggered,
        fallback_reason: res.fallback_reason,
    })
}

/// Restores a PDF, JPEG, or PNG file atomically with progress reporting and cancellation support.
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
    let info = inspect_input(input)?;
    let selected_pages = resolve_pages(&opts.pages, info.page_count)?;

    if matches!(output_format, OutputFormat::Png | OutputFormat::Jpeg) && selected_pages.len() != 1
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
        let (img, geom) = load_page(input, page_num, opts.dpi, opts.max_input_pixels)?;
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
        OutputFormat::Png | OutputFormat::Jpeg => {
            save_image_atomic(
                &rendered_pages[0].0,
                output,
                output_format,
                opts.jpeg_quality,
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
    let info = inspect_input(input)?;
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
        let (img, _geom) = load_page(input, page_num, opts.dpi, opts.max_input_pixels)?;
        let mut panels = Vec::with_capacity(methods.len());
        for (label, choice) in methods {
            let req = opts.build_request_for_method(choice);
            let res = restorer.restore_image(&img, &req)?;
            let rgb = res.image.to_rgb8();
            let safe_label = sanitize_label(label);
            let file_path = output_dir.join(format!("page-{page_num:04}-{safe_label}.png"));
            save_image_atomic(&rgb, &file_path, OutputFormat::Png, 100)?;
            written_files.push(file_path);
            panels.push(rgb);
        }
        let strip = build_side_by_side_strip(&panels);
        let strip_path = output_dir.join(format!("page-{page_num:04}-compare.png"));
        save_image_atomic(&strip, &strip_path, OutputFormat::Png, 100)?;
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
