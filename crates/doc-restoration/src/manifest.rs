use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use semver::Version;
use serde::{Deserialize, Serialize};

use crate::error::RestorationError;
use crate::onnx::compute_sha256_hex;
use crate::types::{ModelSource, ModelSpec, ScaleMode};

/// Current schema version for `ModelManifest`.
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

/// Embedded metadata-only manifest for officially distributed v0.1.0 ONNX models.
///
/// This JSON contains no model weights and performs no network requests.
pub const OFFICIAL_MANIFEST_JSON: &str = include_str!("../manifest.json");

/// Metadata catalog describing separately distributed ONNX restoration models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelManifest {
    pub schema_version: u32,
    pub release_tag: String,
    pub crate_name: String,
    pub models: Vec<ModelEntry>,
}

/// Metadata entry for a single separately distributed ONNX model asset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub filename: String,
    pub scale: ScaleMode,
    pub tile_size: usize,
    pub overlap: usize,
    pub opset: u32,
    pub size_bytes: u64,
    pub sha256: String,
    pub license: String,
    pub min_crate_version: String,
    pub recommended_region: String,
    pub url: String,
    pub provenance: String,
}

impl ModelManifest {
    /// Parses and validates the embedded official manifest bundled with this crate version.
    pub fn official() -> Result<Self, RestorationError> {
        Self::from_json_str(OFFICIAL_MANIFEST_JSON)
    }

    /// Parses and validates a model manifest from a JSON string.
    pub fn from_json_str(json: &str) -> Result<Self, RestorationError> {
        let manifest: Self = serde_json::from_str(json).map_err(|e| {
            RestorationError::ModelLoadError(format!("failed to parse model manifest JSON: {e}"))
        })?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Reads, parses, and validates a model manifest from a local JSON file.
    pub fn from_json_file(path: impl AsRef<Path>) -> Result<Self, RestorationError> {
        let path = path.as_ref();
        let content = fs::read_to_string(path).map_err(|e| {
            RestorationError::ModelLoadError(format!(
                "failed to read manifest {}: {e}",
                path.display()
            ))
        })?;
        Self::from_json_str(&content)
    }

    /// Validates schema version, entry uniqueness, safe filenames, digests, URLs, and versions.
    pub fn validate(&self) -> Result<(), RestorationError> {
        if self.schema_version != MANIFEST_SCHEMA_VERSION {
            return Err(RestorationError::ModelLoadError(format!(
                "unsupported manifest schema_version: expected {MANIFEST_SCHEMA_VERSION}, got {}",
                self.schema_version
            )));
        }
        if self.release_tag.trim().is_empty() {
            return Err(RestorationError::ModelLoadError(
                "manifest release_tag must not be empty".to_string(),
            ));
        }
        if self.crate_name.trim().is_empty() {
            return Err(RestorationError::ModelLoadError(
                "manifest crate_name must not be empty".to_string(),
            ));
        }
        if self.models.is_empty() {
            return Err(RestorationError::ModelLoadError(
                "manifest models list must not be empty".to_string(),
            ));
        }

        let mut seen = HashSet::with_capacity(self.models.len());
        for entry in &self.models {
            entry.validate()?;
            if !seen.insert(entry.id.as_str()) {
                return Err(RestorationError::ModelLoadError(format!(
                    "duplicate model id in manifest: {}",
                    entry.id
                )));
            }
        }
        Ok(())
    }

    /// Looks up a model entry by its exact `id`.
    pub fn get(&self, id: &str) -> Option<&ModelEntry> {
        self.models.iter().find(|entry| entry.id == id)
    }

    /// Returns all model entries matching the requested `ScaleMode`.
    pub fn find_by_scale(&self, scale: ScaleMode) -> Vec<&ModelEntry> {
        self.models
            .iter()
            .filter(|entry| entry.scale == scale)
            .collect()
    }
}

impl ModelEntry {
    /// Validates fields of a single manifest entry without accessing the filesystem or network.
    pub fn validate(&self) -> Result<(), RestorationError> {
        if self.id.trim().is_empty() {
            return Err(RestorationError::ModelLoadError(
                "model entry id must not be empty".to_string(),
            ));
        }
        validate_safe_onnx_filename(&self.filename)?;
        match crate::types::validate_tile_overlap(self.tile_size, self.overlap) {
            Ok(()) => {}
            Err(crate::types::TilingError::TileTooSmall { tile_size }) => {
                return Err(RestorationError::ModelLoadError(format!(
                    "model {} tile_size must be >= 8, got {tile_size}",
                    self.id
                )));
            }
            Err(crate::types::TilingError::OverlapTooLarge { tile_size, overlap }) => {
                return Err(RestorationError::ModelLoadError(format!(
                    "model {} overlap ({overlap}) must be < tile_size / 2 ({})",
                    self.id,
                    tile_size / 2
                )));
            }
        }
        if self.opset < 1 {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} opset must be >= 1, got {}",
                self.id, self.opset
            )));
        }
        if self.size_bytes == 0 {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} size_bytes must be > 0",
                self.id
            )));
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} sha256 must be a 64-character hexadecimal string",
                self.id
            )));
        }
        if self.license.trim().is_empty() {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} license must not be empty",
                self.id
            )));
        }
        if self.provenance.trim().is_empty() {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} provenance must not be empty",
                self.id
            )));
        }
        if !self.url.starts_with("https://") {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} url must start with https://, got {}",
                self.id, self.url
            )));
        }
        Version::parse(&self.min_crate_version).map_err(|e| {
            RestorationError::ModelLoadError(format!(
                "model {} invalid min_crate_version '{}': {e}",
                self.id, self.min_crate_version
            ))
        })?;
        Ok(())
    }

    /// Returns `true` when `crate_version` satisfies `self.min_crate_version`.
    pub fn is_compatible_with(&self, crate_version: &str) -> Result<bool, RestorationError> {
        let min_ver = Version::parse(&self.min_crate_version).map_err(|e| {
            RestorationError::ModelLoadError(format!(
                "model {} invalid min_crate_version '{}': {e}",
                self.id, self.min_crate_version
            ))
        })?;
        let current = Version::parse(crate_version).map_err(|e| {
            RestorationError::ModelLoadError(format!(
                "invalid crate_version '{crate_version}': {e}"
            ))
        })?;
        Ok(current >= min_ver)
    }

    /// Resolves and verifies this model inside a local offline directory.
    ///
    /// Performs no network requests. Verifies crate version compatibility, safe filename,
    /// file existence, exact byte length, and SHA-256 digest before returning a `ModelSpec`.
    pub fn to_model_spec_in_dir(
        &self,
        dir: impl AsRef<Path>,
    ) -> Result<ModelSpec, RestorationError> {
        self.validate()?;
        self.ensure_current_crate_compatible()?;

        let resolved = dir.as_ref().join(&self.filename);
        let meta = fs::metadata(&resolved).map_err(|e| {
            RestorationError::ModelLoadError(format!(
                "model file {} not accessible: {e}",
                resolved.display()
            ))
        })?;
        if !meta.is_file() {
            return Err(RestorationError::ModelLoadError(format!(
                "model path is not a file: {}",
                resolved.display()
            )));
        }
        if meta.len() != self.size_bytes {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} size mismatch: expected {} bytes, got {} bytes",
                self.id,
                self.size_bytes,
                meta.len()
            )));
        }
        let bytes = fs::read(&resolved).map_err(|e| {
            RestorationError::ModelLoadError(format!(
                "failed to read model {}: {e}",
                resolved.display()
            ))
        })?;
        self.verify_bytes(&bytes)?;
        let digest = self.sha256.to_ascii_lowercase();

        // Keep the verified bytes so Restorer can reuse them without rereading or rehashing.
        Ok(ModelSpec {
            source: ModelSource::VerifiedBytes {
                bytes: Arc::new(bytes),
                sha256: digest.clone(),
            },
            expected_sha256: Some(digest),
            scale: self.scale,
            tile_size: self.tile_size,
            overlap: self.overlap,
        })
    }

    /// Verifies in-memory ONNX bytes against this entry and wraps them as a `ModelSpec`.
    pub fn to_model_spec_from_bytes(&self, bytes: Vec<u8>) -> Result<ModelSpec, RestorationError> {
        self.validate()?;
        self.ensure_current_crate_compatible()?;
        self.verify_bytes(&bytes)?;
        let digest = self.sha256.to_ascii_lowercase();

        Ok(ModelSpec {
            source: ModelSource::VerifiedBytes {
                bytes: Arc::new(bytes),
                sha256: digest.clone(),
            },
            expected_sha256: Some(digest),
            scale: self.scale,
            tile_size: self.tile_size,
            overlap: self.overlap,
        })
    }

    fn ensure_current_crate_compatible(&self) -> Result<(), RestorationError> {
        let current = env!("CARGO_PKG_VERSION");
        if !self.is_compatible_with(current)? {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} requires crate version >= {}, current is {current}",
                self.id, self.min_crate_version
            )));
        }
        Ok(())
    }

    fn verify_bytes(&self, bytes: &[u8]) -> Result<(), RestorationError> {
        if bytes.len() as u64 != self.size_bytes {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} size mismatch: expected {} bytes, got {} bytes",
                self.id,
                self.size_bytes,
                bytes.len()
            )));
        }
        let actual = compute_sha256_hex(bytes);
        if !actual.eq_ignore_ascii_case(&self.sha256) {
            return Err(RestorationError::ModelLoadError(format!(
                "model {} SHA-256 mismatch: expected {}, got {actual}",
                self.id, self.sha256
            )));
        }
        Ok(())
    }
}

fn validate_safe_onnx_filename(filename: &str) -> Result<(), RestorationError> {
    if filename.is_empty()
        || !filename.ends_with(".onnx")
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains("..")
    {
        return Err(RestorationError::ModelLoadError(format!(
            "unsafe or invalid model filename: {filename}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "docres-manifest-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn synthetic_entry(bytes: &[u8]) -> ModelEntry {
        ModelEntry {
            id: "test-1x".to_string(),
            filename: "test-1x.onnx".to_string(),
            scale: ScaleMode::X1,
            tile_size: 256,
            overlap: 16,
            opset: 17,
            size_bytes: bytes.len() as u64,
            sha256: compute_sha256_hex(bytes),
            license: "MIT OR Apache-2.0".to_string(),
            min_crate_version: "0.1.0".to_string(),
            recommended_region: "full-page".to_string(),
            url: "https://example.invalid/test-1x.onnx".to_string(),
            provenance: "unit test fixture".to_string(),
        }
    }

    #[test]
    fn official_manifest_is_valid_and_lookup_works() {
        let manifest = ModelManifest::official().expect("official manifest");
        assert_eq!(manifest.schema_version, MANIFEST_SCHEMA_VERSION);
        assert_eq!(manifest.models.len(), 3);
        assert!(manifest.get("text-first-1x-aux-v0.1.0").is_some());
        assert_eq!(manifest.find_by_scale(ScaleMode::X1).len(), 1);
        assert_eq!(manifest.find_by_scale(ScaleMode::X2).len(), 2);
        for entry in &manifest.models {
            assert!(entry.is_compatible_with(env!("CARGO_PKG_VERSION")).unwrap());
        }
    }

    #[test]
    fn manifest_rejects_invalid_schema_duplicates_and_unsafe_fields() {
        let mut base = ModelManifest::official().unwrap();
        base.schema_version = 99;
        assert!(base.validate().is_err());

        let mut dup = ModelManifest::official().unwrap();
        dup.models[1].id = dup.models[0].id.clone();
        assert!(dup.validate().is_err());

        let mut bad_file = ModelManifest::official().unwrap();
        bad_file.models[0].filename = "../evil.onnx".to_string();
        assert!(bad_file.validate().is_err());

        let mut bad_slash = ModelManifest::official().unwrap();
        bad_slash.models[0].filename = "sub/model.onnx".to_string();
        assert!(bad_slash.validate().is_err());

        let mut bad_ext = ModelManifest::official().unwrap();
        bad_ext.models[0].filename = "model.bin".to_string();
        assert!(bad_ext.validate().is_err());

        let mut bad_sha = ModelManifest::official().unwrap();
        bad_sha.models[0].sha256 = "xyz".to_string();
        assert!(bad_sha.validate().is_err());

        let mut bad_url = ModelManifest::official().unwrap();
        bad_url.models[0].url = "http://insecure.example/model.onnx".to_string();
        assert!(bad_url.validate().is_err());

        assert!(ModelManifest::from_json_str("{not json").is_err());
    }

    #[test]
    fn entry_validation_uses_shared_tiling_rules_and_preserves_error_kind() {
        let mut entry = synthetic_entry(b"abc");
        entry.tile_size = 7;
        assert!(matches!(
            entry.validate(),
            Err(RestorationError::ModelLoadError(_))
        ));
        entry.tile_size = 16;
        entry.overlap = 8;
        assert!(matches!(
            entry.validate(),
            Err(RestorationError::ModelLoadError(_))
        ));
        entry.overlap = 7;
        assert!(entry.validate().is_ok());

        let mut spec = ModelSpec::from_bytes(vec![1, 2, 3], ScaleMode::X1);
        spec.tile_size = 7;
        assert!(matches!(
            spec.validate(),
            Err(RestorationError::InvalidInput(_))
        ));
        spec.tile_size = 16;
        spec.overlap = 8;
        assert!(matches!(
            spec.validate(),
            Err(RestorationError::InvalidInput(_))
        ));
    }

    #[test]
    fn entry_checks_crate_version_compatibility() {
        let mut entry = synthetic_entry(b"abc");
        entry.min_crate_version = "99.0.0".to_string();
        assert!(!entry.is_compatible_with("0.1.0").unwrap());
        assert!(entry.to_model_spec_from_bytes(b"abc".to_vec()).is_err());

        entry.min_crate_version = "invalid".to_string();
        assert!(entry.validate().is_err());
    }

    #[test]
    fn resolve_in_dir_and_from_bytes_verify_size_and_sha256() {
        let payload = b"synthetic-onnx-bytes".to_vec();
        let entry = synthetic_entry(&payload);
        let dir = temp_dir("resolve");

        // Missing file fails explicitly.
        assert!(entry.to_model_spec_in_dir(&dir).is_err());

        // Matching file resolves cleanly.
        let model_path = dir.join(&entry.filename);
        fs::write(&model_path, &payload).unwrap();
        let spec = entry.to_model_spec_in_dir(&dir).unwrap();
        assert_eq!(spec.scale, ScaleMode::X1);
        assert_eq!(spec.tile_size, 256);
        assert_eq!(spec.overlap, 16);
        assert_eq!(spec.expected_sha256.as_deref(), Some(entry.sha256.as_str()));

        // Wrong size fails explicitly.
        fs::write(&model_path, b"short").unwrap();
        assert!(entry.to_model_spec_in_dir(&dir).is_err());

        // Same size, tampered byte fails SHA-256 verification.
        let mut tampered = payload.clone();
        tampered[0] ^= 0x01;
        fs::write(&model_path, &tampered).unwrap();
        assert!(entry.to_model_spec_in_dir(&dir).is_err());
        assert!(entry.to_model_spec_from_bytes(tampered).is_err());

        // In-memory valid payload succeeds and carries already-verified bytes.
        let mem_spec = entry.to_model_spec_from_bytes(payload).unwrap();
        assert!(matches!(mem_spec.source, ModelSource::VerifiedBytes { .. }));

        let _ = fs::remove_dir_all(&dir);
    }
}
