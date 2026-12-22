#[cfg(any(feature = "tract", test))]
use std::fs;
#[cfg(any(feature = "tract", test))]
use std::path::Path;

#[cfg(any(feature = "tract", test))]
use sha2::{Digest, Sha256};

#[cfg(any(feature = "tract", test))]
use crate::error::RestorationError;
#[cfg(any(feature = "tract", test))]
use crate::types::{ModelSource, ModelSpec};

/// Computes the lowercase hex SHA-256 digest of `bytes`.
#[cfg(any(feature = "tract", test))]
pub(crate) fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Reads model bytes from `ModelSource` and verifies `expected_sha256` when supplied.
#[cfg(any(feature = "tract", test))]
pub(crate) fn load_and_verify_model_bytes(
    spec: &ModelSpec,
) -> Result<(Vec<u8>, String), RestorationError> {
    spec.validate()?;
    let bytes = match &spec.source {
        ModelSource::Path(path) => read_model_file(path)?,
        ModelSource::Bytes(raw) => raw.clone(),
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
    use std::sync::{Arc, Mutex};

    use image::RgbImage;
    use tract_onnx::prelude::*;

    use super::load_and_verify_model_bytes;
    use crate::error::RestorationError;
    use crate::tiling::{merge_rgb_tiles, split_rgb_tiles};
    use crate::types::ModelSpec;

    type TractRunnable = Arc<RunnableModel<TypedFact, Box<dyn TypedOp>>>;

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
    pub(crate) struct PlanCache {
        entries: Mutex<HashMap<PlanKey, Arc<TractPlan>>>,
    }

    impl PlanCache {
        pub(crate) fn new() -> Self {
            Self::default()
        }

        pub(crate) fn get_or_build(
            &self,
            spec: &ModelSpec,
            use_cache: bool,
        ) -> Result<(String, bool), RestorationError> {
            let (_plan, sha256, hit) = self.acquire(spec, use_cache)?;
            Ok((sha256, hit))
        }

        pub(crate) fn run_tiled(
            &self,
            img: &RgbImage,
            spec: &ModelSpec,
            use_cache: bool,
        ) -> Result<RgbImage, RestorationError> {
            let (plan, _, _) = self.acquire(spec, use_cache)?;
            let (tiles, corners) = split_rgb_tiles(img, spec.tile_size, spec.overlap)?;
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
                spec.overlap * plan.scale,
                plan.scale,
            )
        }

        fn acquire(
            &self,
            spec: &ModelSpec,
            use_cache: bool,
        ) -> Result<(Arc<TractPlan>, String, bool), RestorationError> {
            let (bytes, sha256) = load_and_verify_model_bytes(spec)?;
            let key = PlanKey {
                sha256: sha256.clone(),
                tile_size: spec.tile_size,
                scale: spec.scale.factor(),
            };
            if use_cache {
                let guard = self
                    .entries
                    .lock()
                    .map_err(|_| RestorationError::InferenceError("plan cache poisoned".into()))?;
                if let Some(found) = guard.get(&key) {
                    return Ok((Arc::clone(found), sha256, true));
                }
            }

            let plan = Arc::new(build_plan(&bytes, spec.tile_size, spec.scale.factor())?);
            if use_cache {
                let mut guard = self
                    .entries
                    .lock()
                    .map_err(|_| RestorationError::InferenceError("plan cache poisoned".into()))?;
                guard.insert(key, Arc::clone(&plan));
            }
            Ok((plan, sha256, false))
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
    use image::RgbImage;

    use crate::error::RestorationError;
    use crate::types::ModelSpec;

    pub(crate) struct PlanCache;

    impl PlanCache {
        pub(crate) fn new() -> Self {
            Self
        }

        pub(crate) fn get_or_build(
            &self,
            _spec: &ModelSpec,
            _use_cache: bool,
        ) -> Result<(String, bool), RestorationError> {
            Err(RestorationError::UnsupportedFeature(
                "tract feature is disabled; rebuild with default features enabled".to_string(),
            ))
        }

        pub(crate) fn run_tiled(
            &self,
            _img: &RgbImage,
            _spec: &ModelSpec,
            _use_cache: bool,
        ) -> Result<RgbImage, RestorationError> {
            Err(RestorationError::UnsupportedFeature(
                "tract feature is disabled; rebuild with default features enabled".to_string(),
            ))
        }
    }
}

pub(crate) use backend::PlanCache;

#[cfg(all(test, feature = "tract"))]
pub(crate) mod test_onnx_builder {
    fn push_varint(buf: &mut Vec<u8>, mut value: u64) {
        while value >= 0x80 {
            buf.push((value as u8 & 0x7f) | 0x80);
            value >>= 7;
        }
        buf.push(value as u8);
    }

    fn push_tag(buf: &mut Vec<u8>, field: u64, wire: u64) {
        push_varint(buf, (field << 3) | wire);
    }

    fn push_bytes(buf: &mut Vec<u8>, field: u64, data: &[u8]) {
        push_tag(buf, field, 2);
        push_varint(buf, data.len() as u64);
        buf.extend_from_slice(data);
    }

    fn push_int(buf: &mut Vec<u8>, field: u64, value: i64) {
        push_tag(buf, field, 0);
        push_varint(buf, value as u64);
    }

    fn encode_value_info(name: &str, dims: [i64; 4]) -> Vec<u8> {
        let mut shape = Vec::new();
        for d in dims {
            let mut dim = Vec::new();
            push_int(&mut dim, 1, d);
            push_bytes(&mut shape, 1, &dim);
        }
        let mut tensor_type = Vec::new();
        push_int(&mut tensor_type, 1, 1); // TensorProto.FLOAT
        push_bytes(&mut tensor_type, 2, &shape);
        let mut tp = Vec::new();
        push_bytes(&mut tp, 1, &tensor_type);
        let mut vi = Vec::new();
        push_bytes(&mut vi, 1, name.as_bytes());
        push_bytes(&mut vi, 2, &tp);
        vi
    }

    fn encode_attr_int(name: &str, value: i64) -> Vec<u8> {
        let mut a = Vec::new();
        push_bytes(&mut a, 1, name.as_bytes());
        push_int(&mut a, 3, value);
        push_int(&mut a, 20, 2); // AttributeProto.INT
        a
    }

    fn encode_attr_string(name: &str, value: &str) -> Vec<u8> {
        let mut a = Vec::new();
        push_bytes(&mut a, 1, name.as_bytes());
        push_bytes(&mut a, 4, value.as_bytes()); // AttributeProto.s = field 4
        push_int(&mut a, 20, 3); // AttributeProto.STRING
        a
    }

    fn encode_node(inputs: &[&str], outputs: &[&str], op: &str, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut n = Vec::new();
        for i in inputs {
            push_bytes(&mut n, 1, i.as_bytes());
        }
        for o in outputs {
            push_bytes(&mut n, 2, o.as_bytes());
        }
        push_bytes(&mut n, 4, op.as_bytes());
        for a in attrs {
            push_bytes(&mut n, 5, a);
        }
        n
    }

    fn wrap_model(graph: Vec<u8>) -> Vec<u8> {
        let mut opset = Vec::new();
        push_bytes(&mut opset, 1, b"");
        push_int(&mut opset, 2, 17);
        let mut model = Vec::new();
        push_int(&mut model, 1, 8); // ir_version = 8
        push_bytes(&mut model, 7, &graph);
        push_bytes(&mut model, 8, &opset);
        model
    }

    /// Minimal valid ONNX opset 17 `Identity` graph mapping `[1, 3, tile, tile]` -> `[1, 3, tile, tile]`.
    pub(crate) fn build_identity_1x_onnx(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let node = encode_node(&["x"], &["y"], "Identity", &[]);
        let mut graph = Vec::new();
        push_bytes(&mut graph, 1, &node);
        push_bytes(&mut graph, 2, b"identity_1x");
        push_bytes(&mut graph, 11, &encode_value_info("x", [1, 3, t, t]));
        push_bytes(&mut graph, 12, &encode_value_info("y", [1, 3, t, t]));
        wrap_model(graph)
    }

    /// Minimal valid ONNX opset 17 graph mapping `[1, 3, tile, tile]` -> `[1, 3, tile*2, tile*2]`
    /// via `Concat(axis=1)` + `DepthToSpace(blocksize=2, mode="DCR")`.
    pub(crate) fn build_upscale_2x_onnx(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let concat = encode_node(
            &["x", "x", "x", "x"],
            &["c"],
            "Concat",
            &[encode_attr_int("axis", 1)],
        );
        let d2s = encode_node(
            &["c"],
            &["y"],
            "DepthToSpace",
            &[
                encode_attr_int("blocksize", 2),
                encode_attr_string("mode", "DCR"),
            ],
        );
        let mut graph = Vec::new();
        push_bytes(&mut graph, 1, &concat);
        push_bytes(&mut graph, 1, &d2s);
        push_bytes(&mut graph, 2, b"upscale_2x");
        push_bytes(&mut graph, 11, &encode_value_info("x", [1, 3, t, t]));
        push_bytes(
            &mut graph,
            12,
            &encode_value_info("y", [1, 3, t * 2, t * 2]),
        );
        wrap_model(graph)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ScaleMode;

    #[test]
    fn sha256_verification_accepts_match_and_rejects_mismatch() {
        let data = b"tiny-model-bytes".to_vec();
        let digest = compute_sha256_hex(&data);
        let mut spec = ModelSpec::from_bytes(data.clone(), ScaleMode::X1);
        spec.expected_sha256 = Some(digest.clone());
        let (loaded, got) = load_and_verify_model_bytes(&spec).unwrap();
        assert_eq!(loaded, data);
        assert_eq!(got, digest);

        spec.expected_sha256 = Some("0".repeat(64));
        let err = load_and_verify_model_bytes(&spec).unwrap_err();
        assert!(matches!(err, RestorationError::ModelLoadError(_)));
    }

    #[test]
    fn missing_path_and_directory_model_resolution_fail_explicitly() {
        let dir = std::env::temp_dir().join(format!("docres_missing_{}", std::process::id()));
        let spec = ModelSpec::from_path(&dir, ScaleMode::X1);
        let err = load_and_verify_model_bytes(&spec).unwrap_err();
        assert!(matches!(err, RestorationError::ModelLoadError(_)));
    }

    #[cfg(feature = "tract")]
    #[test]
    fn tract_runs_1x_and_2x_models_checks_scale_and_caches_plan() {
        use image::{Rgb, RgbImage};
        use test_onnx_builder::{build_identity_1x_onnx, build_upscale_2x_onnx};

        let cache = PlanCache::default();
        let mut img = RgbImage::new(20, 14);
        for y in 0..14 {
            for x in 0..20 {
                img.put_pixel(x, y, Rgb([(x * 10) as u8, (y * 15) as u8, 128]));
            }
        }

        let mut spec1 = ModelSpec::from_bytes(build_identity_1x_onnx(16), ScaleMode::X1);
        spec1.tile_size = 16;
        spec1.overlap = 4;
        let (_, hit1) = cache.get_or_build(&spec1, true).unwrap();
        let (_, hit2) = cache.get_or_build(&spec1, true).unwrap();
        assert!(!hit1);
        assert!(hit2);
        let out1 = cache.run_tiled(&img, &spec1, true).unwrap();
        assert_eq!(out1.dimensions(), (20, 14));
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
        let err = cache.run_tiled(&img, &mismatch, true).unwrap_err();
        assert!(matches!(err, RestorationError::ModelLoadError(_)));

        let mut spec2 = ModelSpec::from_bytes(build_upscale_2x_onnx(16), ScaleMode::X2);
        spec2.tile_size = 16;
        spec2.overlap = 4;
        let out2 = cache.run_tiled(&img, &spec2, true).unwrap();
        assert_eq!(out2.dimensions(), (40, 28));
    }
}
