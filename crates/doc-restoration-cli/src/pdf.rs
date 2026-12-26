use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use doc_restoration::RestorationError;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{rotate180, rotate270, rotate90};
use image::{ColorType, DynamicImage, GrayImage, ImageFormat, RgbImage};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Dictionary, Document, Object, ObjectId, Stream};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::error::AppError;
use crate::options::InputFormat;

/// Physical page dimensions (in PDF points, after `/Rotate`) and rotation angle.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PageGeometry {
    pub width_pt: f32,
    pub height_pt: f32,
    pub rotation_deg: i32,
}

/// Metadata summary for a single page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageInfo {
    pub page_number: usize,
    pub width_pt: f32,
    pub height_pt: f32,
    pub rotation_deg: i32,
    pub single_scan_image: bool,
    pub embedded_image_size: Option<(u32, u32)>,
    pub estimated_dpi: Option<f32>,
}

/// Document inspection summary for PDF, JPEG, or PNG input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentInfo {
    pub format: InputFormat,
    pub page_count: usize,
    pub pages: Vec<PageInfo>,
}

#[derive(Debug, Clone)]
struct SingleImageRef {
    object_id: ObjectId,
    width: u32,
    height: u32,
}

#[cfg(test)]
static PDF_SESSION_OPEN_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static PDF_SESSION_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(crate) fn pdf_session_open_count() -> usize {
    PDF_SESSION_OPEN_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) fn reset_pdf_session_open_count() {
    PDF_SESSION_OPEN_COUNT.store(0, std::sync::atomic::Ordering::Relaxed);
}

/// Reusable PDF document session: parses the PDF once and serves page info and page images
/// from the same in-memory document, including lazily cached bytes for `hayro` fallback.
pub struct PdfSession {
    path: PathBuf,
    doc: Document,
    hayro_bytes: Mutex<Option<Arc<Vec<u8>>>>,
    estimated_bytes: usize,
}

impl PdfSession {
    /// Opens one PDF file, rejecting missing, corrupt, or encrypted files explicitly.
    pub fn open(path: &Path) -> Result<Self, AppError> {
        #[cfg(test)]
        PDF_SESSION_OPEN_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let doc = load_lopdf(path)?;
        let estimated_bytes = fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
        Ok(Self {
            path: path.to_path_buf(),
            doc,
            hayro_bytes: Mutex::new(None),
            estimated_bytes,
        })
    }

    /// Approximate retained size in bytes for cache budgeting.
    pub fn estimated_bytes(&self) -> usize {
        self.estimated_bytes
    }

    /// Inspects the document using the already parsed `lopdf` representation.
    pub fn info(&self) -> Result<DocumentInfo, AppError> {
        let doc = &self.doc;
        let page_map = doc.get_pages();
        if page_map.is_empty() {
            return Err(AppError::UnsupportedPdf(
                "PDF contains no pages".to_string(),
            ));
        }

        let mut pages = Vec::with_capacity(page_map.len());
        for (page_num, page_id) in page_map {
            let geom = page_geometry(doc, page_id)?;
            let single = detect_single_scan_image(doc, page_id);
            let embedded_image_size = single.as_ref().map(|s| (s.width, s.height));
            let estimated_dpi = single
                .as_ref()
                .map(|s| estimate_dpi(s.width, s.height, geom));
            pages.push(PageInfo {
                page_number: page_num as usize,
                width_pt: geom.width_pt,
                height_pt: geom.height_pt,
                rotation_deg: geom.rotation_deg,
                single_scan_image: single.is_some(),
                embedded_image_size,
                estimated_dpi,
            });
        }

        Ok(DocumentInfo {
            format: InputFormat::Pdf,
            page_count: pages.len(),
            pages,
        })
    }

    /// Loads one 1-based page as RGB `DynamicImage` plus original physical geometry.
    ///
    /// Uses lossless direct extraction for single-scan-image pages when possible, and falls back
    /// to pure-Rust `hayro` rendering for vector/mixed pages or unsupported image filters.
    pub fn load_page(
        &self,
        page_number: usize,
        dpi: f32,
        max_input_pixels: u64,
    ) -> Result<(DynamicImage, PageGeometry), AppError> {
        let doc = &self.doc;
        let page_map = doc.get_pages();
        let page_id = *page_map.get(&(page_number as u32)).ok_or_else(|| {
            AppError::InvalidInput(format!("page {page_number} not found in PDF"))
        })?;
        let geom = page_geometry(doc, page_id)?;

        // Check expected rendered pixel count before decoding or rasterizing.
        let est_w = ((geom.width_pt * dpi / 72.0).round().max(1.0)) as u32;
        let est_h = ((geom.height_pt * dpi / 72.0).round().max(1.0)) as u32;
        check_pixel_budget(est_w, est_h, max_input_pixels)?;

        if let Some(single) = detect_single_scan_image(doc, page_id) {
            let (rot_w, rot_h) = if geom.rotation_deg == 90 || geom.rotation_deg == 270 {
                (single.height, single.width)
            } else {
                (single.width, single.height)
            };
            check_pixel_budget(rot_w, rot_h, max_input_pixels)?;
            if let Some(extracted) = extract_single_image(doc, &single, geom.rotation_deg) {
                return Ok((DynamicImage::ImageRgb8(extracted), geom));
            }
        }

        let data = self.hayro_bytes()?;
        let rendered = render_page_with_hayro(data, page_number, dpi, max_input_pixels)?;
        Ok((DynamicImage::ImageRgb8(rendered), geom))
    }

    fn hayro_bytes(&self) -> Result<Arc<Vec<u8>>, AppError> {
        let mut guard = self
            .hayro_bytes
            .lock()
            .map_err(|_| AppError::UnsupportedPdf("PDF session lock poisoned".to_string()))?;
        if let Some(existing) = guard.as_ref() {
            return Ok(Arc::clone(existing));
        }
        let bytes = Arc::new(fs::read(&self.path)?);
        *guard = Some(Arc::clone(&bytes));
        Ok(bytes)
    }
}

/// Inspects a PDF file using `lopdf`, rejecting encrypted or corrupt PDFs explicitly.
pub fn inspect_pdf(path: &Path) -> Result<DocumentInfo, AppError> {
    PdfSession::open(path)?.info()
}

/// Loads one 1-based PDF page as RGB `DynamicImage` plus original physical geometry.
pub fn load_pdf_page_image(
    path: &Path,
    page_number: usize,
    dpi: f32,
    max_input_pixels: u64,
) -> Result<(DynamicImage, PageGeometry), AppError> {
    PdfSession::open(path)?.load_page(page_number, dpi, max_input_pixels)
}

/// Writes RGB page images into a PDF while keeping each page's physical MediaBox (pt) unchanged.
///
/// For 2x super-resolved images, the pixel dimensions double while MediaBox remains identical,
/// doubling the effective print DPI automatically.
pub fn write_pdf_from_pages(
    pages: &[(RgbImage, PageGeometry)],
    output: &Path,
    jpeg_quality: u8,
) -> Result<(), AppError> {
    if pages.is_empty() {
        return Err(AppError::InvalidInput(
            "cannot write a PDF with zero pages".to_string(),
        ));
    }
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::with_capacity(pages.len());

    for (img, geom) in pages {
        let (w, h) = img.dimensions();
        let mut jpeg_bytes = Vec::new();
        {
            let mut encoder = JpegEncoder::new_with_quality(&mut jpeg_bytes, jpeg_quality);
            encoder
                .encode(img.as_raw(), w, h, ColorType::Rgb8.into())
                .map_err(|e| AppError::InvalidInput(format!("JPEG encode failed: {e}")))?;
        }
        let img_stream = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => i64::from(w),
                "Height" => i64::from(h),
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8i64,
                "Filter" => "DCTDecode",
            },
            jpeg_bytes,
        );
        let img_id = doc.add_object(img_stream);

        let content_ops = Content {
            operations: vec![
                Operation::new("q", vec![]),
                Operation::new(
                    "cm",
                    vec![
                        Object::Real(f64::from(geom.width_pt)),
                        Object::Real(0.0),
                        Object::Real(0.0),
                        Object::Real(f64::from(geom.height_pt)),
                        Object::Real(0.0),
                        Object::Real(0.0),
                    ],
                ),
                Operation::new("Do", vec![Object::Name(b"Im0".to_vec())]),
                Operation::new("Q", vec![]),
            ],
        };
        let content_bytes = content_ops
            .encode()
            .map_err(|e| AppError::InvalidInput(format!("content encode failed: {e}")))?;
        let content_id = doc.add_object(Stream::new(dictionary! {}, content_bytes));

        let resources = dictionary! {
            "XObject" => dictionary! {
                "Im0" => Object::Reference(img_id),
            },
        };
        let page_dict = dictionary! {
            "Type" => "Page",
            "Parent" => Object::Reference(pages_id),
            "MediaBox" => vec![
                Object::Real(0.0),
                Object::Real(0.0),
                Object::Real(f64::from(geom.width_pt)),
                Object::Real(f64::from(geom.height_pt)),
            ],
            "Resources" => Object::Dictionary(resources),
            "Contents" => Object::Reference(content_id),
        };
        let page_id = doc.add_object(page_dict);
        kids.push(Object::Reference(page_id));
    }

    let pages_dict = dictionary! {
        "Type" => "Pages",
        "Kids" => kids,
        "Count" => pages.len() as i64,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages_dict));

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    });
    doc.trailer.set("Root", Object::Reference(catalog_id));
    doc.compress();

    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let mut tmp = NamedTempFile::new_in(parent)?;
    doc.save_to(&mut tmp)
        .map_err(|e| AppError::UnsupportedPdf(format!("failed to save PDF: {e}")))?;
    tmp.persist(output).map_err(|e| e.error)?;
    Ok(())
}

fn load_lopdf(path: &Path) -> Result<Document, AppError> {
    if !path.is_file() {
        return Err(AppError::InvalidInput(format!(
            "file not found: {}",
            path.display()
        )));
    }
    let doc = Document::load(path)
        .map_err(|e| AppError::UnsupportedPdf(format!("failed to parse PDF: {e}")))?;
    if doc.is_encrypted() {
        return Err(AppError::UnsupportedPdf(
            "encrypted PDFs are not supported".to_string(),
        ));
    }
    Ok(doc)
}

fn normalize_rotation(deg: i64) -> i32 {
    let m = deg.rem_euclid(360);
    match m {
        90 | 180 | 270 => m as i32,
        _ => 0,
    }
}

fn page_geometry(doc: &Document, page_id: ObjectId) -> Result<PageGeometry, AppError> {
    let raw_box = find_inheritable_box(doc, page_id, b"CropBox")
        .or_else(|| find_inheritable_box(doc, page_id, b"MediaBox"))
        .ok_or_else(|| AppError::UnsupportedPdf("PDF page missing MediaBox".to_string()))?;
    let mut w = (raw_box[2] - raw_box[0]).abs();
    let mut h = (raw_box[3] - raw_box[1]).abs();
    if w <= 0.0 || h <= 0.0 || !w.is_finite() || !h.is_finite() {
        return Err(AppError::UnsupportedPdf(
            "PDF page has invalid MediaBox dimensions".to_string(),
        ));
    }
    let rotation_deg =
        normalize_rotation(find_inheritable_int(doc, page_id, b"Rotate").unwrap_or(0));
    if rotation_deg == 90 || rotation_deg == 270 {
        std::mem::swap(&mut w, &mut h);
    }
    Ok(PageGeometry {
        width_pt: w,
        height_pt: h,
        rotation_deg,
    })
}

fn find_inheritable_box(doc: &Document, mut obj_id: ObjectId, key: &[u8]) -> Option<[f32; 4]> {
    for _ in 0..16 {
        let dict = doc.get_dictionary(obj_id).ok()?;
        if let Ok(obj) = dict.get(key) {
            let resolved = doc.dereference(obj).ok()?.1;
            if let Ok(arr) = resolved.as_array() {
                if arr.len() == 4 {
                    let vals: Option<Vec<f32>> = arr.iter().map(object_as_f32).collect();
                    if let Some(v) = vals {
                        return Some([v[0], v[1], v[2], v[3]]);
                    }
                }
            }
        }
        let parent = dict.get(b"Parent").ok()?;
        obj_id = parent.as_reference().ok()?;
    }
    None
}

fn find_inheritable_int(doc: &Document, mut obj_id: ObjectId, key: &[u8]) -> Option<i64> {
    for _ in 0..16 {
        let dict = doc.get_dictionary(obj_id).ok()?;
        if let Ok(obj) = dict.get(key) {
            let resolved = doc.dereference(obj).ok()?.1;
            if let Ok(v) = resolved.as_i64() {
                return Some(v);
            }
        }
        let parent = dict.get(b"Parent").ok()?;
        obj_id = parent.as_reference().ok()?;
    }
    None
}

fn object_as_f32(obj: &Object) -> Option<f32> {
    match obj {
        Object::Real(v) => Some(*v as f32),
        Object::Integer(v) => Some(*v as f32),
        _ => None,
    }
}

fn estimate_dpi(px_w: u32, px_h: u32, geom: PageGeometry) -> f32 {
    let (w, h) = if geom.rotation_deg == 90 || geom.rotation_deg == 270 {
        (px_h as f32, px_w as f32)
    } else {
        (px_w as f32, px_h as f32)
    };
    let dx = w * 72.0 / geom.width_pt;
    let dy = h * 72.0 / geom.height_pt;
    (dx + dy) * 0.5
}

fn check_pixel_budget(w: u32, h: u32, max_pixels: u64) -> Result<(), AppError> {
    let pixels = u64::from(w) * u64::from(h);
    if pixels > max_pixels {
        return Err(RestorationError::ImageTooLarge {
            width: w,
            height: h,
            pixels,
            max_pixels,
        }
        .into());
    }
    Ok(())
}

fn detect_single_scan_image(doc: &Document, page_id: ObjectId) -> Option<SingleImageRef> {
    let content_bytes = doc.get_page_content(page_id);
    let content = Content::decode(&content_bytes).ok()?;
    let mut do_names = Vec::new();
    for op in &content.operations {
        match op.operator.as_str() {
            "Tj" | "TJ" | "'" | "\"" => return None,
            "Do" => {
                if let Some(Object::Name(name)) = op.operands.first() {
                    do_names.push(name.clone());
                } else {
                    return None;
                }
            }
            _ => {}
        }
    }
    if do_names.len() != 1 {
        return None;
    }

    let (resources_opt, _) = doc.get_page_resources(page_id).ok()?;
    let resources = resources_opt?;
    let xobjects = match doc.dereference(resources.get(b"XObject").ok()?).ok()?.1 {
        Object::Dictionary(d) => d,
        _ => return None,
    };
    let obj_id = xobjects.get(&do_names[0]).ok()?.as_reference().ok()?;
    let stream = doc.get_object(obj_id).ok()?.as_stream().ok()?;
    let dict = &stream.dict;
    if dict.get(b"Subtype").ok()?.as_name().ok()? != b"Image" {
        return None;
    }
    if dict.has(b"SMask") || dict.has(b"Mask") || dict.has(b"Decode") {
        return None;
    }
    if dict
        .get(b"ImageMask")
        .ok()
        .and_then(|o| o.as_bool().ok())
        .unwrap_or(false)
    {
        return None;
    }
    if !is_direct_extractable_filter(dict) {
        return None;
    }
    let width = dict.get(b"Width").ok()?.as_i64().ok()? as u32;
    let height = dict.get(b"Height").ok()?.as_i64().ok()? as u32;
    if width == 0 || height == 0 {
        return None;
    }
    Some(SingleImageRef {
        object_id: obj_id,
        width,
        height,
    })
}

fn is_direct_extractable_filter(dict: &Dictionary) -> bool {
    let filter_name = dict.get(b"Filter").ok().and_then(|f| f.as_name().ok());
    let bpc = dict
        .get(b"BitsPerComponent")
        .ok()
        .and_then(|v| v.as_i64().ok());
    let cs = dict.get(b"ColorSpace").ok().and_then(|v| v.as_name().ok());
    match filter_name {
        Some(b"DCTDecode") => true,
        Some(b"FlateDecode") | None => {
            bpc == Some(8) && matches!(cs, Some(b"DeviceRGB") | Some(b"DeviceGray"))
        }
        _ => false,
    }
}

fn extract_single_image(
    doc: &Document,
    info: &SingleImageRef,
    rotation_deg: i32,
) -> Option<RgbImage> {
    let stream = doc.get_object(info.object_id).ok()?.as_stream().ok()?;
    let filter_name = stream
        .dict
        .get(b"Filter")
        .ok()
        .and_then(|f| f.as_name().ok());
    let raw_rgb = if filter_name == Some(b"DCTDecode") {
        image::load(Cursor::new(&stream.content), ImageFormat::Jpeg)
            .ok()?
            .to_rgb8()
    } else {
        let data = if filter_name == Some(b"FlateDecode") {
            stream.decompressed_content().ok()?
        } else {
            stream.content.clone()
        };
        let cs = stream
            .dict
            .get(b"ColorSpace")
            .ok()
            .and_then(|v| v.as_name().ok())?;
        match cs {
            b"DeviceRGB" => RgbImage::from_raw(info.width, info.height, data)?,
            b"DeviceGray" => {
                let gray = GrayImage::from_raw(info.width, info.height, data)?;
                DynamicImage::ImageLuma8(gray).to_rgb8()
            }
            _ => return None,
        }
    };
    Some(apply_rotation(raw_rgb, rotation_deg))
}

fn apply_rotation(img: RgbImage, rotation_deg: i32) -> RgbImage {
    match rotation_deg {
        90 => rotate90(&img),
        180 => rotate180(&img),
        270 => rotate270(&img),
        _ => img,
    }
}

fn render_page_with_hayro(
    data: Arc<Vec<u8>>,
    page_number: usize,
    dpi: f32,
    max_input_pixels: u64,
) -> Result<RgbImage, AppError> {
    let pdf = Pdf::new(data)
        .map_err(|e| AppError::UnsupportedPdf(format!("hayro failed to load PDF: {e:?}")))?;
    let pages = pdf.pages();
    let page = pages
        .get(page_number.saturating_sub(1))
        .ok_or_else(|| AppError::InvalidInput(format!("page {page_number} not found in PDF")))?;

    let scale = dpi / 72.0;
    let (pw, ph) = page.render_dimensions();
    let out_w = (pw * scale) as u32;
    let out_h = (ph * scale) as u32;
    if out_w == 0 || out_h == 0 || out_w > u32::from(u16::MAX) || out_h > u32::from(u16::MAX) {
        return Err(RestorationError::ImageTooLarge {
            width: out_w,
            height: out_h,
            pixels: u64::from(out_w) * u64::from(out_h),
            max_pixels: max_input_pixels,
        }
        .into());
    }
    check_pixel_budget(out_w, out_h, max_input_pixels)?;

    let cache = RenderCache::new();
    let pixmap = render(
        page,
        &cache,
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    let w = u32::from(pixmap.width());
    let h = u32::from(pixmap.height());
    let rgba = pixmap.data_as_u8_slice();
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for px in rgba.as_chunks::<4>().0 {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    RgbImage::from_raw(w, h, rgb)
        .ok_or_else(|| AppError::UnsupportedPdf("rendered pixmap buffer mismatch".to_string()))
}

/// Builds a quick lookup map of page sizes/rotation if needed by callers or tests.
pub fn page_media_boxes(path: &Path) -> Result<BTreeMap<usize, PageGeometry>, AppError> {
    let info = inspect_pdf(path)?;
    Ok(info
        .pages
        .into_iter()
        .map(|p| {
            (
                p.page_number,
                PageGeometry {
                    width_pt: p.width_pt,
                    height_pt: p.height_pt,
                    rotation_deg: p.rotation_deg,
                },
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    use tempfile::tempdir;

    fn tiny_pdf(path: &Path, pages: usize) {
        let geom = PageGeometry {
            width_pt: 100.0,
            height_pt: 150.0,
            rotation_deg: 0,
        };
        let rendered: Vec<_> = (0..pages)
            .map(|i| {
                (
                    RgbImage::from_pixel(32, 48, Rgb([40 + i as u8 * 10, 40, 40])),
                    geom,
                )
            })
            .collect();
        write_pdf_from_pages(&rendered, path, 90).expect("write synthetic pdf");
    }

    fn tiny_vector_pdf(path: &Path, pages: usize) {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::with_capacity(pages);
        for _ in 0..pages {
            let ops = Content {
                operations: vec![
                    Operation::new("re", vec![10.into(), 10.into(), 50.into(), 50.into()]),
                    Operation::new("f", vec![]),
                ],
            };
            let content_id = doc.add_object(Stream::new(dictionary! {}, ops.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => Object::Reference(pages_id),
                "MediaBox" => vec![0.into(), 0.into(), 100.into(), 150.into()],
                "Resources" => dictionary! {},
                "Contents" => Object::Reference(content_id),
            });
            kids.push(Object::Reference(page_id));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => pages as i64,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => Object::Reference(pages_id),
        });
        doc.trailer.set("Root", Object::Reference(catalog_id));
        doc.save(path).unwrap();
    }

    #[test]
    fn pdf_session_caches_bytes_for_hayro_fallback_across_pages() {
        let _guard = PDF_SESSION_TEST_LOCK.lock().unwrap();
        let dir = tempdir().unwrap();
        let path = dir.path().join("vector.pdf");
        tiny_vector_pdf(&path, 2);

        reset_pdf_session_open_count();
        let session = PdfSession::open(&path).unwrap();
        let (page1, _) = session.load_page(1, 72.0, 25_000_000).unwrap();
        assert_eq!((page1.width(), page1.height()), (100, 150));

        // If fallback re-reads the file per page, page 2 would fail after removal.
        fs::remove_file(&path).unwrap();
        let (page2, _) = session.load_page(2, 72.0, 25_000_000).unwrap();
        assert_eq!(
            (page2.width(), page2.height()),
            (page1.width(), page1.height())
        );
        assert_eq!(pdf_session_open_count(), 1);
    }

    #[test]
    fn pdf_session_parses_document_once_across_info_and_pages() {
        let _guard = PDF_SESSION_TEST_LOCK.lock().unwrap();
        let dir = tempdir().unwrap();
        let path = dir.path().join("two.pdf");
        tiny_pdf(&path, 2);

        reset_pdf_session_open_count();
        let session = PdfSession::open(&path).unwrap();
        assert_eq!(pdf_session_open_count(), 1);

        let info = session.info().unwrap();
        assert_eq!(info.page_count, 2);
        assert_eq!(session.info().unwrap(), info);

        let (img1, geom1) = session.load_page(1, 150.0, 25_000_000).unwrap();
        let (img2, _geom2) = session.load_page(2, 150.0, 25_000_000).unwrap();
        assert_eq!((img1.width(), img1.height()), (32, 48));
        assert_eq!((img2.width(), img2.height()), (32, 48));
        assert!((geom1.width_pt - 100.0).abs() < 1e-3);
        assert!((geom1.height_pt - 150.0).abs() < 1e-3);
        assert_eq!(
            pdf_session_open_count(),
            1,
            "info and page loads must reuse the opened session"
        );
        assert_eq!(
            session.estimated_bytes(),
            fs::metadata(&path).unwrap().len() as usize
        );
    }
}
