use std::fs;
use std::path::PathBuf;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn cargo_lock_contains_no_native_inference_runtimes() {
    let lock_path = workspace_root().join("Cargo.lock");
    let content = fs::read_to_string(&lock_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", lock_path.display()));
    let forbidden = [
        "name = \"ort\"",
        "name = \"ort-sys\"",
        "name = \"onnxruntime\"",
        "name = \"onnxruntime-sys\"",
        "name = \"opencv\"",
        "name = \"pdfium-render\"",
    ];
    for needle in forbidden {
        assert!(
            !content.contains(needle),
            "forbidden dependency found in Cargo.lock: {needle}"
        );
    }
}

#[test]
fn core_crate_has_no_pdf_cli_gui_or_pdfukei_dependencies() {
    let manifest_path = workspace_root().join("crates/doc-restoration/Cargo.toml");
    let content = fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));
    let forbidden = ["pdfukei", "lopdf", "hayro", "clap", "tauri", "pdfium"];
    for needle in forbidden {
        assert!(
            !content.contains(needle),
            "forbidden crate reference found in core Cargo.toml: {needle}"
        );
    }
}
