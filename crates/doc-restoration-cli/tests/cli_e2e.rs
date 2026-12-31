use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use doc_restoration::{Restorer, RestorerConfig, ScaleMode};
use doc_restoration_cli::{
    inspect_input, load_page, preview_page, restore_file, write_pdf_from_pages, PageGeometry,
    RestoreOptions,
};
use image::{Rgb, RgbImage};
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, Stream};
use tempfile::TempDir;

fn cli_bin() -> &'static str {
    env!("CARGO_BIN_EXE_doc-restoration")
}

fn synthetic_rgb(w: u32, h: u32) -> RgbImage {
    let mut img = RgbImage::from_pixel(w, h, Rgb([236, 234, 228]));
    for row in (16..h.saturating_sub(16)).step_by(24) {
        for x in (16..w.saturating_sub(16)).step_by(8) {
            for dy in 0..10 {
                if row + dy < h {
                    img.put_pixel(x, row + dy, Rgb([85, 85, 85]));
                    if x + 1 < w {
                        img.put_pixel(x + 1, row + dy, Rgb([85, 85, 85]));
                    }
                }
            }
        }
    }
    img
}

fn create_vector_pdf(path: &Path) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let ops = Content {
        operations: vec![
            Operation::new("q", vec![]),
            Operation::new("rg", vec![0.1.into(), 0.1.into(), 0.1.into()]),
            Operation::new("re", vec![60.into(), 700.into(), 420.into(), 16.into()]),
            Operation::new("f", vec![]),
            Operation::new("re", vec![60.into(), 660.into(), 320.into(), 12.into()]),
            Operation::new("f", vec![]),
            Operation::new("Q", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, ops.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.0.into(), 0.0.into(), 595.28f32.into(), 841.89f32.into()],
        "Resources" => dictionary! {},
        "Contents" => Object::Reference(content_id),
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1i64,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    });
    doc.trailer.set("Root", Object::Reference(catalog_id));
    doc.save(path).unwrap();
}

fn create_rotated_scan_pdf(path: &Path, img: &RgbImage, rotate: i64) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let (w, h) = img.dimensions();
    let img_id = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => i64::from(w),
            "Height" => i64::from(h),
            "ColorSpace" => "DeviceRGB",
            "BitsPerComponent" => 8i64,
        },
        img.as_raw().clone(),
    ));
    let ops = Content {
        operations: vec![
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![
                    300.0f32.into(),
                    0.0.into(),
                    0.0.into(),
                    500.0f32.into(),
                    0.0.into(),
                    0.0.into(),
                ],
            ),
            Operation::new("Do", vec![Object::Name(b"Im0".to_vec())]),
            Operation::new("Q", vec![]),
        ],
    };
    let content_id = doc.add_object(Stream::new(dictionary! {}, ops.encode().unwrap()));
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.0.into(), 0.0.into(), 300.0f32.into(), 500.0f32.into()],
        "Rotate" => rotate,
        "Resources" => dictionary! {
            "XObject" => dictionary! {
                "Im0" => Object::Reference(img_id),
            },
        },
        "Contents" => Object::Reference(content_id),
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1i64,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    });
    doc.trailer.set("Root", Object::Reference(catalog_id));
    doc.save(path).unwrap();
}

fn create_fake_encrypted_pdf(path: &Path) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let page_id = doc.add_object(dictionary! {
        "Type" => "Page",
        "Parent" => Object::Reference(pages_id),
        "MediaBox" => vec![0.0.into(), 0.0.into(), 200.0f32.into(), 200.0f32.into()],
    });
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => vec![Object::Reference(page_id)],
            "Count" => 1i64,
        }),
    );
    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => Object::Reference(pages_id),
    });
    let encrypt_id = doc.add_object(dictionary! {
        "Filter" => "Standard",
        "V" => 2i64,
        "R" => 3i64,
        "P" => -4i64,
    });
    doc.trailer.set("Root", Object::Reference(catalog_id));
    doc.trailer.set("Encrypt", Object::Reference(encrypt_id));
    doc.save(path).unwrap();
}

#[test]
fn bdd_restore_2x_pdf_preserves_physical_mediabox_and_doubles_pixels() {
    let tmp = TempDir::new().unwrap();
    let in_pdf = tmp.path().join("scan.pdf");
    let out_pdf = tmp.path().join("scan-2x.pdf");
    let a4 = PageGeometry {
        width_pt: 595.28,
        height_pt: 841.89,
        rotation_deg: 0,
    };
    write_pdf_from_pages(&[(synthetic_rgb(120, 170), a4)], &in_pdf, 95).unwrap();

    let status = Command::new(cli_bin())
        .args([
            "restore",
            in_pdf.to_str().unwrap(),
            "-o",
            out_pdf.to_str().unwrap(),
            "--scale",
            "2x",
            "--method",
            "classical",
            "--region",
            "text-first",
        ])
        .status()
        .unwrap();
    assert!(status.success(), "restore CLI failed: {status}");
    assert!(out_pdf.is_file());

    let out_info = inspect_input(&out_pdf).unwrap();
    assert_eq!(out_info.page_count, 1);
    let p = &out_info.pages[0];
    assert!(p.single_scan_image);
    assert!(
        (p.width_pt - 595.28).abs() < 0.1 && (p.height_pt - 841.89).abs() < 0.1,
        "unexpected MediaBox: {}x{}",
        p.width_pt,
        p.height_pt
    );
    assert_eq!(p.embedded_image_size, Some((240, 340)));
}

#[test]
fn vector_pdf_renders_with_hayro_and_rotation_is_respected() {
    let tmp = TempDir::new().unwrap();
    let vec_pdf = tmp.path().join("vector.pdf");
    let vec_out = tmp.path().join("vector-out.pdf");
    create_vector_pdf(&vec_pdf);

    let info = inspect_input(&vec_pdf).unwrap();
    assert!(!info.pages[0].single_scan_image);
    let start = Instant::now();
    let (img, geom) = load_page(&vec_pdf, 1, 150.0, 25_000_000).unwrap();
    let elapsed_ms = start.elapsed().as_millis();
    assert!(img.width() > 1200 && img.height() > 1700);
    assert!((geom.width_pt - 595.28).abs() < 0.1);
    eprintln!(
        "hayro A4 150 DPI render elapsed: {elapsed_ms} ms ({}x{})",
        img.width(),
        img.height()
    );

    let status = Command::new(cli_bin())
        .args([
            "restore",
            vec_pdf.to_str().unwrap(),
            "-o",
            vec_out.to_str().unwrap(),
            "--scale",
            "1x",
            "--dpi",
            "72",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(vec_out.is_file());

    let rot_pdf = tmp.path().join("rot90.pdf");
    create_rotated_scan_pdf(&rot_pdf, &synthetic_rgb(60, 100), 90);
    let rot_info = inspect_input(&rot_pdf).unwrap();
    assert_eq!(rot_info.pages[0].rotation_deg, 90);
    assert!((rot_info.pages[0].width_pt - 500.0).abs() < 0.1);
    assert!((rot_info.pages[0].height_pt - 300.0).abs() < 0.1);
    let (rot_img, _) = load_page(&rot_pdf, 1, 150.0, 25_000_000).unwrap();
    assert_eq!((rot_img.width(), rot_img.height()), (100, 60));
}

#[test]
fn bdd_compare_outputs_method_pngs_and_strip() {
    let tmp = TempDir::new().unwrap();
    let in_png = tmp.path().join("sample.png");
    let out_dir = tmp.path().join("cmp");
    synthetic_rgb(80, 60).save(&in_png).unwrap();

    let status = Command::new(cli_bin())
        .args([
            "compare",
            in_png.to_str().unwrap(),
            "-o",
            out_dir.to_str().unwrap(),
            "--methods",
            "original,classical",
            "--scale",
            "1x",
        ])
        .status()
        .unwrap();
    assert!(status.success());
    assert!(out_dir.join("page-0001-original.png").is_file());
    assert!(out_dir.join("page-0001-classical.png").is_file());
    let strip = image::open(out_dir.join("page-0001-compare.png")).unwrap();
    assert_eq!(strip.width(), 80 + 8 + 80);
    assert_eq!(strip.height(), 60);
}

#[test]
fn bdd_errors_on_encrypted_corrupt_missing_model_and_leaves_no_partial_output() {
    let tmp = TempDir::new().unwrap();
    let enc_pdf = tmp.path().join("enc.pdf");
    create_fake_encrypted_pdf(&enc_pdf);
    let out_enc = tmp.path().join("enc-out.pdf");
    let st = Command::new(cli_bin())
        .args(["inspect", enc_pdf.to_str().unwrap()])
        .status()
        .unwrap();
    assert!(!st.success());
    let st2 = Command::new(cli_bin())
        .args([
            "restore",
            enc_pdf.to_str().unwrap(),
            "-o",
            out_enc.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(!st2.success());
    assert!(!out_enc.exists());

    let corrupt = tmp.path().join("bad.pdf");
    fs::write(&corrupt, b"not a valid pdf").unwrap();
    let out_bad = tmp.path().join("bad-out.pdf");
    assert!(!Command::new(cli_bin())
        .args([
            "restore",
            corrupt.to_str().unwrap(),
            "-o",
            out_bad.to_str().unwrap(),
        ])
        .status()
        .unwrap()
        .success());
    assert!(!out_bad.exists());

    let in_png = tmp.path().join("in.png");
    synthetic_rgb(32, 32).save(&in_png).unwrap();
    let out_model = tmp.path().join("model-out.png");
    assert!(!Command::new(cli_bin())
        .args([
            "restore",
            in_png.to_str().unwrap(),
            "-o",
            out_model.to_str().unwrap(),
            "--method",
            "onnx",
            "--model",
            "/nonexistent/missing.onnx",
        ])
        .status()
        .unwrap()
        .success());
    assert!(!out_model.exists());

    // Invalid extension and out-of-range --pages must fail without creating output.
    let bad_ext = tmp.path().join("bad.bmp");
    fs::write(&bad_ext, b"bmp").unwrap();
    let out_ext = tmp.path().join("out.png");
    assert!(!Command::new(cli_bin())
        .args([
            "restore",
            bad_ext.to_str().unwrap(),
            "-o",
            out_ext.to_str().unwrap(),
        ])
        .status()
        .unwrap()
        .success());
    assert!(!out_ext.exists());

    assert!(!Command::new(cli_bin())
        .args([
            "restore",
            in_png.to_str().unwrap(),
            "-o",
            out_model.to_str().unwrap(),
            "--pages",
            "99",
        ])
        .status()
        .unwrap()
        .success());
    assert!(!out_model.exists());
}

#[test]
fn shared_pipeline_preview_progress_and_cancel_work() {
    let tmp = TempDir::new().unwrap();
    let in_pdf = tmp.path().join("two.pdf");
    let out_pdf = tmp.path().join("two-out.pdf");
    let geom = PageGeometry {
        width_pt: 200.0,
        height_pt: 300.0,
        rotation_deg: 0,
    };
    let p = synthetic_rgb(64, 96);
    write_pdf_from_pages(&[(p.clone(), geom), (p.clone(), geom)], &in_pdf, 90).unwrap();

    let mut events = Vec::new();
    let opts = RestoreOptions {
        scale: ScaleMode::X1,
        ..RestoreOptions::default()
    };
    let cancel = AtomicBool::new(false);
    let summary = restore_file(&in_pdf, &out_pdf, &opts, Some(&cancel), |ev| {
        events.push(ev);
    })
    .unwrap();
    assert_eq!(summary.processed_pages, 2);
    assert!(events.len() >= 2);
    assert_eq!(events[0].current_page, 1);
    assert_eq!(events[0].total_pages, 2);

    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let dyn_img = image::DynamicImage::ImageRgb8(p);
    let preview = preview_page(&restorer, &dyn_img, &opts, true).unwrap();
    assert!(preview.mask.is_some());
    assert_eq!((preview.image.width(), preview.image.height()), (64, 96));

    // Pre-cancelled run must fail without writing output.
    let cancel_out = tmp.path().join("cancelled.pdf");
    let cancelled = AtomicBool::new(true);
    let res = restore_file(&in_pdf, &cancel_out, &opts, Some(&cancelled), |_| {});
    assert!(res.is_err());
    assert!(!cancel_out.exists());
}

#[test]
fn bdd_preview_mask_reuses_used_mask_after_despeckle() {
    let mut img = synthetic_rgb(120, 96);
    for y in 86..89 {
        for x in 4..7 {
            img.put_pixel(x, y, Rgb([40, 40, 40]));
        }
    }
    let dyn_img = image::DynamicImage::ImageRgb8(img);
    let opts = RestoreOptions::default();
    let restorer = Restorer::new(RestorerConfig::default()).unwrap();
    let req = opts.to_restore_request().unwrap();
    let res = restorer.restore_image(&dyn_img, &req).unwrap();
    let used = res.used_mask.clone().expect("used mask");
    assert_eq!(
        used.get_pixel(5, 87)[0],
        0,
        "despeckled margin speck must not survive into the used mask"
    );

    let raw_mask = restorer
        .estimate_text_mask(&dyn_img, &opts.text_region)
        .unwrap();
    assert!(
        raw_mask.get_pixel(5, 87)[0] > 0,
        "raw-image estimate must still see the speck, proving despeckle matters"
    );

    let preview = preview_page(&restorer, &dyn_img, &opts, true).unwrap();
    let preview_mask = preview.mask.expect("preview mask");
    assert_eq!(preview_mask.as_raw(), used.as_raw());
    assert_eq!(
        preview.mask_stats.expect("stats").text_pixel_ratio,
        res.mask_stats.expect("stats").text_pixel_ratio
    );
    assert_eq!((preview.image.width(), preview.image.height()), (120, 96));
}

#[test]
fn bdd_cli_whiten_bg_default_and_no_whiten_bg_flag() {
    let tmp = TempDir::new().unwrap();
    let in_png = tmp.path().join("scan.png");
    let out_white = tmp.path().join("white.png");
    let out_kept = tmp.path().join("kept.png");
    synthetic_rgb(120, 96).save(&in_png).unwrap();

    assert!(Command::new(cli_bin())
        .args([
            "restore",
            in_png.to_str().unwrap(),
            "-o",
            out_white.to_str().unwrap(),
            "--scale",
            "1x",
            "--method",
            "classical",
            "--region",
            "text-first",
        ])
        .status()
        .unwrap()
        .success());
    let white_img = image::open(&out_white).unwrap().to_rgb8();
    let wp = white_img.get_pixel(2, 2).0;
    assert!(
        wp[0] >= 252 && wp[1] >= 252 && wp[2] >= 252,
        "default restore must whiten margin, got {wp:?}"
    );

    assert!(Command::new(cli_bin())
        .args([
            "restore",
            in_png.to_str().unwrap(),
            "-o",
            out_kept.to_str().unwrap(),
            "--scale",
            "1x",
            "--method",
            "classical",
            "--region",
            "text-first",
            "--no-whiten-bg",
        ])
        .status()
        .unwrap()
        .success());
    let kept_img = image::open(&out_kept).unwrap().to_rgb8();
    let kp = kept_img.get_pixel(2, 2).0;
    assert!(
        kp[0] < 245,
        "--no-whiten-bg must preserve original margin tone, got {kp:?}"
    );
}

#[test]
fn bdd_cli_webp_input_output_and_quality_flag() {
    let tmp = TempDir::new().unwrap();
    let in_png = tmp.path().join("scan.png");
    let out_webp = tmp.path().join("restored.webp");
    let out_png = tmp.path().join("from-webp.png");
    synthetic_rgb(96, 72).save(&in_png).unwrap();

    let status = Command::new(cli_bin())
        .args([
            "restore",
            in_png.to_str().unwrap(),
            "-o",
            out_webp.to_str().unwrap(),
            "--scale",
            "1x",
            "--webp-quality",
            "90",
        ])
        .status()
        .unwrap();
    assert!(status.success(), "restore to WebP must succeed");
    let decoded = image::open(&out_webp).expect("output must be a valid WebP");
    assert_eq!((decoded.width(), decoded.height()), (96, 72));

    let inspect = Command::new(cli_bin())
        .args(["inspect", out_webp.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(inspect.status.success());
    assert!(
        String::from_utf8_lossy(&inspect.stdout).contains("WebP"),
        "inspect should report WebP, got: {}",
        String::from_utf8_lossy(&inspect.stdout)
    );

    let status = Command::new(cli_bin())
        .args([
            "restore",
            out_webp.to_str().unwrap(),
            "-o",
            out_png.to_str().unwrap(),
            "--scale",
            "1x",
        ])
        .status()
        .unwrap();
    assert!(status.success(), "restore from WebP to PNG must succeed");
    let png = image::open(&out_png).unwrap();
    assert_eq!((png.width(), png.height()), (96, 72));

    let bad_out = tmp.path().join("bad-quality.webp");
    assert!(!Command::new(cli_bin())
        .args([
            "restore",
            in_png.to_str().unwrap(),
            "-o",
            bad_out.to_str().unwrap(),
            "--webp-quality",
            "0",
        ])
        .status()
        .unwrap()
        .success());
    assert!(!bad_out.exists());
}
