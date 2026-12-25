use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use doc_restoration::{
    BackgroundPolicy, ClassicalConfig, ModelSpec, RegionPolicy, RestorationError,
    RestorationMethod, RestoreRequest, Restorer, RestorerConfig, ScaleMode, TextRegionConfig,
};
use image::{DynamicImage, GrayImage, Luma, Rgb, RgbImage};
#[cfg(feature = "tract")]
use sha2::{Digest, Sha256};

#[cfg(feature = "tract")]
fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in d {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn synthetic_page() -> DynamicImage {
    let mut img = RgbImage::from_pixel(128, 64, Rgb([236, 234, 228]));
    // Text-like strokes on left half.
    for row in [10u32, 26, 42] {
        for x in (10..56).step_by(6) {
            for dy in 0..9 {
                img.put_pixel(x, row + dy, Rgb([90, 90, 90]));
                img.put_pixel(x + 1, row + dy, Rgb([90, 90, 90]));
            }
            for dx in 0..4 {
                img.put_pixel(x + dx, row + 4, Rgb([90, 90, 90]));
            }
        }
    }
    // Saturated graphic/photo patch on right half.
    for y in 12..52 {
        for x in 76..116 {
            img.put_pixel(
                x,
                y,
                Rgb([(185 + (x - 76)) as u8, (65 + (y - 12)) as u8, 45]),
            );
        }
    }
    DynamicImage::ImageRgb8(img)
}

#[cfg(feature = "tract")]
mod minimal_onnx {
    fn varint(buf: &mut Vec<u8>, mut v: u64) {
        while v >= 0x80 {
            buf.push((v as u8 & 0x7f) | 0x80);
            v >>= 7;
        }
        buf.push(v as u8);
    }
    fn bytes_field(buf: &mut Vec<u8>, field: u64, data: &[u8]) {
        varint(buf, (field << 3) | 2);
        varint(buf, data.len() as u64);
        buf.extend_from_slice(data);
    }
    fn int_field(buf: &mut Vec<u8>, field: u64, v: i64) {
        varint(buf, field << 3);
        varint(buf, v as u64);
    }
    fn value_info(name: &str, dims: [i64; 4]) -> Vec<u8> {
        let mut shape = Vec::new();
        for d in dims {
            let mut dim = Vec::new();
            int_field(&mut dim, 1, d);
            bytes_field(&mut shape, 1, &dim);
        }
        let mut tt = Vec::new();
        int_field(&mut tt, 1, 1);
        bytes_field(&mut tt, 2, &shape);
        let mut tp = Vec::new();
        bytes_field(&mut tp, 1, &tt);
        let mut vi = Vec::new();
        bytes_field(&mut vi, 1, name.as_bytes());
        bytes_field(&mut vi, 2, &tp);
        vi
    }
    fn attr_int(name: &str, v: i64) -> Vec<u8> {
        let mut a = Vec::new();
        bytes_field(&mut a, 1, name.as_bytes());
        int_field(&mut a, 3, v);
        int_field(&mut a, 20, 2);
        a
    }
    fn attr_str(name: &str, v: &str) -> Vec<u8> {
        let mut a = Vec::new();
        bytes_field(&mut a, 1, name.as_bytes());
        bytes_field(&mut a, 4, v.as_bytes()); // AttributeProto.s = field 4
        int_field(&mut a, 20, 3);
        a
    }
    fn node(inputs: &[&str], outputs: &[&str], op: &str, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut n = Vec::new();
        for i in inputs {
            bytes_field(&mut n, 1, i.as_bytes());
        }
        for o in outputs {
            bytes_field(&mut n, 2, o.as_bytes());
        }
        bytes_field(&mut n, 4, op.as_bytes());
        for a in attrs {
            bytes_field(&mut n, 5, a);
        }
        n
    }
    fn wrap(graph: Vec<u8>) -> Vec<u8> {
        let mut opset = Vec::new();
        bytes_field(&mut opset, 1, b"");
        int_field(&mut opset, 2, 17);
        let mut m = Vec::new();
        int_field(&mut m, 1, 8);
        bytes_field(&mut m, 7, &graph);
        bytes_field(&mut m, 8, &opset);
        m
    }
    pub fn identity_1x(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let mut g = Vec::new();
        bytes_field(&mut g, 1, &node(&["x"], &["y"], "Identity", &[]));
        bytes_field(&mut g, 2, b"id1x");
        bytes_field(&mut g, 11, &value_info("x", [1, 3, t, t]));
        bytes_field(&mut g, 12, &value_info("y", [1, 3, t, t]));
        wrap(g)
    }
    pub fn upscale_2x(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let mut g = Vec::new();
        bytes_field(
            &mut g,
            1,
            &node(
                &["x", "x", "x", "x"],
                &["c"],
                "Concat",
                &[attr_int("axis", 1)],
            ),
        );
        bytes_field(
            &mut g,
            1,
            &node(
                &["c"],
                &["y"],
                "DepthToSpace",
                &[attr_int("blocksize", 2), attr_str("mode", "DCR")],
            ),
        );
        bytes_field(&mut g, 2, b"up2x");
        bytes_field(&mut g, 11, &value_info("x", [1, 3, t, t]));
        bytes_field(&mut g, 12, &value_info("y", [1, 3, t * 2, t * 2]));
        wrap(g)
    }
}

#[test]
fn bdd_classical_text_first_restores_1x_and_2x_and_protects_photo() {
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let page = synthetic_page();
    let orig_rgb = page.to_rgb8();

    for scale in [ScaleMode::X1, ScaleMode::X2] {
        let res = restorer
            .restore_image(
                &page,
                &RestoreRequest::new(
                    scale,
                    RestorationMethod::Classical(ClassicalConfig::default()),
                    RegionPolicy::TextPrioritized(TextRegionConfig::default()),
                ),
            )
            .unwrap();
        let f = scale.factor() as u32;
        assert_eq!((res.image.width(), res.image.height()), (128 * f, 64 * f));
        assert!(!res.fallback_triggered);
        let stats = res.mask_stats.expect("mask stats");
        assert!(stats.text_pixel_ratio > 0.01);

        if scale == ScaleMode::X1 {
            let out_rgb = res.image.to_rgb8();
            assert_eq!(
                out_rgb.get_pixel(96, 32).0,
                orig_rgb.get_pixel(96, 32).0,
                "saturated photo interior must remain protected at 1x"
            );
            assert_ne!(
                out_rgb.get_pixel(10, 14).0,
                orig_rgb.get_pixel(10, 14).0,
                "text stroke must be enhanced"
            );
        }
    }
}

#[test]
fn bdd_original_mode_and_full_page_and_custom_mask_and_fallback() {
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let page = synthetic_page();

    let orig1 = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Original,
                RegionPolicy::FullPage,
            ),
        )
        .unwrap();
    assert_eq!(orig1.image.to_rgb8().as_raw(), page.to_rgb8().as_raw());

    let orig2 = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X2,
                RestorationMethod::Original,
                RegionPolicy::FullPage,
            ),
        )
        .unwrap();
    assert_eq!((orig2.image.width(), orig2.image.height()), (256, 128));

    // Uniform image triggers safe fallback.
    let uniform = DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 64, Rgb([230, 230, 230])));
    let fb = restorer
        .restore_image(
            &uniform,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Classical(ClassicalConfig::default()),
                RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            ),
        )
        .unwrap();
    assert!(fb.fallback_triggered);
    assert!(fb.fallback_reason.is_some());

    // Custom mask mismatch returns InvalidInput.
    let bad_mask = GrayImage::from_pixel(10, 10, Luma([255]));
    let err = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Classical(ClassicalConfig::default()),
                RegionPolicy::CustomMask(bad_mask),
            ),
        )
        .unwrap_err();
    assert!(matches!(err, RestorationError::InvalidInput(_)));
}

#[test]
fn bdd_used_mask_is_returned_only_when_blending_uses_it() {
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let page = synthetic_page();

    let text_first = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Classical(ClassicalConfig::default()),
                RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            ),
        )
        .unwrap();
    let used = text_first
        .used_mask
        .expect("text-first must expose used mask");
    assert_eq!(used.dimensions(), (128, 64));
    let stats = text_first.mask_stats.expect("mask stats");
    let total = (used.width() * used.height()) as f32;
    let high = used.pixels().filter(|p| p[0] >= 128).count() as f32;
    assert!((high / total - stats.text_pixel_ratio).abs() < 1e-6);

    let supplied = GrayImage::from_pixel(128, 64, Luma([255]));
    let custom = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Classical(ClassicalConfig::default()),
                RegionPolicy::CustomMask(supplied.clone()),
            ),
        )
        .unwrap();
    assert_eq!(
        custom.used_mask.expect("custom mask returned").as_raw(),
        supplied.as_raw()
    );

    let full_page = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Classical(ClassicalConfig::default()),
                RegionPolicy::FullPage,
            ),
        )
        .unwrap();
    assert!(full_page.used_mask.is_none());

    let original = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Original,
                RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            ),
        )
        .unwrap();
    assert!(original.used_mask.is_none());

    let uniform = DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 64, Rgb([230, 230, 230])));
    let fallback = restorer
        .restore_image(
            &uniform,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Classical(ClassicalConfig::default()),
                RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            ),
        )
        .unwrap();
    assert!(fallback.fallback_triggered);
    assert!(fallback.used_mask.is_none());
}

#[cfg(feature = "tract")]
#[test]
fn bdd_onnx_1x_and_2x_with_sha256_and_warmup() {
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let page = synthetic_page();

    let m1 = minimal_onnx::identity_1x(32);
    let mut s1 = ModelSpec::from_bytes(m1.clone(), ScaleMode::X1);
    s1.tile_size = 32;
    s1.overlap = 4;
    s1.expected_sha256 = Some(sha256_hex(&m1));
    restorer.warmup(&s1).unwrap();
    let r1 = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::OnnxModel(s1.clone()),
                RegionPolicy::FullPage,
            ),
        )
        .unwrap();
    assert_eq!((r1.image.width(), r1.image.height()), (128, 64));

    let m2 = minimal_onnx::upscale_2x(32);
    let mut s2 = ModelSpec::from_bytes(m2.clone(), ScaleMode::X2);
    s2.tile_size = 32;
    s2.overlap = 4;
    s2.expected_sha256 = Some(sha256_hex(&m2));
    let r2 = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X2,
                RestorationMethod::OnnxModel(s2),
                RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            ),
        )
        .unwrap();
    assert_eq!((r2.image.width(), r2.image.height()), (256, 128));

    // Tampered SHA-256 must fail explicitly.
    s1.expected_sha256 = Some("f".repeat(64));
    let err = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::OnnxModel(s1),
                RegionPolicy::FullPage,
            ),
        )
        .unwrap_err();
    assert!(matches!(err, RestorationError::ModelLoadError(_)));
}

#[test]
fn bdd_errors_on_pixel_limit_and_missing_model_and_supports_send_sync_batch() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Restorer>();

    let limited = Restorer::new(RestorerConfig {
        max_input_pixels: 1000,
        ..RestorerConfig::default()
    })
    .unwrap();
    let page = synthetic_page();
    let err = limited
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Classical(ClassicalConfig::default()),
                RegionPolicy::FullPage,
            ),
        )
        .unwrap_err();
    assert!(matches!(err, RestorationError::ImageTooLarge { .. }));

    let missing = ModelSpec::from_path("/nonexistent/model.onnx", ScaleMode::X1);
    let restorer = Arc::new(Restorer::new(RestorerConfig::default()).unwrap());
    let err2 = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::OnnxModel(missing),
                RegionPolicy::FullPage,
            ),
        )
        .unwrap_err();
    #[cfg(feature = "tract")]
    assert!(matches!(err2, RestorationError::ModelLoadError(_)));
    #[cfg(not(feature = "tract"))]
    assert!(matches!(err2, RestorationError::UnsupportedFeature(_)));

    let done = AtomicUsize::new(0);
    let pages = vec![page.clone(), page.clone(), page];
    let results = restorer.restore_batch(
        &pages,
        &RestoreRequest::new(
            ScaleMode::X1,
            RestorationMethod::Classical(ClassicalConfig::default()),
            RegionPolicy::TextPrioritized(TextRegionConfig::default()),
        ),
        |_completed, total| {
            assert_eq!(total, 3);
            done.fetch_add(1, Ordering::Relaxed);
        },
    );
    assert_eq!(results.len(), 3);
    assert!(results.iter().all(Result::is_ok));
    assert_eq!(done.load(Ordering::Relaxed), 3);
}

#[test]
fn bdd_classical_despeckle_removes_margin_specks_and_preserves_punctuation() {
    let mut img = RgbImage::from_pixel(128, 80, Rgb([242, 240, 236]));
    // Isolated margin speck (2x2).
    for y in 12..14 {
        for x in 12..14 {
            img.put_pixel(x, y, Rgb([85, 85, 85]));
        }
    }
    // Text-like strokes.
    for x in (48..84).step_by(8) {
        for y in 24..44 {
            img.put_pixel(x, y, Rgb([55, 55, 55]));
            img.put_pixel(x + 1, y, Rgb([55, 55, 55]));
        }
    }
    // Nearby 2x2 punctuation dot 4 px right of last stroke.
    for y in 40..42 {
        for x in 86..88 {
            img.put_pixel(x, y, Rgb([55, 55, 55]));
        }
    }
    // Saturated graphic patch.
    for y in 48..72 {
        for x in 96..120 {
            img.put_pixel(x, y, Rgb([195, 75, 45]));
        }
    }
    let page = DynamicImage::ImageRgb8(img);
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();

    for scale in [ScaleMode::X1, ScaleMode::X2] {
        let f = scale.factor() as u32;
        let out = restorer
            .restore_image(
                &page,
                &RestoreRequest::new(
                    scale,
                    RestorationMethod::Classical(ClassicalConfig::default()),
                    RegionPolicy::TextPrioritized(TextRegionConfig::default()),
                ),
            )
            .unwrap()
            .image
            .to_rgb8();
        assert!(
            out.get_pixel(12 * f, 12 * f)[0] >= 230,
            "margin speck must be removed at {scale:?}"
        );
        assert!(
            out.get_pixel(86 * f, 40 * f)[0] < 90,
            "nearby punctuation must remain dark at {scale:?}"
        );
        assert_eq!(
            out.get_pixel(108 * f, 60 * f).0,
            [195, 75, 45],
            "photo interior must remain protected at {scale:?}"
        );
    }

    let raw_cfg = ClassicalConfig {
        despeckle_max_area: 0,
        ..ClassicalConfig::default()
    };
    let raw_out = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Classical(raw_cfg),
                RegionPolicy::FullPage,
            ),
        )
        .unwrap()
        .image
        .to_rgb8();
    assert!(
        raw_out.get_pixel(12, 12)[0] < 90,
        "speck must remain when despeckle_max_area == 0"
    );
}

#[test]
fn bdd_background_policy_whitens_margins_and_respects_keep_original() {
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let page = synthetic_page();

    for scale in [ScaleMode::X1, ScaleMode::X2] {
        let f = scale.factor() as u32;
        for region in [
            RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            RegionPolicy::FullPage,
        ] {
            let is_text_first = matches!(region, RegionPolicy::TextPrioritized(_));
            let white_out = restorer
                .restore_image(
                    &page,
                    &RestoreRequest::new(
                        scale,
                        RestorationMethod::Classical(ClassicalConfig::default()),
                        region,
                    )
                    .with_background(BackgroundPolicy::WhitenPaper),
                )
                .unwrap()
                .image
                .to_rgb8();
            assert_eq!(
                white_out.get_pixel(2 * f, 2 * f).0,
                [255, 255, 255],
                "margin must be pure white for {scale:?} (text_first={is_text_first})"
            );
            if scale == ScaleMode::X1 && is_text_first {
                assert_eq!(
                    white_out.get_pixel(96, 32).0,
                    [205, 85, 45],
                    "saturated photo interior must stay untouched"
                );
            }
        }
    }

    let kept_out = restorer
        .restore_image(
            &page,
            &RestoreRequest::new(
                ScaleMode::X1,
                RestorationMethod::Classical(ClassicalConfig::default()),
                RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            )
            .with_background(BackgroundPolicy::KeepOriginal),
        )
        .unwrap()
        .image
        .to_rgb8();
    assert_eq!(kept_out.get_pixel(2, 60).0, [236, 234, 228]);
}

#[cfg(feature = "tract")]
#[test]
fn bdd_opt_in_official_manifest_real_models_e2e() {
    let Ok(model_dir) = std::env::var("DOCRES_TEST_MODEL_DIR") else {
        eprintln!("skipping opt-in real-model E2E test (set DOCRES_TEST_MODEL_DIR to enable)");
        return;
    };

    let manifest = doc_restoration::ModelManifest::official().expect("official manifest");
    let restorer = Restorer::new(RestorerConfig::default()).expect("restorer");
    let page = synthetic_page();

    for entry in &manifest.models {
        let spec = entry
            .to_model_spec_in_dir(&model_dir)
            .unwrap_or_else(|e| panic!("failed to resolve {}: {e}", entry.id));
        restorer
            .warmup(&spec)
            .unwrap_or_else(|e| panic!("failed to warmup {}: {e}", entry.id));
        let res = restorer
            .restore_image(
                &page,
                &RestoreRequest::new(
                    entry.scale,
                    RestorationMethod::OnnxModel(spec),
                    RegionPolicy::TextPrioritized(TextRegionConfig::default()),
                ),
            )
            .unwrap_or_else(|e| panic!("failed to restore with {}: {e}", entry.id));
        let f = entry.scale.factor() as u32;
        assert_eq!(
            (res.image.width(), res.image.height()),
            (128 * f, 64 * f),
            "unexpected output size for {}",
            entry.id
        );
        assert!(
            !res.fallback_triggered,
            "unexpected fallback for {}",
            entry.id
        );
    }
}
