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
use doc_restoration::{Restorer, RestorerConfig, ScaleMode};
use doc_restoration_cli::{
    inspect_input, load_page, preview_page, restore_file, AppError, DocumentInfo, MethodChoice,
    PageGeometry, RegionChoice, RestoreOptions, RestoreSummary,
};
use image::{DynamicImage, GrayImage, ImageFormat, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

const PAGE_CACHE_LIMIT: usize = 8;
const PREVIEW_CACHE_LIMIT: usize = 12;

#[derive(Debug)]
struct BoundedCache<K, V> {
    cap: usize,
    order: VecDeque<K>,
    entries: HashMap<K, V>,
}

impl<K: Eq + Hash + Clone, V: Clone> BoundedCache<K, V> {
    fn new(cap: usize) -> Self {
        Self {
            cap: cap.max(1),
            order: VecDeque::new(),
            entries: HashMap::new(),
        }
    }

    fn get(&mut self, key: &K) -> Option<V> {
        let val = self.entries.get(key)?.clone();
        self.touch(key);
        Some(val)
    }

    fn insert(&mut self, key: K, val: V) {
        if self.entries.contains_key(&key) {
            self.entries.insert(key.clone(), val);
            self.touch(&key);
            return;
        }
        while self.entries.len() >= self.cap {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(key.clone());
        self.entries.insert(key, val);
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
    dpi_bits: u32,
    scale: u8,
    method_key: String,
    region_key: String,
}

struct AppState {
    restorer: Arc<Restorer>,
    page_cache: Arc<Mutex<BoundedCache<PageCacheKey, (DynamicImage, PageGeometry)>>>,
    preview_cache: Arc<Mutex<BoundedCache<PreviewCacheKey, SideRenderPayload>>>,
    cancel_flag: Arc<AtomicBool>,
}

impl Default for AppState {
    fn default() -> Self {
        let restorer = Restorer::new(RestorerConfig::default())
            .unwrap_or_else(|e| panic!("failed to initialize Restorer: {e}"));
        Self {
            restorer: Arc::new(restorer),
            page_cache: Arc::new(Mutex::new(BoundedCache::new(PAGE_CACHE_LIMIT))),
            preview_cache: Arc::new(Mutex::new(BoundedCache::new(PREVIEW_CACHE_LIMIT))),
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GuiSideOptions {
    scale: String,
    method: String,
    model_path: Option<String>,
    expected_sha256: Option<String>,
    region: String,
    dpi: f32,
    jpeg_quality: u8,
    tile_size: Option<usize>,
    overlap: Option<usize>,
}

impl GuiSideOptions {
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
            dpi: self.dpi,
            jpeg_quality: self.jpeg_quality,
            pages,
            ..RestoreOptions::default()
        };
        opts.validate().map_err(format_gui_error)?;
        Ok(opts)
    }

    fn cache_method_key(&self) -> String {
        match self.method.as_str() {
            "onnx" => format!(
                "onnx:{}:{}:{}:{}",
                self.model_path.as_deref().unwrap_or(""),
                self.expected_sha256.as_deref().unwrap_or(""),
                self.tile_size.unwrap_or(256),
                self.overlap.unwrap_or(16),
            ),
            other => other.to_string(),
        }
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ComparePreviewResponse {
    page: usize,
    width_pt: f32,
    height_pt: f32,
    left: SideRenderPayload,
    right: SideRenderPayload,
    mask_data_url: Option<String>,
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

fn encode_png_data_url(rgba_or_rgb: &DynamicImage) -> Result<String, String> {
    let mut buf = Vec::new();
    let mut cursor = Cursor::new(&mut buf);
    rgba_or_rgb
        .write_to(&mut cursor, ImageFormat::Png)
        .map_err(|e| format!("プレビュー画像の PNG 変換に失敗しました: {e}"))?;
    Ok(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(&buf)
    ))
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
    encode_png_data_url(&DynamicImage::ImageRgba8(overlay))
}

fn load_page_cached(
    state: &AppState,
    path: &str,
    page: usize,
    dpi: f32,
) -> Result<(DynamicImage, PageGeometry), String> {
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
    let loaded = load_page(
        Path::new(path),
        page,
        dpi,
        state.restorer.config().max_input_pixels,
    )
    .map_err(format_gui_error)?;
    let mut cache = state
        .page_cache
        .lock()
        .map_err(|_| "内部キャッシュロックに失敗しました".to_string())?;
    cache.insert(key, loaded.clone());
    Ok(loaded)
}

fn render_side_cached(
    state: &AppState,
    path: &str,
    page: usize,
    img: &DynamicImage,
    gui_opts: &GuiSideOptions,
) -> Result<SideRenderPayload, String> {
    let opts = gui_opts.to_restore_options(None)?;
    let key = PreviewCacheKey {
        path: path.to_string(),
        page,
        dpi_bits: gui_opts.dpi.to_bits(),
        scale: opts.scale.factor() as u8,
        method_key: gui_opts.cache_method_key(),
        region_key: gui_opts.region.clone(),
    };
    {
        let mut cache = state
            .preview_cache
            .lock()
            .map_err(|_| "プレビューキャッシュロックに失敗しました".to_string())?;
        if let Some(hit) = cache.get(&key) {
            return Ok(hit);
        }
    }

    let preview = preview_page(&state.restorer, img, &opts, false).map_err(format_gui_error)?;
    let payload = SideRenderPayload {
        data_url: encode_png_data_url(&preview.image)?,
        width: preview.image.width(),
        height: preview.image.height(),
        elapsed_ms: preview.elapsed_ms,
        text_pixel_ratio: preview.mask_stats.map(|s| s.text_pixel_ratio),
        fallback_triggered: preview.fallback_triggered,
        fallback_reason: preview.fallback_reason,
    };

    let mut cache = state
        .preview_cache
        .lock()
        .map_err(|_| "プレビューキャッシュロックに失敗しました".to_string())?;
    cache.insert(key, payload.clone());
    Ok(payload)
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
async fn inspect_document(path: String) -> Result<DocumentInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        inspect_input(Path::new(&path)).map_err(format_gui_error)
    })
    .await
    .map_err(|e| format!("処理スレッドエラー: {e}"))?
}

#[tauri::command]
async fn render_comparison(
    state: State<'_, AppState>,
    req: ComparePreviewRequest,
) -> Result<ComparePreviewResponse, String> {
    let restorer = Arc::clone(&state.restorer);
    let page_cache = Arc::clone(&state.page_cache);
    let preview_cache = Arc::clone(&state.preview_cache);
    let cancel_flag = Arc::clone(&state.cancel_flag);
    tauri::async_runtime::spawn_blocking(move || {
        let local_state = AppState {
            restorer,
            page_cache,
            preview_cache,
            cancel_flag,
        };
        let (left_img, left_geom) =
            load_page_cached(&local_state, &req.path, req.page, req.left.dpi)?;
        let (right_img, _right_geom) = if req.right.dpi.to_bits() == req.left.dpi.to_bits() {
            (left_img.clone(), left_geom)
        } else {
            load_page_cached(&local_state, &req.path, req.page, req.right.dpi)?
        };

        let left = render_side_cached(&local_state, &req.path, req.page, &left_img, &req.left)?;
        let right = render_side_cached(&local_state, &req.path, req.page, &right_img, &req.right)?;
        let mask_data_url = if req.include_mask {
            let right_opts = req.right.to_restore_options(None)?;
            let mask = local_state
                .restorer
                .estimate_text_mask(&right_img, &right_opts.text_region)
                .map_err(|e| format!("文字マスク生成に失敗しました: {e}"))?;
            Some(mask_to_rgba_overlay_png(&mask)?)
        } else {
            None
        };

        Ok(ComparePreviewResponse {
            page: req.page,
            width_pt: left_geom.width_pt,
            height_pt: left_geom.height_pt,
            left,
            right,
            mask_data_url,
        })
    })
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
fn reveal_in_finder(path: &str) -> Result<(), String> {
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
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_app_version,
            default_export_path,
            inspect_document,
            render_comparison,
            export_document,
            cancel_export,
            reveal_in_finder,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| panic!("error while running doc-restoration GUI: {e}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    fn sample_side(scale: &str, method: &str, region: &str) -> GuiSideOptions {
        GuiSideOptions {
            scale: scale.to_string(),
            method: method.to_string(),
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
        let valid = sample_side("2x", "classical", "text-first")
            .to_restore_options(None)
            .expect("valid classical 2x");
        assert_eq!(valid.scale, ScaleMode::X2);
        assert_eq!(valid.region, RegionChoice::TextFirst);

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
        let mut cache = BoundedCache::new(2);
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
}
