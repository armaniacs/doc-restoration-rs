// Cross-platform Tauri v2 IPC wrapper for doc-restoration visual evaluation GUI.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use doc_restoration::{
    BackgroundPolicy, ClassicalConfig, ClassicalPreset, Restorer, RestorerConfig, ScaleMode,
};
use doc_restoration_cli::{
    preview_page, restore_file, AppError, DocumentInfo, InputDocument, MethodChoice, PageGeometry,
    RegionChoice, RestoreOptions, RestoreSummary,
};
use image::imageops::{resize, FilterType};
use image::{DynamicImage, ExtendedColorType, GrayImage, ImageEncoder, RgbImage, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

#[cfg(feature = "smoke")]
mod smoke;
#[cfg(any(test, feature = "smoke"))]
mod test_support;

const PAGE_CACHE_LIMIT: usize = 8;
const PREVIEW_CACHE_LIMIT: usize = 12;
const DOCUMENT_CACHE_LIMIT: usize = 4;
// The pixel budget allows up to 25M input pixels per page, so entry-count caps alone
// cannot bound memory; keep explicit byte budgets for decoded pages and previews.
const PAGE_CACHE_MAX_BYTES: usize = 512 * 1024 * 1024;
const PREVIEW_CACHE_MAX_BYTES: usize = 256 * 1024 * 1024;
const DOCUMENT_CACHE_MAX_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug)]
struct BoundedCache<K, V> {
    cap: usize,
    max_bytes: usize,
    weight_fn: fn(&V) -> usize,
    order: VecDeque<K>,
    entries: HashMap<K, (V, usize)>,
    total_bytes: usize,
}

impl<K: Eq + Hash + Clone, V: Clone> BoundedCache<K, V> {
    fn new(cap: usize, max_bytes: usize, weight_fn: fn(&V) -> usize) -> Self {
        Self {
            cap: cap.max(1),
            max_bytes,
            weight_fn,
            order: VecDeque::new(),
            entries: HashMap::new(),
            total_bytes: 0,
        }
    }

    fn get(&mut self, key: &K) -> Option<V> {
        let (val, _) = self.entries.get(key)?;
        let out = val.clone();
        self.touch(key);
        Some(out)
    }

    fn insert(&mut self, key: K, val: V) {
        // Overwriting an existing key must release its previous weight before checking the budget.
        if let Some((_, old_weight)) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old_weight);
            if let Some(pos) = self.order.iter().position(|k| k == &key) {
                self.order.remove(pos);
            }
        }
        let weight = (self.weight_fn)(&val);
        if weight > self.max_bytes {
            return;
        }
        while !self.entries.is_empty()
            && (self.entries.len() >= self.cap || self.total_bytes + weight > self.max_bytes)
        {
            if let Some(oldest) = self.order.pop_front() {
                if let Some((_, old_weight)) = self.entries.remove(&oldest) {
                    self.total_bytes = self.total_bytes.saturating_sub(old_weight);
                }
            } else {
                break;
            }
        }
        self.order.push_back(key.clone());
        self.total_bytes += weight;
        self.entries.insert(key, (val, weight));
    }

    fn touch(&mut self, key: &K) {
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            self.order.remove(pos);
        }
        self.order.push_back(key.clone());
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    fn total_bytes(&self) -> usize {
        self.total_bytes
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PageCacheKey {
    path: String,
    page: usize,
    dpi_bits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PreviewCacheKey {
    path: String,
    page: usize,
    options: PreviewOptionsKey,
}

/// Normalized, hashable view of every `RestoreOptions` field that can affect a
/// preview image. Derived from `RestoreOptions` so cache keys never parse GUI strings.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct PreviewOptionsKey {
    scale: ScaleMode,
    method: MethodChoice,
    region: RegionChoice,
    background: BackgroundPolicy,
    whiten_strength_bits: u32,
    darken_strength_bits: u32,
    sharpen_amount_bits: u32,
    noise_deadzone_bits: u32,
    blur_radius: usize,
    despeckle_max_area: usize,
    contrast_threshold_bits: u32,
    edge_threshold_bits: u32,
    chroma_threshold_bits: u32,
    dilate_radius: usize,
    feather_radius: usize,
    min_text_ratio_bits: u32,
    dpi_bits: u32,
    max_input_pixels: u64,
}

impl From<&RestoreOptions> for PreviewOptionsKey {
    fn from(opts: &RestoreOptions) -> Self {
        Self {
            scale: opts.scale,
            method: opts.method.clone(),
            region: opts.region,
            background: opts.background,
            whiten_strength_bits: opts.classical.whiten_strength.to_bits(),
            darken_strength_bits: opts.classical.darken_strength.to_bits(),
            sharpen_amount_bits: opts.classical.sharpen_amount.to_bits(),
            noise_deadzone_bits: opts.classical.noise_deadzone.to_bits(),
            blur_radius: opts.classical.blur_radius,
            despeckle_max_area: opts.classical.despeckle_max_area,
            contrast_threshold_bits: opts.text_region.contrast_threshold.to_bits(),
            edge_threshold_bits: opts.text_region.edge_threshold.to_bits(),
            chroma_threshold_bits: opts.text_region.chroma_threshold.to_bits(),
            dilate_radius: opts.text_region.dilate_radius,
            feather_radius: opts.text_region.feather_radius,
            min_text_ratio_bits: opts.text_region.min_text_ratio.to_bits(),
            dpi_bits: opts.dpi.to_bits(),
            max_input_pixels: opts.max_input_pixels,
        }
    }
}

type PageCacheEntry = Arc<(DynamicImage, PageGeometry)>;
type PageCache = Arc<Mutex<BoundedCache<PageCacheKey, PageCacheEntry>>>;
type PreviewCache = Arc<Mutex<BoundedCache<PreviewCacheKey, Arc<RenderedSide>>>>;
type CachedDocument = Arc<Mutex<InputDocument>>;
type DocumentCache = Arc<Mutex<BoundedCache<String, CachedDocument>>>;

#[derive(Clone)]
struct AppState {
    restorer: Arc<Restorer>,
    document_cache: DocumentCache,
    page_cache: PageCache,
    preview_cache: PreviewCache,
    cancel_flag: Arc<AtomicBool>,
}

fn page_entry_bytes(entry: &Arc<(DynamicImage, PageGeometry)>) -> usize {
    entry.0.as_bytes().len()
}

fn document_entry_bytes(doc: &CachedDocument) -> usize {
    doc.lock().map(|d| d.estimated_bytes()).unwrap_or(0)
}

fn rendered_side_bytes(side: &Arc<RenderedSide>) -> usize {
    let image_bytes = side.image.as_raw().len();
    let mask_bytes = side
        .used_mask
        .as_ref()
        .map(|m| m.as_raw().len())
        .unwrap_or(0);
    let reason_bytes = side.fallback_reason.as_ref().map(|s| s.len()).unwrap_or(0);
    image_bytes + mask_bytes + reason_bytes
}

impl Default for AppState {
    fn default() -> Self {
        let restorer = Restorer::new(RestorerConfig::default())
            .unwrap_or_else(|e| panic!("failed to initialize Restorer: {e}"));
        Self {
            restorer: Arc::new(restorer),
            document_cache: Arc::new(Mutex::new(BoundedCache::new(
                DOCUMENT_CACHE_LIMIT,
                DOCUMENT_CACHE_MAX_BYTES,
                document_entry_bytes,
            ))),
            page_cache: Arc::new(Mutex::new(BoundedCache::new(
                PAGE_CACHE_LIMIT,
                PAGE_CACHE_MAX_BYTES,
                page_entry_bytes,
            ))),
            preview_cache: Arc::new(Mutex::new(BoundedCache::new(
                PREVIEW_CACHE_LIMIT,
                PREVIEW_CACHE_MAX_BYTES,
                rendered_side_bytes,
            ))),
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GuiSideOptions {
    scale: String,
    method: String,
    #[serde(default)]
    strength: Option<String>,
    #[serde(default = "default_true")]
    despeckle: bool,
    #[serde(default = "default_true")]
    whiten_bg: bool,
    model_path: Option<String>,
    expected_sha256: Option<String>,
    region: String,
    dpi: f32,
    jpeg_quality: u8,
    tile_size: Option<usize>,
    overlap: Option<usize>,
}

impl GuiSideOptions {
    fn classical_preset(&self) -> Result<ClassicalPreset, String> {
        match self.strength.as_deref().unwrap_or("standard").trim() {
            "" | "standard" => Ok(ClassicalPreset::Standard),
            "mild" => Ok(ClassicalPreset::Mild),
            "crisp" => Ok(ClassicalPreset::Crisp),
            other => Err(format!(
                "未対応の復元強度です: {other}（mild / standard / crisp）"
            )),
        }
    }

    fn to_restore_options(&self, pages: Option<String>) -> Result<RestoreOptions, String> {
        let scale = match self.scale.as_str() {
            "1x" => ScaleMode::X1,
            "2x" => ScaleMode::X2,
            other => return Err(format!("未対応の倍率です: {other}（1x または 2x）")),
        };
        let region = match self.region.as_str() {
            "text-first" => RegionChoice::TextFirst,
            "full-page" => RegionChoice::FullPage,
            other => {
                return Err(format!(
                    "未対応の領域モードです: {other}（text-first または full-page）"
                ))
            }
        };
        let mut classical = ClassicalConfig::from_preset(self.classical_preset()?);
        if !self.despeckle {
            classical.despeckle_max_area = 0;
        }
        let tile_size = self.tile_size.unwrap_or(256);
        let overlap = self.overlap.unwrap_or(16);
        let method = match self.method.as_str() {
            "original" => MethodChoice::Original,
            "classical" => MethodChoice::Classical,
            "onnx" => {
                let raw = self.model_path.as_deref().unwrap_or("").trim();
                if raw.is_empty() {
                    return Err("ONNX 方式ではローカルモデルファイルの指定が必要です".to_string());
                }
                let sha = self
                    .expected_sha256
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string);
                MethodChoice::Onnx {
                    model_path: PathBuf::from(raw),
                    expected_sha256: sha,
                    tile_size,
                    overlap,
                }
            }
            other => {
                return Err(format!(
                    "未対応の復元方式です: {other}（original / classical / onnx）"
                ))
            }
        };

        let opts = RestoreOptions {
            scale,
            method,
            region,
            background: if self.whiten_bg {
                BackgroundPolicy::WhitenPaper
            } else {
                BackgroundPolicy::KeepOriginal
            },
            classical,
            dpi: self.dpi,
            jpeg_quality: self.jpeg_quality,
            webp_quality: self.jpeg_quality,
            pages,
            ..RestoreOptions::default()
        };
        opts.validate().map_err(format_gui_error)?;
        Ok(opts)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ComparePreviewRequest {
    path: String,
    page: usize,
    left: GuiSideOptions,
    right: GuiSideOptions,
    include_mask: bool,
    #[serde(default)]
    include_diff: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SideRenderPayload {
    data_url: String,
    width: u32,
    height: u32,
    elapsed_ms: u64,
    text_pixel_ratio: Option<f32>,
    fallback_triggered: bool,
    fallback_reason: Option<String>,
}

#[derive(Debug, Clone)]
struct RenderedSide {
    image: Arc<RgbImage>,
    elapsed_ms: u64,
    text_pixel_ratio: Option<f32>,
    fallback_triggered: bool,
    fallback_reason: Option<String>,
    used_mask: Option<GrayImage>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ComparePreviewResponse {
    page: usize,
    width_pt: f32,
    height_pt: f32,
    left: SideRenderPayload,
    right: SideRenderPayload,
    mask_data_url: Option<String>,
    diff_data_url: Option<String>,
    diff_changed_ratio: Option<f32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportRequest {
    input_path: String,
    output_path: String,
    options: GuiSideOptions,
    single_page: Option<usize>,
}

fn format_gui_error(err: AppError) -> String {
    match err {
        AppError::InvalidInput(msg) => format!("入力または設定が不正です: {msg}"),
        AppError::UnsupportedFormat(msg) => format!("未対応のファイル形式です: {msg}"),
        AppError::UnsupportedPdf(msg) => format!("この PDF は読み込めません: {msg}"),
        AppError::Restoration(inner) => format!("復元処理に失敗しました: {inner}"),
        AppError::Io(e) => format!("ファイル入出力エラー: {e}"),
        AppError::Cancelled => "処理をキャンセルしました".to_string(),
    }
}

fn build_default_export_path(
    input: &Path,
    scale: ScaleMode,
    single_page: Option<usize>,
) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let scale_tag = match scale {
        ScaleMode::X1 => "1x",
        ScaleMode::X2 => "2x",
    };
    let ext = input
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "pdf".to_string());
    match single_page {
        Some(page) => parent.join(format!("{stem}-p{page:03}-{scale_tag}.png")),
        None if ext == "pdf" => parent.join(format!("{stem}-restored-{scale_tag}.pdf")),
        None => parent.join(format!("{stem}-restored-{scale_tag}.png")),
    }
}

fn encode_png_data_url(
    raw: &[u8],
    width: u32,
    height: u32,
    color: ExtendedColorType,
) -> Result<String, String> {
    let mut buf = Vec::new();
    {
        let mut cursor = Cursor::new(&mut buf);
        let encoder = image::codecs::png::PngEncoder::new(&mut cursor);
        encoder
            .write_image(raw, width, height, color)
            .map_err(|e| format!("プレビュー画像の PNG 変換に失敗しました: {e}"))?;
    }
    Ok(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(&buf)
    ))
}

#[cfg(test)]
fn decode_png_data_url(url: &str) -> Result<DynamicImage, String> {
    let encoded = url
        .strip_prefix("data:image/png;base64,")
        .ok_or_else(|| "プレビュー PNG data URL の形式が不正です".to_string())?;
    let bytes = BASE64_STANDARD
        .decode(encoded)
        .map_err(|e| format!("プレビュー PNG Base64 デコードに失敗しました: {e}"))?;
    image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .map_err(|e| format!("プレビュー PNG デコードに失敗しました: {e}"))
}

fn luma_norm(p: [u8; 3]) -> f32 {
    (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) / 255.0
}

fn diff_overlay_image(left: &RgbImage, right: &RgbImage) -> (RgbaImage, f32) {
    let (w, h) = left.dimensions();
    let owned_r;
    let r_rgb = if right.dimensions() == (w, h) {
        right
    } else {
        owned_r = resize(right, w, h, FilterType::Triangle);
        &owned_r
    };

    let mut overlay = RgbaImage::new(w, h);
    let mut changed = 0usize;
    let total = (w as usize) * (h as usize);
    for ((lp, rp), dst) in left.pixels().zip(r_rgb.pixels()).zip(overlay.pixels_mut()) {
        let dl = luma_norm(rp.0) - luma_norm(lp.0);
        if dl.abs() <= 0.025 {
            *dst = Rgba([0, 0, 0, 0]);
        } else {
            changed += 1;
            let alpha = ((dl.abs() * 3.5).clamp(0.25, 0.85) * 255.0).round() as u8;
            if dl < 0.0 {
                // Darkened ink (magenta).
                *dst = Rgba([220, 20, 120, alpha]);
            } else {
                // Whitened paper (cyan).
                *dst = Rgba([0, 165, 220, alpha]);
            }
        }
    }
    let ratio = if total == 0 {
        0.0
    } else {
        changed as f32 / total as f32
    };
    (overlay, ratio)
}

fn mask_to_rgba_overlay_png(mask: &GrayImage) -> Result<String, String> {
    let (w, h) = mask.dimensions();
    let mut overlay = RgbaImage::new(w, h);
    for (src, dst) in mask.pixels().zip(overlay.pixels_mut()) {
        let v = src[0];
        let alpha = if v == 0 {
            0
        } else {
            ((u16::from(v) * 140) / 255) as u8
        };
        *dst = Rgba([20, 155, 145, alpha]);
    }
    encode_png_data_url(overlay.as_raw(), w, h, ExtendedColorType::Rgba8)
}

fn side_payload(side: &RenderedSide) -> Result<SideRenderPayload, String> {
    Ok(SideRenderPayload {
        data_url: encode_png_data_url(
            side.image.as_raw(),
            side.image.width(),
            side.image.height(),
            ExtendedColorType::Rgb8,
        )?,
        width: side.image.width(),
        height: side.image.height(),
        elapsed_ms: side.elapsed_ms,
        text_pixel_ratio: side.text_pixel_ratio,
        fallback_triggered: side.fallback_triggered,
        fallback_reason: side.fallback_reason.clone(),
    })
}

fn get_document_cached(state: &AppState, path: &str) -> Result<CachedDocument, String> {
    let mut cache = state
        .document_cache
        .lock()
        .map_err(|_| "文書キャッシュロックに失敗しました".to_string())?;
    if let Some(hit) = cache.get(&path.to_string()) {
        return Ok(hit);
    }
    // Keep the cache lock while opening so concurrent previews for the same path
    // share one parsed document instead of racing duplicate parses.
    let opened = InputDocument::open(Path::new(path)).map_err(format_gui_error)?;
    let doc = Arc::new(Mutex::new(opened));
    cache.insert(path.to_string(), Arc::clone(&doc));
    Ok(doc)
}

fn load_page_cached(
    state: &AppState,
    path: &str,
    page: usize,
    dpi: f32,
) -> Result<PageCacheEntry, String> {
    let key = PageCacheKey {
        path: path.to_string(),
        page,
        dpi_bits: dpi.to_bits(),
    };
    {
        let mut cache = state
            .page_cache
            .lock()
            .map_err(|_| "内部キャッシュロックに失敗しました".to_string())?;
        if let Some(hit) = cache.get(&key) {
            return Ok(hit);
        }
    }
    let document = get_document_cached(state, path)?;
    let loaded = Arc::new({
        let guard = document
            .lock()
            .map_err(|_| "文書セッションのロックに失敗しました".to_string())?;
        guard
            .load_page(page, dpi, state.restorer.config().max_input_pixels)
            .map_err(format_gui_error)?
    });
    let mut cache = state
        .page_cache
        .lock()
        .map_err(|_| "内部キャッシュロックに失敗しました".to_string())?;
    cache.insert(key, Arc::clone(&loaded));
    Ok(loaded)
}

fn make_preview_cache_key(path: &str, page: usize, opts: &RestoreOptions) -> PreviewCacheKey {
    PreviewCacheKey {
        path: path.to_string(),
        page,
        options: PreviewOptionsKey::from(opts),
    }
}

fn render_side_cached(
    state: &AppState,
    path: &str,
    page: usize,
    img: &DynamicImage,
    gui_opts: &GuiSideOptions,
) -> Result<Arc<RenderedSide>, String> {
    let opts = gui_opts.to_restore_options(None)?;
    let key = make_preview_cache_key(path, page, &opts);
    {
        let mut cache = state
            .preview_cache
            .lock()
            .map_err(|_| "プレビューキャッシュロックに失敗しました".to_string())?;
        if let Some(hit) = cache.get(&key) {
            return Ok(hit);
        }
    }

    let preview = preview_page(&state.restorer, img, &opts, true).map_err(format_gui_error)?;
    let side = Arc::new(RenderedSide {
        image: Arc::new(preview.image.into_rgb8()),
        elapsed_ms: preview.elapsed_ms,
        text_pixel_ratio: preview.mask_stats.map(|s| s.text_pixel_ratio),
        fallback_triggered: preview.fallback_triggered,
        fallback_reason: preview.fallback_reason,
        used_mask: preview.mask,
    });

    let mut cache = state
        .preview_cache
        .lock()
        .map_err(|_| "プレビューキャッシュロックに失敗しました".to_string())?;
    cache.insert(key, Arc::clone(&side));
    Ok(side)
}

#[tauri::command]
fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
fn default_export_path(
    input_path: String,
    scale: String,
    single_page: Option<usize>,
) -> Result<String, String> {
    let mode = match scale.as_str() {
        "1x" => ScaleMode::X1,
        "2x" => ScaleMode::X2,
        other => return Err(format!("未対応の倍率です: {other}")),
    };
    Ok(
        build_default_export_path(Path::new(&input_path), mode, single_page)
            .to_string_lossy()
            .to_string(),
    )
}

#[tauri::command]
async fn inspect_document(
    state: State<'_, AppState>,
    path: String,
) -> Result<DocumentInfo, String> {
    let local_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let document = get_document_cached(&local_state, &path)?;
        let guard = document
            .lock()
            .map_err(|_| "文書セッションのロックに失敗しました".to_string())?;
        guard.info().map_err(format_gui_error)
    })
    .await
    .map_err(|e| format!("処理スレッドエラー: {e}"))?
}

fn run_render_comparison(
    state: &AppState,
    req: ComparePreviewRequest,
) -> Result<ComparePreviewResponse, String> {
    let left_loaded = load_page_cached(state, &req.path, req.page, req.left.dpi)?;
    let right_loaded = if req.right.dpi.to_bits() == req.left.dpi.to_bits() {
        Arc::clone(&left_loaded)
    } else {
        load_page_cached(state, &req.path, req.page, req.right.dpi)?
    };

    let left = render_side_cached(state, &req.path, req.page, &left_loaded.0, &req.left)?;
    let right = render_side_cached(state, &req.path, req.page, &right_loaded.0, &req.right)?;
    let mask_data_url = if req.include_mask {
        match right.used_mask.as_ref() {
            Some(mask) => Some(mask_to_rgba_overlay_png(mask)?),
            None => None,
        }
    } else {
        None
    };

    let (diff_data_url, diff_changed_ratio) = if req.include_diff {
        let (overlay, ratio) = diff_overlay_image(&left.image, &right.image);
        let url = encode_png_data_url(
            overlay.as_raw(),
            overlay.width(),
            overlay.height(),
            ExtendedColorType::Rgba8,
        )?;
        (Some(url), Some(ratio))
    } else {
        (None, None)
    };
    let left_payload = side_payload(&left)?;
    let right_payload = side_payload(&right)?;

    Ok(ComparePreviewResponse {
        page: req.page,
        width_pt: left_loaded.1.width_pt,
        height_pt: left_loaded.1.height_pt,
        left: left_payload,
        right: right_payload,
        mask_data_url,
        diff_data_url,
        diff_changed_ratio,
    })
}

#[tauri::command]
async fn render_comparison(
    state: State<'_, AppState>,
    req: ComparePreviewRequest,
) -> Result<ComparePreviewResponse, String> {
    let local_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || run_render_comparison(&local_state, req))
        .await
        .map_err(|e| format!("処理スレッドエラー: {e}"))?
}

#[tauri::command]
async fn export_document(
    app: AppHandle,
    state: State<'_, AppState>,
    req: ExportRequest,
) -> Result<RestoreSummary, String> {
    let pages_expr = req.single_page.map(|p| p.to_string());
    let opts = req.options.to_restore_options(pages_expr)?;
    let cancel_flag = Arc::clone(&state.cancel_flag);
    cancel_flag.store(false, Ordering::Relaxed);

    tauri::async_runtime::spawn_blocking(move || {
        restore_file(
            Path::new(&req.input_path),
            Path::new(&req.output_path),
            &opts,
            Some(&cancel_flag),
            |ev| {
                let _ = app.emit("doc-restoration://progress", &ev);
            },
        )
        .map_err(format_gui_error)
    })
    .await
    .map_err(|e| format!("処理スレッドエラー: {e}"))?
}

#[tauri::command]
fn cancel_export(state: State<'_, AppState>) {
    state.cancel_flag.store(true, Ordering::Relaxed);
}

#[tauri::command]
fn reveal_in_finder(
    #[cfg_attr(not(feature = "smoke"), allow(unused_variables))] app: AppHandle,
    path: &str,
) -> Result<(), String> {
    #[cfg(feature = "smoke")]
    if let Some(res) = smoke::record_reveal_if_active(&app, path) {
        return res;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", path])
            .spawn()
            .map_err(|e| format!("Finder を開けませんでした: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .args(["/select,", path])
            .spawn()
            .map_err(|e| format!("エクスプローラーを開けませんでした: {e}"))?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = path;
        Err("reveal_in_finder is only supported on macOS and Windows".to_string())
    }
}

fn main() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default());

    #[cfg(feature = "smoke")]
    let builder = {
        let smoke_state = smoke::SmokeState::init_from_env()
            .unwrap_or_else(|e| panic!("failed to initialize smoke mode: {e}"));
        smoke_state.spawn_watchdog();
        builder
            .manage(smoke_state)
            .on_page_load(|webview, payload| {
                smoke::on_page_load(webview, payload.event());
            })
            .invoke_handler(tauri::generate_handler![
                get_app_version,
                default_export_path,
                inspect_document,
                render_comparison,
                export_document,
                cancel_export,
                reveal_in_finder,
                smoke::smoke_get_config,
                smoke::smoke_emit_drag_drop,
                smoke::smoke_verify_outputs,
                smoke::smoke_finish,
            ])
    };

    #[cfg(not(feature = "smoke"))]
    let builder = builder.invoke_handler(tauri::generate_handler![
        get_app_version,
        default_export_path,
        inspect_document,
        render_comparison,
        export_document,
        cancel_export,
        reveal_in_finder,
    ]);

    builder
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| panic!("error while running doc-restoration GUI: {e}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Luma, Rgb};

    fn sample_side(scale: &str, method: &str, region: &str) -> GuiSideOptions {
        GuiSideOptions {
            scale: scale.to_string(),
            method: method.to_string(),
            strength: None,
            despeckle: true,
            whiten_bg: true,
            model_path: None,
            expected_sha256: None,
            region: region.to_string(),
            dpi: 150.0,
            jpeg_quality: 90,
            tile_size: Some(256),
            overlap: Some(16),
        }
    }

    #[test]
    fn gui_side_options_convert_valid_and_reject_invalid() {
        let mut valid_side = sample_side("2x", "classical", "text-first");
        valid_side.jpeg_quality = 77;
        let valid = valid_side
            .to_restore_options(None)
            .expect("valid classical 2x");
        assert_eq!(valid.scale, ScaleMode::X2);
        assert_eq!(valid.region, RegionChoice::TextFirst);
        assert_eq!(valid.jpeg_quality, 77);
        assert_eq!(
            valid.webp_quality, 77,
            "GUI shared quality field must set both JPEG and WebP quality"
        );

        let mut onnx = sample_side("1x", "onnx", "full-page");
        assert!(onnx.to_restore_options(None).is_err());
        onnx.model_path = Some("/tmp/model.onnx".to_string());
        assert!(onnx.to_restore_options(None).is_ok());

        assert!(sample_side("3x", "classical", "text-first")
            .to_restore_options(None)
            .is_err());
        let mut bad_dpi = sample_side("1x", "original", "full-page");
        bad_dpi.dpi = 5.0;
        assert!(bad_dpi.to_restore_options(None).is_err());
    }

    #[test]
    fn bounded_cache_evicts_oldest_entry_and_updates_lru() {
        let mut cache = BoundedCache::new(2, 100, |v: &i32| *v as usize);
        cache.insert("a", 1);
        cache.insert("b", 2);
        assert_eq!(cache.get(&"a"), Some(1)); // touch "a", so "b" is oldest
        cache.insert("c", 3);
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.get(&"b"), None);
        assert_eq!(cache.get(&"a"), Some(1));
        assert_eq!(cache.get(&"c"), Some(3));
    }

    #[test]
    fn bounded_cache_enforces_byte_budget() {
        let mut cache = BoundedCache::new(4, 10, |v: &i32| *v as usize);
        cache.insert("a", 6);
        cache.insert("b", 5); // evicts "a" (6 + 5 > 10)
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.get(&"a"), None);
        assert_eq!(cache.get(&"b"), Some(5));

        cache.insert("c", 6); // evicts "b"
        assert_eq!(cache.get(&"b"), None);
        assert_eq!(cache.total_bytes(), 6);

        cache.insert("too-big", 11); // single entry over budget must not be stored
        assert_eq!(cache.get(&"too-big"), None);
        assert_eq!(cache.total_bytes(), 6);
        assert!(cache.total_bytes() <= 10);

        // Overwriting an existing key replaces its weight atomically.
        cache.insert("c", 4);
        assert_eq!(cache.get(&"c"), Some(4));
        assert_eq!(cache.total_bytes(), 4);
    }

    #[test]
    fn cache_byte_weights_cover_image_mask_and_reason() {
        let page = Arc::new((
            DynamicImage::ImageRgb8(RgbImage::from_pixel(4, 2, Rgb([200, 200, 200]))),
            PageGeometry {
                width_pt: 4.0,
                height_pt: 2.0,
                rotation_deg: 0,
            },
        ));
        assert_eq!(page_entry_bytes(&page), 4 * 2 * 3);

        let side = Arc::new(RenderedSide {
            image: Arc::new(RgbImage::from_pixel(4, 2, Rgb([200, 200, 200]))),
            elapsed_ms: 1,
            text_pixel_ratio: Some(0.5),
            fallback_triggered: false,
            fallback_reason: Some("abc".to_string()),
            used_mask: Some(GrayImage::from_pixel(4, 2, Luma([0]))),
        });
        assert_eq!(rendered_side_bytes(&side), 4 * 2 * 3 + 4 * 2 + 3);
    }

    #[test]
    fn default_export_path_resolves_pdf_single_page_and_images() {
        assert_eq!(
            build_default_export_path(Path::new("/tmp/exam.pdf"), ScaleMode::X2, None),
            PathBuf::from("/tmp/exam-restored-2x.pdf")
        );
        assert_eq!(
            build_default_export_path(Path::new("/tmp/exam.pdf"), ScaleMode::X1, Some(3)),
            PathBuf::from("/tmp/exam-p003-1x.png")
        );
        assert_eq!(
            build_default_export_path(Path::new("/tmp/scan.jpg"), ScaleMode::X2, None),
            PathBuf::from("/tmp/scan-restored-2x.png")
        );
    }

    #[test]
    fn mask_overlay_encodes_valid_png_with_transparent_background() {
        let mut mask = GrayImage::from_pixel(4, 2, Luma([0]));
        mask.put_pixel(1, 0, Luma([255]));
        let url = mask_to_rgba_overlay_png(&mask).expect("overlay png");
        assert!(url.starts_with("data:image/png;base64,"));
        let raw = BASE64_STANDARD
            .decode(url.trim_start_matches("data:image/png;base64,"))
            .expect("valid base64");
        let img = image::load_from_memory_with_format(&raw, ImageFormat::Png)
            .expect("valid png")
            .to_rgba8();
        assert_eq!(img.get_pixel(0, 0).0[3], 0);
        assert!(img.get_pixel(1, 0).0[3] > 0);
    }

    fn write_synthetic_pdf(path: &Path, pages: usize, w: u32, h: u32) {
        test_support::write_synthetic_pdf(path, pages, w, h).expect("write synthetic pdf");
    }

    fn key_for_side(side: &GuiSideOptions) -> PreviewCacheKey {
        let opts = side.to_restore_options(None).expect("valid side options");
        make_preview_cache_key("exam.pdf", 1, &opts)
    }

    #[test]
    fn gui_side_options_support_classical_strength_presets_and_cache_keys() {
        let mut mild = sample_side("1x", "classical", "text-first");
        mild.strength = Some("mild".to_string());
        let mut standard = sample_side("1x", "classical", "text-first");
        standard.strength = Some("standard".to_string());
        let mut crisp = sample_side("1x", "classical", "text-first");
        crisp.strength = Some("crisp".to_string());
        assert_ne!(key_for_side(&mild), key_for_side(&standard));
        assert_ne!(key_for_side(&standard), key_for_side(&crisp));
        assert_eq!(key_for_side(&standard), key_for_side(&standard));

        let mut bad = sample_side("1x", "classical", "text-first");
        bad.strength = Some("ultra".to_string());
        assert!(bad.to_restore_options(None).is_err());

        let mut raw = sample_side("1x", "classical", "text-first");
        raw.strength = Some("standard".to_string());
        raw.despeckle = false;
        assert_ne!(key_for_side(&raw), key_for_side(&standard));
        assert_eq!(
            raw.to_restore_options(None)
                .expect("raw opts")
                .classical
                .despeckle_max_area,
            0
        );

        let mut no_white = sample_side("1x", "classical", "text-first");
        no_white.whiten_bg = false;
        assert_eq!(
            no_white
                .to_restore_options(None)
                .expect("no_white opts")
                .background,
            BackgroundPolicy::KeepOriginal
        );
        assert_eq!(
            standard
                .to_restore_options(None)
                .expect("standard opts")
                .background,
            BackgroundPolicy::WhitenPaper
        );
        assert_ne!(key_for_side(&standard), key_for_side(&no_white));
    }

    #[test]
    fn preview_cache_key_tracks_every_normalized_option_field() {
        let base = RestoreOptions::default();
        let base_key = make_preview_cache_key("exam.pdf", 1, &base);
        assert_eq!(
            base_key,
            make_preview_cache_key("exam.pdf", 1, &RestoreOptions::default())
        );

        let mut variants = Vec::new();
        let mut v = base.clone();
        v.scale = ScaleMode::X2;
        variants.push(v);
        let mut v = base.clone();
        v.method = MethodChoice::Original;
        variants.push(v);
        let mut v = base.clone();
        v.region = RegionChoice::FullPage;
        variants.push(v);
        let mut v = base.clone();
        v.background = BackgroundPolicy::KeepOriginal;
        variants.push(v);
        let mut v = base.clone();
        v.classical.whiten_strength = 0.1;
        variants.push(v);
        let mut v = base.clone();
        v.classical.darken_strength = 0.1;
        variants.push(v);
        let mut v = base.clone();
        v.classical.sharpen_amount = 0.1;
        variants.push(v);
        let mut v = base.clone();
        v.classical.noise_deadzone = 0.1;
        variants.push(v);
        let mut v = base.clone();
        v.classical.blur_radius = 3;
        variants.push(v);
        let mut v = base.clone();
        v.classical.despeckle_max_area = 0;
        variants.push(v);
        let mut v = base.clone();
        v.text_region.contrast_threshold = 0.1;
        variants.push(v);
        let mut v = base.clone();
        v.text_region.edge_threshold = 0.1;
        variants.push(v);
        let mut v = base.clone();
        v.text_region.chroma_threshold = 0.1;
        variants.push(v);
        let mut v = base.clone();
        v.text_region.dilate_radius = 1;
        variants.push(v);
        let mut v = base.clone();
        v.text_region.feather_radius = 1;
        variants.push(v);
        let mut v = base.clone();
        v.text_region.min_text_ratio = 0.01;
        variants.push(v);
        let mut v = base.clone();
        v.dpi = 300.0;
        variants.push(v);
        let mut v = base.clone();
        v.max_input_pixels = 1_000;
        variants.push(v);
        let mut v = base.clone();
        v.method = MethodChoice::Onnx {
            model_path: PathBuf::from("/tmp/a.onnx"),
            expected_sha256: None,
            tile_size: 256,
            overlap: 16,
        };
        variants.push(v.clone());
        if let MethodChoice::Onnx {
            expected_sha256, ..
        } = &mut v.method
        {
            *expected_sha256 = Some("a".repeat(64));
        }
        variants.push(v);
        let mut v = base.clone();
        v.method = MethodChoice::Onnx {
            model_path: PathBuf::from("/tmp/a.onnx"),
            expected_sha256: None,
            tile_size: 128,
            overlap: 16,
        };
        variants.push(v);
        let mut v = base.clone();
        v.method = MethodChoice::Onnx {
            model_path: PathBuf::from("/tmp/a.onnx"),
            expected_sha256: None,
            tile_size: 256,
            overlap: 8,
        };
        variants.push(v);
        for variant in &variants {
            assert_ne!(make_preview_cache_key("exam.pdf", 1, variant), base_key);
        }
        assert_ne!(
            make_preview_cache_key("exam.pdf", 1, &variants[0]),
            make_preview_cache_key("other.pdf", 1, &variants[0])
        );
        assert_ne!(
            make_preview_cache_key("exam.pdf", 1, &variants[0]),
            make_preview_cache_key("exam.pdf", 2, &variants[0])
        );
    }

    #[test]
    fn diff_overlay_reports_transparent_for_equal_and_highlights_changes() {
        use image::{Rgb, RgbImage};
        let a = RgbImage::from_pixel(4, 2, Rgb([200, 200, 200]));
        let (same_img, same_ratio) = diff_overlay_image(&a, &a);
        assert_eq!(same_ratio, 0.0);
        assert!(same_img.pixels().all(|p| p.0[3] == 0));

        let mut b = RgbImage::from_pixel(4, 2, Rgb([200, 200, 200]));
        b.put_pixel(0, 0, Rgb([60, 60, 60])); // darkened -> magenta
        b.put_pixel(1, 0, Rgb([250, 250, 250])); // whitened -> cyan
        let (diff_img, ratio) = diff_overlay_image(&a, &b);
        assert!((ratio - 0.25).abs() < 1e-6);
        assert!(diff_img.get_pixel(0, 0).0[0] > 180 && diff_img.get_pixel(0, 0).0[3] > 0);
        assert!(diff_img.get_pixel(1, 0).0[2] > 180 && diff_img.get_pixel(1, 0).0[3] > 0);
        assert_eq!(diff_img.get_pixel(2, 0).0[3], 0);

        // Different right-side dimensions are resized to the left image size.
        let wide = RgbImage::from_pixel(8, 4, Rgb([60, 60, 60]));
        let (resized_diff, ratio) = diff_overlay_image(&a, &wide);
        assert_eq!(resized_diff.dimensions(), (4, 2));
        assert!(ratio > 0.0);
    }

    #[test]
    fn document_cache_reuses_session_for_same_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf_path = dir.path().join("session.pdf");
        write_synthetic_pdf(&pdf_path, 2, 240, 320);
        let state = AppState::default();
        let path = pdf_path.to_string_lossy().to_string();
        let first = get_document_cached(&state, &path).expect("first document");
        let second = get_document_cached(&state, &path).expect("cached document");
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(state.document_cache.lock().expect("lock").len(), 1);
        let second_page = second
            .lock()
            .expect("lock")
            .load_page(2, 150.0, 25_000_000)
            .expect("load page 2");
        assert_eq!((second_page.0.width(), second_page.0.height()), (240, 320));
    }

    #[test]
    fn preview_cache_reuses_shared_rendered_side() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf_path = dir.path().join("cache.pdf");
        write_synthetic_pdf(&pdf_path, 1, 240, 320);
        let state = AppState::default();
        let path = pdf_path.to_string_lossy().to_string();
        let opts = sample_side("1x", "classical", "text-first");
        let loaded = load_page_cached(&state, &path, 1, opts.dpi).expect("load page");
        let first = render_side_cached(&state, &path, 1, &loaded.0, &opts).expect("first side");
        let second = render_side_cached(&state, &path, 1, &loaded.0, &opts).expect("cached side");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(Arc::ptr_eq(&first.image, &second.image));
    }

    #[test]
    fn render_comparison_include_diff_returns_overlay_without_decoding_data_urls() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf_path = dir.path().join("diff.pdf");
        write_synthetic_pdf(&pdf_path, 1, 240, 320);
        let state = AppState::default();
        let resp = run_render_comparison(
            &state,
            ComparePreviewRequest {
                path: pdf_path.to_string_lossy().to_string(),
                page: 1,
                left: sample_side("1x", "original", "text-first"),
                right: sample_side("1x", "classical", "text-first"),
                include_mask: false,
                include_diff: true,
            },
        )
        .expect("diff preview");
        let ratio = resp.diff_changed_ratio.expect("ratio");
        assert!(ratio > 0.0);
        let url = resp.diff_data_url.expect("diff url");
        let diff = decode_png_data_url(&url).expect("decode diff").to_rgba8();
        assert_eq!(diff.dimensions(), (resp.left.width, resp.left.height));
        assert!(diff.pixels().any(|p| p.0[3] > 0));
    }

    #[test]
    fn ipc_json_contract_matches_frontend_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf_path = dir.path().join("exam.pdf");
        let out_pdf = dir.path().join("exam-out.pdf");
        write_synthetic_pdf(&pdf_path, 2, 240, 320);

        let info = InputDocument::open(&pdf_path)
            .expect("open")
            .info()
            .expect("inspect");
        let info_json = serde_json::to_value(&info).expect("info json");
        assert!(info_json.get("page_count").is_some());
        assert!(info_json.get("pageCount").is_none());

        let state = AppState::default();
        let preview = run_render_comparison(
            &state,
            ComparePreviewRequest {
                path: pdf_path.to_string_lossy().to_string(),
                page: 1,
                left: sample_side("1x", "original", "text-first"),
                right: sample_side("2x", "classical", "text-first"),
                include_mask: true,
                include_diff: true,
            },
        )
        .expect("render comparison");
        let preview_json = serde_json::to_value(&preview).expect("preview json");
        assert!(preview_json.get("widthPt").is_some());
        assert!(preview_json.get("heightPt").is_some());
        assert!(preview_json.get("maskDataUrl").is_some());
        assert!(preview_json.get("diffDataUrl").is_some());
        assert!(preview_json.get("diffChangedRatio").is_some());

        let opts = sample_side("2x", "classical", "text-first")
            .to_restore_options(None)
            .expect("opts");
        let mut progress_events = Vec::new();
        let summary = restore_file(&pdf_path, &out_pdf, &opts, None, |ev| {
            progress_events.push(ev);
        })
        .expect("restore");
        let summary_json = serde_json::to_value(&summary).expect("summary json");
        for key in ["output_path", "processed_pages", "elapsed_ms"] {
            assert!(
                summary_json.get(key).is_some(),
                "missing summary key: {key}"
            );
        }
        assert!(summary_json.get("outputPath").is_none());
        assert!(summary_json.get("processedPages").is_none());
        assert!(summary_json.get("elapsedMs").is_none());

        let ev_json = serde_json::to_value(&progress_events[0]).expect("progress json");
        for key in ["current_page", "total_pages", "phase"] {
            assert!(ev_json.get(key).is_some(), "missing progress key: {key}");
        }

        let app_js = include_str!("../../dist/app.js");
        for expected in [
            "summary.output_path",
            "summary.processed_pages",
            "summary.elapsed_ms",
            "info.page_count",
            "p.current_page",
            "p.total_pages",
        ] {
            assert!(
                app_js.contains(expected),
                "app.js must reference `{expected}`"
            );
        }
        for forbidden in [
            "summary.outputPath",
            "summary.processedPages",
            "summary.elapsedMs",
            "info.pageCount",
        ] {
            assert!(
                !app_js.contains(forbidden),
                "app.js must not reference `{forbidden}`"
            );
        }
    }

    #[test]
    fn render_comparison_1x_vs_2x_and_mask_overlay_end_to_end() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf_path = dir.path().join("exam_2p.pdf");
        write_synthetic_pdf(&pdf_path, 2, 240, 320);

        let state = AppState::default();
        let req = ComparePreviewRequest {
            path: pdf_path.to_string_lossy().to_string(),
            page: 1,
            left: sample_side("1x", "original", "text-first"),
            right: sample_side("2x", "classical", "text-first"),
            include_mask: true,
            include_diff: false,
        };
        let first = run_render_comparison(&state, req.clone()).expect("first preview");
        assert!((first.width_pt - 595.28).abs() < 0.5);
        assert!((first.height_pt - 841.89).abs() < 0.5);
        assert_eq!(first.right.width, first.left.width * 2);
        assert_eq!(first.right.height, first.left.height * 2);
        assert!(!first.right.fallback_triggered);
        assert!(first.right.text_pixel_ratio.unwrap_or(0.0) > 0.0);

        let mask_url = first.mask_data_url.expect("mask url");
        let mask_raw = BASE64_STANDARD
            .decode(mask_url.trim_start_matches("data:image/png;base64,"))
            .expect("mask base64");
        let mask_img = image::load_from_memory_with_format(&mask_raw, ImageFormat::Png)
            .expect("mask png")
            .to_rgba8();
        assert!(mask_img.pixels().any(|p| p.0[3] > 0));

        let second = run_render_comparison(&state, req).expect("cached preview");
        assert_eq!(second.right.width, first.right.width);
        assert_eq!(second.right.height, first.right.height);
        assert_eq!(state.page_cache.lock().expect("lock").len(), 1);
        assert_eq!(state.preview_cache.lock().expect("lock").len(), 2);
    }

    #[test]
    fn render_comparison_full_page_has_no_mask_overlay() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf_path = dir.path().join("exam_full.pdf");
        write_synthetic_pdf(&pdf_path, 1, 240, 320);

        let state = AppState::default();
        let resp = run_render_comparison(
            &state,
            ComparePreviewRequest {
                path: pdf_path.to_string_lossy().to_string(),
                page: 1,
                left: sample_side("1x", "original", "full-page"),
                right: sample_side("1x", "classical", "full-page"),
                include_mask: true,
                include_diff: false,
            },
        )
        .expect("full-page preview");
        assert!(
            resp.mask_data_url.is_none(),
            "full-page mode must not advertise a blend mask"
        );
    }

    #[test]
    fn export_cancellation_leaves_no_partial_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf_path = dir.path().join("cancel.pdf");
        let out_pdf = dir.path().join("cancel-out.pdf");
        write_synthetic_pdf(&pdf_path, 4, 240, 320);

        let opts = sample_side("2x", "classical", "text-first")
            .to_restore_options(None)
            .expect("opts");
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let flag_ref = Arc::clone(&cancel_flag);
        let res = restore_file(&pdf_path, &out_pdf, &opts, Some(&cancel_flag), |_ev| {
            flag_ref.store(true, Ordering::Relaxed);
        });
        assert!(matches!(res, Err(AppError::Cancelled)));
        assert!(!out_pdf.exists());
    }
}
