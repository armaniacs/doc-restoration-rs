use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use doc_restoration_cli::inspect_input;
use serde::{Deserialize, Serialize};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, State, Webview};

const SMOKE_ENV: &str = "DOC_RESTORATION_SMOKE_REPORT";
// 90s was calibrated on a quiet machine: the whole run takes ~16s there, but
// under ambient CPU load (background builds/benchmarks or busy system
// processes) the WKWebView start-up plus driver injection alone can exceed
// 90s and only the watchdog check lands in the report. A real hang never
// completes regardless of the limit, so a generous 300s keeps hang detection
// while tolerating loaded machines.
const WATCHDOG_TIMEOUT_SECS: u64 = 300;

static SMOKE_START: OnceLock<Instant> = OnceLock::new();

/// Timestamped progress trace to stderr. A watchdog-only report gives no hint
/// where a run stalled; these milestones make the pre-driver phase observable
/// (added while diagnosing the load-dependent smoke timeouts of 12/29).
pub fn milestone(label: &str) {
    let start = SMOKE_START.get_or_init(Instant::now);
    eprintln!(
        "[smoke-milestone] t+{:.1}s {label}",
        start.elapsed().as_secs_f32()
    );
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SmokeConfig {
    pub exam_pdf: String,
    pub cancel_pdf: String,
    pub corrupt_pdf: String,
    pub out_page_png: String,
    pub out_full_pdf: String,
    pub out_cancel_pdf: String,
    pub missing_model_onnx: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmokeCheckResult {
    pub name: String,
    pub passed: bool,
    pub detail: String,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmokeReport {
    pub passed: bool,
    pub checks: Vec<SmokeCheckResult>,
    pub total_elapsed_ms: u64,
}

pub struct SmokeState {
    report_path: Option<PathBuf>,
    temp_dir: Option<PathBuf>,
    config: Option<SmokeConfig>,
    revealed_paths: Arc<Mutex<Vec<String>>>,
    started: AtomicBool,
}

fn write_report_file(path: &Path, report: &SmokeReport) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create report directory: {e}"))?;
        }
    }
    let json = serde_json::to_string_pretty(report)
        .map_err(|e| format!("failed to serialize smoke report: {e}"))?;
    fs::write(path, json).map_err(|e| format!("failed to write smoke report: {e}"))
}

fn print_report_summary(report: &SmokeReport) {
    for c in &report.checks {
        let tag = if c.passed { "PASS" } else { "FAIL" };
        println!(
            "[smoke] {tag} {} ({} ms): {}",
            c.name, c.elapsed_ms, c.detail
        );
    }
    let overall = if report.passed { "PASS" } else { "FAIL" };
    println!(
        "[smoke] OVERALL {overall} ({} checks, {} ms)",
        report.checks.len(),
        report.total_elapsed_ms
    );
}

impl SmokeState {
    pub fn init_from_env() -> Result<Self, String> {
        let raw_path = match std::env::var_os(SMOKE_ENV) {
            Some(v) if !v.is_empty() => PathBuf::from(v),
            _ => {
                return Ok(Self {
                    report_path: None,
                    temp_dir: None,
                    config: None,
                    revealed_paths: Arc::new(Mutex::new(Vec::new())),
                    started: AtomicBool::new(false),
                });
            }
        };

        let temp_dir =
            std::env::temp_dir().join(format!("doc-restoration-smoke-{}", std::process::id()));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir)
            .map_err(|e| format!("failed to create smoke temp dir: {e}"))?;

        let exam_pdf = temp_dir.join("synthetic_exam_2p.pdf");
        let cancel_pdf = temp_dir.join("synthetic_cancel_8p.pdf");
        let corrupt_pdf = temp_dir.join("corrupt.pdf");
        let out_page_png = temp_dir.join("out_page.png");
        let out_full_pdf = temp_dir.join("out_full_2x.pdf");
        let out_cancel_pdf = temp_dir.join("out_cancel.pdf");
        let missing_model_onnx = temp_dir.join("missing_model.onnx");

        crate::test_support::write_synthetic_pdf(&exam_pdf, 2, 595, 842)?;
        crate::test_support::write_synthetic_pdf(&cancel_pdf, 8, 800, 1130)?;
        fs::write(&corrupt_pdf, b"%PDF-1.4\ncorrupt-payload")
            .map_err(|e| format!("failed to write corrupt pdf: {e}"))?;

        let config = SmokeConfig {
            exam_pdf: exam_pdf.to_string_lossy().to_string(),
            cancel_pdf: cancel_pdf.to_string_lossy().to_string(),
            corrupt_pdf: corrupt_pdf.to_string_lossy().to_string(),
            out_page_png: out_page_png.to_string_lossy().to_string(),
            out_full_pdf: out_full_pdf.to_string_lossy().to_string(),
            out_cancel_pdf: out_cancel_pdf.to_string_lossy().to_string(),
            missing_model_onnx: missing_model_onnx.to_string_lossy().to_string(),
        };

        milestone("init done (synthetic fixtures written)");

        Ok(Self {
            report_path: Some(raw_path),
            temp_dir: Some(temp_dir),
            config: Some(config),
            revealed_paths: Arc::new(Mutex::new(Vec::new())),
            started: AtomicBool::new(false),
        })
    }

    pub fn is_active(&self) -> bool {
        self.report_path.is_some()
    }

    pub fn spawn_watchdog(&self) {
        let Some(report_path) = self.report_path.clone() else {
            return;
        };
        let temp_dir = self.temp_dir.clone();
        milestone("watchdog armed");
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(WATCHDOG_TIMEOUT_SECS));
            let report = SmokeReport {
                passed: false,
                checks: vec![SmokeCheckResult {
                    name: "watchdog".to_string(),
                    passed: false,
                    detail: format!("smoke timed out after {WATCHDOG_TIMEOUT_SECS}s"),
                    elapsed_ms: WATCHDOG_TIMEOUT_SECS * 1000,
                }],
                total_elapsed_ms: WATCHDOG_TIMEOUT_SECS * 1000,
            };
            let _ = write_report_file(&report_path, &report);
            print_report_summary(&report);
            if let Some(dir) = temp_dir {
                let _ = fs::remove_dir_all(dir);
            }
            std::process::exit(2);
        });
    }
}

pub fn record_reveal_if_active(app: &AppHandle, path: &str) -> Option<Result<(), String>> {
    let state = app.try_state::<SmokeState>()?;
    if !state.is_active() {
        return None;
    }
    if !Path::new(path).is_file() {
        return Some(Err(format!("reveal target does not exist: {path}")));
    }
    let mut paths = match state.revealed_paths.lock() {
        Ok(guard) => guard,
        Err(_) => return Some(Err("failed to lock revealed_paths".to_string())),
    };
    paths.push(path.to_string());
    Some(Ok(()))
}

pub fn on_page_load(webview: &Webview, event: PageLoadEvent) {
    if matches!(event, PageLoadEvent::Finished) {
        milestone("page load Finished");
    } else {
        milestone("page load Started");
    }
    if !matches!(event, PageLoadEvent::Finished) {
        return;
    }
    let app = webview.app_handle();
    let Some(state) = app.try_state::<SmokeState>() else {
        return;
    };
    if !state.is_active() || state.started.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Err(err) = webview.eval(include_str!("smoke_driver.js")) {
        eprintln!("[smoke] failed to inject smoke_driver.js: {err}");
        if let Some(report_path) = state.report_path.as_deref() {
            let report = SmokeReport {
                passed: false,
                checks: vec![SmokeCheckResult {
                    name: "inject_driver".to_string(),
                    passed: false,
                    detail: err.to_string(),
                    elapsed_ms: 0,
                }],
                total_elapsed_ms: 0,
            };
            let _ = write_report_file(report_path, &report);
        }
        if let Some(dir) = state.temp_dir.as_deref() {
            let _ = fs::remove_dir_all(dir);
        }
        app.exit(1);
    }
    milestone("driver injected");
}

#[tauri::command]
pub fn smoke_get_config(state: State<'_, SmokeState>) -> Result<SmokeConfig, String> {
    state
        .config
        .clone()
        .ok_or_else(|| "smoke mode is not active".to_string())
}

#[tauri::command]
pub fn smoke_emit_drag_drop(app: AppHandle, path: String) -> Result<(), String> {
    app.emit("tauri://drag-drop", serde_json::json!({ "paths": [path] }))
        .map_err(|e| format!("failed to emit drag-drop event: {e}"))
}

#[tauri::command]
pub fn smoke_verify_outputs(state: State<'_, SmokeState>) -> Result<serde_json::Value, String> {
    let cfg = state
        .config
        .as_ref()
        .ok_or_else(|| "smoke mode is not active".to_string())?;

    let out_page = Path::new(&cfg.out_page_png);
    if !out_page.is_file() {
        return Err(format!("missing out_page.png: {}", out_page.display()));
    }
    let page_dims =
        image::image_dimensions(out_page).map_err(|e| format!("invalid out_page.png: {e}"))?;
    if page_dims != (1190, 1684) {
        return Err(format!(
            "unexpected out_page.png dims: {page_dims:?} (expected (1190, 1684))"
        ));
    }

    let out_pdf = Path::new(&cfg.out_full_pdf);
    if !out_pdf.is_file() {
        return Err(format!("missing out_full_2x.pdf: {}", out_pdf.display()));
    }
    let info = inspect_input(out_pdf).map_err(|e| format!("invalid out_full_2x.pdf: {e}"))?;
    if info.page_count != 2 {
        return Err(format!(
            "unexpected out_full_2x.pdf page_count: {} (expected 2)",
            info.page_count
        ));
    }
    for page in &info.pages {
        if (page.width_pt - 595.28).abs() > 1.0 || (page.height_pt - 841.89).abs() > 1.0 {
            return Err(format!(
                "page {} MediaBox mismatch: {}x{} pt",
                page.page_number, page.width_pt, page.height_pt
            ));
        }
        if page.embedded_image_size != Some((1190, 1684)) {
            return Err(format!(
                "page {} embedded image size mismatch: {:?} (expected Some((1190, 1684)))",
                page.page_number, page.embedded_image_size
            ));
        }
    }

    let out_cancel = Path::new(&cfg.out_cancel_pdf);
    if out_cancel.exists() {
        return Err(format!(
            "partial output remained after cancellation: {}",
            out_cancel.display()
        ));
    }

    let revealed = state
        .revealed_paths
        .lock()
        .map_err(|_| "failed to lock revealed_paths".to_string())?
        .clone();
    if !revealed.contains(&cfg.out_page_png) || !revealed.contains(&cfg.out_full_pdf) {
        return Err(format!(
            "revealed_paths missing expected files: {revealed:?}"
        ));
    }

    Ok(serde_json::json!({
        "outPageDims": [page_dims.0, page_dims.1],
        "outFullPages": info.page_count,
        "outFullWidthPt": info.pages[0].width_pt,
        "outFullHeightPt": info.pages[0].height_pt,
        "outFullEmbeddedDims": info.pages[0].embedded_image_size,
        "cancelFileAbsent": true,
        "revealedCount": revealed.len(),
    }))
}

#[tauri::command]
pub fn smoke_finish(
    app: AppHandle,
    state: State<'_, SmokeState>,
    report: SmokeReport,
) -> Result<(), String> {
    if let Some(report_path) = state.report_path.as_deref() {
        write_report_file(report_path, &report)?;
    }
    print_report_summary(&report);
    if let Some(dir) = state.temp_dir.as_deref() {
        let _ = fs::remove_dir_all(dir);
    }
    let code = if report.passed { 0 } else { 1 };
    app.exit(code);
    Ok(())
}
