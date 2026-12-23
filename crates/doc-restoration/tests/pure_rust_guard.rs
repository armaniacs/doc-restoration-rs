use std::fs;
use std::path::{Path, PathBuf};

use doc_restoration::ModelManifest;

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn find_workspace_root() -> Option<PathBuf> {
    let dir = manifest_dir();
    let parent = dir.parent()?;
    if parent.file_name().and_then(|n| n.to_str()) == Some("crates") {
        let root = parent.parent()?;
        if root.join("Cargo.lock").is_file() {
            return Some(root.to_path_buf());
        }
    }
    None
}

fn find_lockfile() -> Option<PathBuf> {
    let local = manifest_dir().join("Cargo.lock");
    if local.is_file() {
        return Some(local);
    }
    find_workspace_root().map(|root| root.join("Cargo.lock"))
}

#[test]
fn cargo_lock_contains_no_native_inference_runtimes() {
    let Some(lock_path) = find_lockfile() else {
        return;
    };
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
    let manifest_path = manifest_dir().join("Cargo.toml");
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

#[test]
fn crate_legal_files_exist_and_match_workspace_root() {
    let legal_files = ["LICENSE-MIT", "LICENSE-APACHE", "NOTICE"];
    let dir = manifest_dir();
    let ws_root = find_workspace_root();
    for name in legal_files {
        let local = dir.join(name);
        assert!(
            local.is_file(),
            "missing legal file in crate root: {}",
            local.display()
        );
        if let Some(ref root) = ws_root {
            let root_file: PathBuf = root.join(name);
            assert_eq!(
                fs::read(Path::new(&local)).expect("read local legal file"),
                fs::read(Path::new(&root_file)).expect("read workspace legal file"),
                "legal file {name} differs between crate root and workspace root"
            );
        }
    }
}

#[test]
fn official_manifest_entries_are_rights_clean_and_valid() {
    let manifest = ModelManifest::official().expect("official manifest must parse and validate");
    assert_eq!(manifest.models.len(), 3);
    for entry in &manifest.models {
        assert_eq!(entry.license, "MIT OR Apache-2.0");
        assert!(entry.url.starts_with("https://"));
        assert_eq!(entry.sha256.len(), 64);
    }
}
