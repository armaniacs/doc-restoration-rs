#[cfg(any(feature = "tract", test))]
use std::fs;
#[cfg(any(feature = "tract", test))]
use std::path::Path;
#[cfg(any(feature = "tract", test))]
use std::sync::Arc;

use sha2::{Digest, Sha256};

#[cfg(any(feature = "tract", test))]
use crate::error::RestorationError;
#[cfg(any(feature = "tract", test))]
use crate::types::{ModelSource, ModelSpec};

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};

#[cfg(test)]
static ONNX_MODEL_LOAD_COUNT: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
static ONNX_PLAN_BUILD_COUNT: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
pub(crate) fn reset_onnx_test_counters() {
    ONNX_MODEL_LOAD_COUNT.store(0, Ordering::Relaxed);
    ONNX_PLAN_BUILD_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(test)]
pub(crate) fn onnx_model_load_count() -> usize {
    ONNX_MODEL_LOAD_COUNT.load(Ordering::Relaxed)
}

#[cfg(test)]
pub(crate) fn onnx_plan_build_count() -> usize {
    ONNX_PLAN_BUILD_COUNT.load(Ordering::Relaxed)
}

/// Computes the lowercase hex SHA-256 digest of `bytes`.
pub(crate) fn compute_sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Reads or accepts model bytes from `ModelSource` and verifies `expected_sha256` when supplied.
/// `ModelSource::VerifiedBytes` is already verified by a manifest and is only checked for
/// non-emptiness and expected-digest agreement without hashing again.
#[cfg(any(feature = "tract", test))]
pub(crate) fn load_and_verify_model_bytes(
    spec: &ModelSpec,
) -> Result<(Arc<Vec<u8>>, String), RestorationError> {
    spec.validate()?;
    let bytes = match &spec.source {
        ModelSource::Path(path) => {
            #[cfg(test)]
            ONNX_MODEL_LOAD_COUNT.fetch_add(1, Ordering::Relaxed);
            Arc::new(read_model_file(path)?)
        }
        ModelSource::Bytes(raw) => {
            #[cfg(test)]
            ONNX_MODEL_LOAD_COUNT.fetch_add(1, Ordering::Relaxed);
            Arc::clone(raw)
        }
        ModelSource::VerifiedBytes { bytes, sha256 } => {
            if bytes.is_empty() {
                return Err(RestorationError::ModelLoadError(
                    "model bytes are empty".to_string(),
                ));
            }
            if let Some(expected) = &spec.expected_sha256 {
                if !sha256.eq_ignore_ascii_case(expected) {
                    return Err(RestorationError::ModelLoadError(format!(
                        "SHA-256 mismatch: expected {expected}, got {sha256}"
                    )));
                }
            }
            return Ok((Arc::clone(bytes), sha256.to_ascii_lowercase()));
        }
    };
    if bytes.is_empty() {
        return Err(RestorationError::ModelLoadError(
            "model bytes are empty".to_string(),
        ));
    }
    let actual = compute_sha256_hex(&bytes);
    if let Some(expected) = &spec.expected_sha256 {
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(RestorationError::ModelLoadError(format!(
                "SHA-256 mismatch: expected {expected}, got {actual}"
            )));
        }
    }
    Ok((bytes, actual))
}

#[cfg(any(feature = "tract", test))]
fn read_model_file(path: &Path) -> Result<Vec<u8>, RestorationError> {
    let resolved = if path.is_dir() {
        path.join("model.onnx")
    } else {
        path.to_path_buf()
    };
    if !resolved.is_file() {
        return Err(RestorationError::ModelLoadError(format!(
            "model file not found: {}",
            resolved.display()
        )));
    }
    fs::read(&resolved).map_err(|e| {
        RestorationError::ModelLoadError(format!("failed to read {}: {e}", resolved.display()))
    })
}

#[cfg(feature = "tract")]
mod backend {
    use std::collections::HashMap;
    use std::io::Cursor;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, OnceLock};

    use image::RgbImage;
    use tract_onnx::prelude::*;

    use super::load_and_verify_model_bytes;
    use crate::error::RestorationError;
    use crate::tiling::{merge_rgb_tiles, split_rgb_tiles};
    use crate::types::{ModelSource, ModelSpec, ScaleMode};

    type TractRunnable = Arc<RunnableModel<TypedFact, Box<dyn TypedOp>>>;

    /// A model whose bytes and digest were verified once and are pinned for this `Restorer` session.
    pub(crate) struct VerifiedModel {
        pub(crate) sha256: String,
        pub(crate) bytes: Arc<Vec<u8>>,
        pub(crate) tile_size: usize,
        pub(crate) scale: ScaleMode,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    enum ModelAssetKey {
        Path {
            path: PathBuf,
            expected_sha256: Option<String>,
            tile_size: usize,
            scale: ScaleMode,
        },
        Bytes {
            ptr: usize,
            len: usize,
            expected_sha256: Option<String>,
            tile_size: usize,
            scale: ScaleMode,
        },
        Verified {
            ptr: usize,
            len: usize,
            sha256: String,
            tile_size: usize,
            scale: ScaleMode,
        },
    }

    impl ModelAssetKey {
        fn from_spec(spec: &ModelSpec) -> Self {
            let expected_sha256 = spec
                .expected_sha256
                .as_ref()
                .map(|s| s.to_ascii_lowercase());
            match &spec.source {
                ModelSource::Path(path) => Self::Path {
                    path: path.clone(),
                    expected_sha256,
                    tile_size: spec.tile_size,
                    scale: spec.scale,
                },
                ModelSource::Bytes(bytes) => Self::Bytes {
                    ptr: bytes.as_slice().as_ptr() as usize,
                    len: bytes.len(),
                    expected_sha256,
                    tile_size: spec.tile_size,
                    scale: spec.scale,
                },
                ModelSource::VerifiedBytes { bytes, sha256 } => Self::Verified {
                    ptr: bytes.as_slice().as_ptr() as usize,
                    len: bytes.len(),
                    sha256: sha256.to_ascii_lowercase(),
                    tile_size: spec.tile_size,
                    scale: spec.scale,
                },
            }
        }
    }

    /// Session-scoped cache of verified model assets, separate from optimized plans.
    #[derive(Default)]
    pub(crate) struct ModelResolver {
        entries: Mutex<HashMap<ModelAssetKey, Arc<VerifiedModel>>>,
    }

    impl ModelResolver {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        pub(crate) fn resolve(
            &self,
            spec: &ModelSpec,
            use_cache: bool,
        ) -> Result<Arc<VerifiedModel>, RestorationError> {
            spec.validate()?;
            let key = ModelAssetKey::from_spec(spec);
            if !use_cache {
                let (bytes, sha256) = load_and_verify_model_bytes(spec)?;
                return Ok(Arc::new(VerifiedModel {
                    sha256,
                    bytes,
                    tile_size: spec.tile_size,
                    scale: spec.scale,
                }));
            }
            // Hold the cache lock while loading so concurrent first pages for the same
            // model share one read/hash instead of racing duplicate work.
            let mut guard = self
                .entries
                .lock()
                .map_err(|_| RestorationError::InferenceError("model cache poisoned".into()))?;
            if let Some(found) = guard.get(&key) {
                return Ok(Arc::clone(found));
            }
            let (bytes, sha256) = load_and_verify_model_bytes(spec)?;
            let model = Arc::new(VerifiedModel {
                sha256,
                bytes,
                tile_size: spec.tile_size,
                scale: spec.scale,
            });
            guard.insert(key, Arc::clone(&model));
            Ok(model)
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct PlanKey {
        sha256: String,
        tile_size: usize,
        scale: usize,
    }

    struct TractPlan {
        model: TractRunnable,
        tile_size: usize,
        scale: usize,
    }

    #[derive(Default)]
    struct PlanSlot {
        // Build errors are stored as plain messages because RestorationError is not Clone.
        plan: OnceLock<Result<Arc<TractPlan>, String>>,
    }

    /// Optimized-plan cache with one single-flight slot per (sha256, tile, scale).
    #[derive(Default)]
    pub(crate) struct PlanCache {
        entries: Mutex<HashMap<PlanKey, Arc<PlanSlot>>>,
    }

    impl PlanCache {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        pub(crate) fn prepare(
            &self,
            model: &VerifiedModel,
            spec: &ModelSpec,
            use_cache: bool,
        ) -> Result<OnnxExecution, RestorationError> {
            let key = PlanKey {
                sha256: model.sha256.clone(),
                tile_size: model.tile_size,
                scale: model.scale.factor(),
            };
            if !use_cache {
                let plan = Arc::new(build_plan(&model.bytes, key.tile_size, key.scale)?);
                return Ok(OnnxExecution {
                    plan,
                    overlap: spec.overlap,
                });
            }
            let slot = {
                let mut guard = self
                    .entries
                    .lock()
                    .map_err(|_| RestorationError::InferenceError("plan cache poisoned".into()))?;
                Arc::clone(
                    guard
                        .entry(key.clone())
                        .or_insert_with(|| Arc::new(PlanSlot::default())),
                )
            };
            let built = slot.plan.get_or_init(|| {
                #[cfg(test)]
                super::ONNX_PLAN_BUILD_COUNT.fetch_add(1, super::Ordering::Relaxed);
                build_plan(&model.bytes, key.tile_size, key.scale)
                    .map(Arc::new)
                    .map_err(|e| match e {
                        RestorationError::ModelLoadError(message) => message,
                        other => other.to_string(),
                    })
            });
            match built {
                Ok(plan) => Ok(OnnxExecution {
                    plan: Arc::clone(plan),
                    overlap: spec.overlap,
                }),
                Err(message) => Err(RestorationError::ModelLoadError(message.clone())),
            }
        }
    }

    /// A prepared execution handle: plan + overlap, ready for tiled inference on one page.
    pub(crate) struct OnnxExecution {
        plan: Arc<TractPlan>,
        overlap: usize,
    }

    impl OnnxExecution {
        pub(crate) fn run_tiled(&self, img: &RgbImage) -> Result<RgbImage, RestorationError> {
            let plan = &self.plan;
            let (tiles, corners) = split_rgb_tiles(img, plan.tile_size, self.overlap)?;
            let mut outputs = Vec::with_capacity(tiles.len());
            let t = plan.tile_size;
            for tile in tiles {
                let input: Tensor = tract_ndarray::Array4::from_shape_vec((1, 3, t, t), tile)
                    .map_err(|e| RestorationError::InferenceError(e.to_string()))?
                    .into();
                let res = plan
                    .model
                    .run(tvec!(input.into()))
                    .map_err(|e| RestorationError::InferenceError(e.to_string()))?;
                let out_tensor = res.first().ok_or_else(|| {
                    RestorationError::InferenceError("model produced no output tensor".to_string())
                })?;
                let expected = [1, 3, t * plan.scale, t * plan.scale];
                if out_tensor.shape() != expected {
                    return Err(RestorationError::ModelLoadError(format!(
                        "model output shape mismatch: expected {expected:?}, got {:?}",
                        out_tensor.shape()
                    )));
                }
                let data: Vec<f32> = out_tensor
                    .to_plain_array_view::<f32>()
                    .map_err(|e| RestorationError::InferenceError(e.to_string()))?
                    .iter()
                    .copied()
                    .collect();
                outputs.push(data);
            }
            let (w, h) = img.dimensions();
            merge_rgb_tiles(
                &outputs,
                &corners,
                h as usize * plan.scale,
                w as usize * plan.scale,
                t * plan.scale,
                self.overlap * plan.scale,
                plan.scale,
            )
        }
    }

    fn build_plan(bytes: &[u8], tile: usize, scale: usize) -> Result<TractPlan, RestorationError> {
        let mut cursor = Cursor::new(bytes);
        let optimized = tract_onnx::onnx()
            .model_for_read(&mut cursor)
            .map_err(|e| RestorationError::ModelLoadError(format!("{e:#}")))?
            .with_input_fact(
                0,
                InferenceFact::dt_shape(f32::datum_type(), tvec!(1, 3, tile, tile)),
            )
            .map_err(|e| RestorationError::ModelLoadError(format!("{e:#}")))?
            .into_optimized()
            .map_err(|e| RestorationError::ModelLoadError(format!("{e:#}")))?;

        let out_fact = optimized
            .output_fact(0)
            .map_err(|e| RestorationError::ModelLoadError(e.to_string()))?;
        let actual_shape: Vec<usize> = out_fact
            .shape
            .as_concrete()
            .ok_or_else(|| {
                RestorationError::ModelLoadError("model output shape is not concrete".to_string())
            })?
            .to_vec();
        let expected_shape = vec![1, 3, tile * scale, tile * scale];
        if actual_shape != expected_shape {
            return Err(RestorationError::ModelLoadError(format!(
                "model output shape mismatch: expected {expected_shape:?}, got {actual_shape:?}"
            )));
        }

        let model = optimized
            .into_runnable()
            .map_err(|e| RestorationError::ModelLoadError(e.to_string()))?;
        Ok(TractPlan {
            model,
            tile_size: tile,
            scale,
        })
    }
}

#[cfg(not(feature = "tract"))]
mod backend {
    use std::sync::Arc;

    use image::RgbImage;

    use crate::error::RestorationError;
    use crate::types::ModelSpec;

    pub(crate) struct VerifiedModel;

    #[derive(Default)]
    pub(crate) struct ModelResolver;

    impl ModelResolver {
        pub(crate) fn new() -> Self {
            Self
        }

        pub(crate) fn resolve(
            &self,
            _spec: &ModelSpec,
            _use_cache: bool,
        ) -> Result<Arc<VerifiedModel>, RestorationError> {
            Err(RestorationError::UnsupportedFeature(
                "tract feature is disabled; rebuild with default features enabled".to_string(),
            ))
        }
    }

    pub(crate) struct PlanCache;

    impl PlanCache {
        pub(crate) fn new() -> Self {
            Self
        }

        pub(crate) fn prepare(
            &self,
            _model: &VerifiedModel,
            _spec: &ModelSpec,
            _use_cache: bool,
        ) -> Result<OnnxExecution, RestorationError> {
            Err(RestorationError::UnsupportedFeature(
                "tract feature is disabled; rebuild with default features enabled".to_string(),
            ))
        }
    }

    pub(crate) struct OnnxExecution;

    impl OnnxExecution {
        pub(crate) fn run_tiled(&self, _img: &RgbImage) -> Result<RgbImage, RestorationError> {
            Err(RestorationError::UnsupportedFeature(
                "tract feature is disabled; rebuild with default features enabled".to_string(),
            ))
        }
    }
}

#[cfg(all(test, feature = "tract"))]
pub(crate) use backend::VerifiedModel;
pub(crate) use backend::{ModelResolver, OnnxExecution, PlanCache};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ScaleMode;
    #[cfg(feature = "tract")]
    use std::path::PathBuf;
    use std::sync::Mutex;

    static TEST_ONNX_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn sha256_verification_accepts_match_and_rejects_mismatch() {
        let _guard = TEST_ONNX_LOCK.lock().unwrap();
        let data = b"tiny-model-bytes".to_vec();
        let digest = compute_sha256_hex(&data);
        let mut spec = ModelSpec::from_bytes(data.clone(), ScaleMode::X1);
        spec.expected_sha256 = Some(digest.clone());
        let (loaded, got) = load_and_verify_model_bytes(&spec).unwrap();
        assert_eq!(loaded.as_slice(), data.as_slice());
        assert_eq!(got, digest);

        spec.expected_sha256 = Some("0".repeat(64));
        let err = load_and_verify_model_bytes(&spec).unwrap_err();
        assert!(matches!(err, RestorationError::ModelLoadError(_)));
    }

    #[test]
    fn missing_path_and_directory_model_resolution_fail_explicitly() {
        let _guard = TEST_ONNX_LOCK.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("docres_missing_{}", std::process::id()));
        let spec = ModelSpec::from_path(&dir, ScaleMode::X1);
        let err = load_and_verify_model_bytes(&spec).unwrap_err();
        assert!(matches!(err, RestorationError::ModelLoadError(_)));
    }

    #[cfg(feature = "tract")]
    #[test]
    fn tract_runs_1x_and_2x_models_checks_scale_and_caches_plan() {
        let _guard = TEST_ONNX_LOCK.lock().unwrap();
        use crate::test_support::onnx_builder::{build_identity_1x_onnx, build_upscale_2x_onnx};
        use image::{Rgb, RgbImage};

        let resolver = ModelResolver::new();
        let cache = PlanCache::new();
        let mut img = RgbImage::new(20, 14);
        for y in 0..14 {
            for x in 0..20 {
                img.put_pixel(x, y, Rgb([(x * 10) as u8, (y * 15) as u8, 128]));
            }
        }

        let mut spec1 = ModelSpec::from_bytes(build_identity_1x_onnx(16), ScaleMode::X1);
        spec1.tile_size = 16;
        spec1.overlap = 4;
        let model1 = resolver.resolve(&spec1, true).unwrap();
        let exec1 = cache.prepare(&model1, &spec1, true).unwrap();
        let exec2 = cache.prepare(&model1, &spec1, true).unwrap();
        let out1 = exec1.run_tiled(&img).unwrap();
        let out2 = exec2.run_tiled(&img).unwrap();
        assert_eq!(out1.dimensions(), (20, 14));
        assert_eq!(out1.as_raw(), out2.as_raw());
        let max_err = img
            .as_raw()
            .iter()
            .zip(out1.as_raw())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(max_err <= 1, "max_err={max_err}");

        // Scale mismatch: declare X2 for a 1x Identity graph.
        let mut mismatch = spec1.clone();
        mismatch.scale = ScaleMode::X2;
        let mismatch_model = resolver.resolve(&mismatch, true).unwrap();
        let err = match cache.prepare(&mismatch_model, &mismatch, true) {
            Ok(_) => panic!("declared shape must mismatch for X2 identity model"),
            Err(err) => err,
        };
        assert!(matches!(err, RestorationError::ModelLoadError(_)));

        let mut spec2 = ModelSpec::from_bytes(build_upscale_2x_onnx(16), ScaleMode::X2);
        spec2.tile_size = 16;
        spec2.overlap = 4;
        let model2 = resolver.resolve(&spec2, true).unwrap();
        let out2 = cache
            .prepare(&model2, &spec2, true)
            .unwrap()
            .run_tiled(&img)
            .unwrap();
        assert_eq!(out2.dimensions(), (40, 28));
    }

    #[cfg(feature = "tract")]
    fn tiny_page() -> image::DynamicImage {
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            20,
            14,
            image::Rgb([120, 120, 120]),
        ))
    }

    #[cfg(feature = "tract")]
    fn identity_spec(tile: usize) -> ModelSpec {
        let mut spec = ModelSpec::from_bytes(
            crate::test_support::onnx_builder::build_identity_1x_onnx(tile),
            ScaleMode::X1,
        );
        spec.tile_size = tile;
        spec.overlap = 4;
        spec
    }

    #[cfg(feature = "tract")]
    #[test]
    fn bdd_restorer_reuses_verified_model_and_builds_plan_once_across_pages() {
        let _guard = TEST_ONNX_LOCK.lock().unwrap();
        use crate::restorer::Restorer;
        use crate::types::{RegionPolicy, RestorationMethod, RestoreRequest, RestorerConfig};

        reset_onnx_test_counters();
        let restorer = Restorer::new(RestorerConfig::default()).unwrap();
        let page = tiny_page();
        let req = RestoreRequest::new(
            ScaleMode::X1,
            RestorationMethod::OnnxModel(identity_spec(16)),
            RegionPolicy::FullPage,
        );
        let first = restorer.restore_image(&page, &req).unwrap();
        let second = restorer.restore_image(&page, &req).unwrap();
        assert_eq!(onnx_model_load_count(), 1);
        assert_eq!(onnx_plan_build_count(), 1);
        assert_eq!(
            first.image.to_rgb8().as_raw(),
            second.image.to_rgb8().as_raw()
        );
    }

    #[cfg(feature = "tract")]
    #[test]
    fn bdd_plan_cache_single_flight_builds_once_under_concurrency() {
        let _guard = TEST_ONNX_LOCK.lock().unwrap();
        let spec = identity_spec(16);
        let resolver = ModelResolver::new();
        let model = resolver.resolve(&spec, true).unwrap();
        reset_onnx_test_counters();
        let cache = PlanCache::new();
        let barrier = std::sync::Barrier::new(4);
        let model_ref: &VerifiedModel = &model;
        let spec_ref: &ModelSpec = &spec;
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..4)
                .map(|_| {
                    let cache_ref = &cache;
                    let barrier_ref = &barrier;
                    scope.spawn(move || -> Result<(), RestorationError> {
                        barrier_ref.wait();
                        let exec = cache_ref.prepare(model_ref, spec_ref, true)?;
                        let img = image::RgbImage::from_pixel(20, 14, image::Rgb([100, 100, 100]));
                        exec.run_tiled(&img)?;
                        Ok(())
                    })
                })
                .collect();
            for handle in handles {
                handle.join().expect("thread panicked").expect("inference");
            }
        });
        assert_eq!(onnx_plan_build_count(), 1);
    }

    #[cfg(feature = "tract")]
    #[test]
    fn bdd_plan_cache_shares_build_errors_across_waiters() {
        let _guard = TEST_ONNX_LOCK.lock().unwrap();
        let mut spec = ModelSpec::from_bytes(b"not-an-onnx".to_vec(), ScaleMode::X1);
        spec.tile_size = 16;
        spec.overlap = 4;
        let resolver = ModelResolver::new();
        let model = resolver.resolve(&spec, true).unwrap();
        reset_onnx_test_counters();
        let cache = PlanCache::new();
        let barrier = std::sync::Barrier::new(2);
        let model_ref: &VerifiedModel = &model;
        let spec_ref: &ModelSpec = &spec;
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..2)
                .map(|_| {
                    let cache_ref = &cache;
                    let barrier_ref = &barrier;
                    scope.spawn(move || -> Result<(), RestorationError> {
                        barrier_ref.wait();
                        cache_ref.prepare(model_ref, spec_ref, true).map(|_| ())
                    })
                })
                .collect();
            for handle in handles {
                let err = handle.join().expect("thread panicked").unwrap_err();
                assert!(matches!(err, RestorationError::ModelLoadError(_)));
            }
        });
        assert_eq!(onnx_plan_build_count(), 1);
    }

    #[cfg(feature = "tract")]
    fn temp_model_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "docres-onnx-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(feature = "tract")]
    #[test]
    fn bdd_model_session_pins_verified_bytes_after_file_change() {
        let _guard = TEST_ONNX_LOCK.lock().unwrap();
        use crate::restorer::Restorer;
        use crate::types::{RegionPolicy, RestorationMethod, RestoreRequest, RestorerConfig};

        let dir = temp_model_dir("pin");
        let path = dir.join("model.onnx");
        let bytes = crate::test_support::onnx_builder::build_identity_1x_onnx(16);
        fs::write(&path, &bytes).unwrap();
        let mut spec = ModelSpec::from_path(&path, ScaleMode::X1);
        spec.tile_size = 16;
        spec.overlap = 4;
        spec.expected_sha256 = Some(compute_sha256_hex(&bytes));

        let restorer = Restorer::new(RestorerConfig::default()).unwrap();
        let page = tiny_page();
        let req = RestoreRequest::new(
            ScaleMode::X1,
            RestorationMethod::OnnxModel(spec.clone()),
            RegionPolicy::FullPage,
        );
        let first = restorer.restore_image(&page, &req).unwrap();

        fs::write(&path, b"tampered").unwrap();
        let second = restorer.restore_image(&page, &req).unwrap();
        assert_eq!(
            first.image.to_rgb8().as_raw(),
            second.image.to_rgb8().as_raw(),
            "session must keep using the bytes verified at first resolve"
        );

        let fresh = Restorer::new(RestorerConfig::default()).unwrap();
        let err = fresh.restore_image(&page, &req).unwrap_err();
        assert!(matches!(err, RestorationError::ModelLoadError(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(feature = "tract")]
    #[test]
    fn bdd_manifest_verified_model_is_not_reread_or_rehashed_by_restorer() {
        let _guard = TEST_ONNX_LOCK.lock().unwrap();
        use crate::manifest::ModelEntry;
        use crate::restorer::Restorer;
        use crate::types::{RegionPolicy, RestorationMethod, RestoreRequest, RestorerConfig};

        let dir = temp_model_dir("manifest");
        let bytes = crate::test_support::onnx_builder::build_identity_1x_onnx(16);
        let filename = "manifest-test.onnx";
        fs::write(dir.join(filename), &bytes).unwrap();
        let entry = ModelEntry {
            id: "manifest-test".to_string(),
            filename: filename.to_string(),
            scale: ScaleMode::X1,
            tile_size: 16,
            overlap: 4,
            opset: 17,
            size_bytes: bytes.len() as u64,
            sha256: compute_sha256_hex(&bytes),
            license: "MIT OR Apache-2.0".to_string(),
            min_crate_version: "0.1.0".to_string(),
            recommended_region: "full-page".to_string(),
            url: "https://example.invalid/manifest-test.onnx".to_string(),
            provenance: "unit test".to_string(),
        };
        let spec = entry.to_model_spec_in_dir(&dir).unwrap();
        assert!(matches!(spec.source, ModelSource::VerifiedBytes { .. }));

        reset_onnx_test_counters();
        let restorer = Restorer::new(RestorerConfig::default()).unwrap();
        let page = tiny_page();
        let req = RestoreRequest::new(
            ScaleMode::X1,
            RestorationMethod::OnnxModel(spec),
            RegionPolicy::FullPage,
        );
        restorer.restore_image(&page, &req).unwrap();
        assert_eq!(
            onnx_model_load_count(),
            0,
            "manifest-verified bytes must not be reread or rehashed"
        );
        assert_eq!(onnx_plan_build_count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
