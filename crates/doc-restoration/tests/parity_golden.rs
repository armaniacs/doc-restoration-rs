//! Golden SHA-256 parity regression tests for the public Classical restoration path.
//!
//! Fixture specification:
//! - All fixtures are generated deterministically in memory with `RgbImage`, starting from
//!   a uniform paper color and filling every pixel via bounded integer arithmetic.
//! - Each fixture contains paper speckles (fixed-seed xorshift64), four rows of text-like
//!   strokes and crossbars, a line-art frame with a diagonal, a halftone checkerboard patch,
//!   and a saturated color gradient patch.
//! - Sizes: `small_160x120` (below the row-parallel threshold) and `page_384x256`
//!   (98,304 pixels, above the row-parallel threshold of 65,536 elements).
//! - Request: `ClassicalConfig::default()`, `RegionPolicy::TextPrioritized` with the default
//!   `TextRegionConfig`, and `BackgroundPolicy::WhitenPaper`.
//! - Restorer: `threads = 0` (automatic rayon parallelism) and `threads = 1` (sequential),
//!   with all other `RestorerConfig` fields left at their defaults.
//!
//! Golden update procedure:
//! - Update values only for an intentional output-spec change. Run the test, copy the
//!   `actual` SHA-256 values from the failure message into `GOLDEN`, and explain the output
//!   change in the PR title/body.
//! - Never regenerate goldens just to silence an unexplained mismatch.
//! - Keep the fixture generator, request configuration, and golden table in sync; if the
//!   fixtures change, every golden value must be re-verified and the reason documented.

use doc_restoration::{
    BackgroundPolicy, ClassicalConfig, RegionPolicy, RestorationMethod, RestoreRequest, Restorer,
    RestorerConfig, ScaleMode, TextRegionConfig,
};
use image::{DynamicImage, Rgb, RgbImage};
use sha2::{Digest, Sha256};

struct FixtureSpec {
    name: &'static str,
    width: u32,
    height: u32,
    seed: u64,
}

const FIXTURES: &[FixtureSpec] = &[
    FixtureSpec {
        name: "small_160x120",
        width: 160,
        height: 120,
        seed: 0x9E37_79B9_7F4A_7C15,
    },
    FixtureSpec {
        name: "page_384x256",
        width: 384,
        height: 256,
        seed: 0xD1B5_4A32_D192_ED03,
    },
];

struct GoldenCase<'a> {
    fixture: &'static str,
    scale: ScaleMode,
    expected_sha256: &'a str,
}

const GOLDEN: &[GoldenCase<'static>] = &[
    GoldenCase {
        fixture: "small_160x120",
        scale: ScaleMode::X1,
        expected_sha256: "6e750d9cbd909ef5178d9790ec713eabccf2687328f10c6d6899c8d97e57bd26",
    },
    GoldenCase {
        fixture: "page_384x256",
        scale: ScaleMode::X1,
        expected_sha256: "f899773058edf42e357ece0214a77df2d64c78fd09f1bde635a08eef4477dc1a",
    },
    GoldenCase {
        fixture: "small_160x120",
        scale: ScaleMode::X2,
        expected_sha256: "b5846d08c4098616c1f58dd27ca6bef7eef880b3fd5ec769c926c4ab50ef025d",
    },
    GoldenCase {
        fixture: "page_384x256",
        scale: ScaleMode::X2,
        expected_sha256: "34096d92d023d814a840002cf07a39e663ad44805c088a599e0623f963c72440",
    },
];

struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x2545_F491_4F6C_DD1D
            } else {
                seed
            },
        }
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        (x >> 32) as u32
    }
}

fn fixture(spec: &FixtureSpec) -> DynamicImage {
    let (w, h) = (spec.width, spec.height);
    let mut img = RgbImage::from_pixel(w, h, Rgb([236, 234, 228]));
    let mut rng = XorShift64::new(spec.seed);

    // Deterministic paper speckle: roughly 1 in 29 pixels darkened by 4..=10.
    for y in 0..h {
        for x in 0..w {
            let v = rng.next_u32();
            if v % 29 == 0 {
                let d = 4 + (v % 7) as u8;
                img.put_pixel(x, y, Rgb([236 - d, 234 - d, 228 - d]));
            }
        }
    }

    // Text-like strokes (vertical stems with crossbars) in the upper band.
    let margin_x = (w / 12).max(2);
    let text_end_x = (w * 2 / 3).max(margin_x + 8);
    let stem_step = (w / 22).max(5);
    let stroke_h = (h / 26).max(5);
    let first_row = (h / 12).max(2);
    let row_gap = (h / 11).max(stroke_h + 2);
    for row_idx in 0..4u32 {
        let y0 = first_row + row_idx * row_gap;
        let shade = 52 + row_idx as u8 * 9;
        for x in (margin_x..text_end_x).step_by(stem_step as usize) {
            for dy in 0..stroke_h {
                let yy = y0 + dy;
                if yy < h {
                    img.put_pixel(x, yy, Rgb([shade, shade, shade]));
                    if x + 1 < w {
                        img.put_pixel(x + 1, yy, Rgb([shade, shade, shade]));
                    }
                }
            }
            let bar_y = y0 + stroke_h / 2;
            if bar_y < h {
                for dx in 0..stroke_h {
                    if x + dx < w {
                        img.put_pixel(x + dx, bar_y, Rgb([shade, shade, shade]));
                    }
                }
            }
        }
    }

    // Line-art frame with a diagonal in the lower-left region.
    let lx0 = w / 10;
    let lx1 = (w * 38 / 100).max(lx0 + 8).min(w - 1);
    let ly0 = h * 58 / 100;
    let ly1 = (h * 92 / 100).min(h - 1);
    let line = Rgb([70, 70, 70]);
    for x in lx0..=lx1 {
        img.put_pixel(x, ly0, line);
        img.put_pixel(x, ly1, line);
    }
    for y in ly0..=ly1 {
        img.put_pixel(lx0, y, line);
        img.put_pixel(lx1, y, line);
    }
    let diag = (lx1 - lx0).min(ly1 - ly0);
    for t in 0..diag {
        img.put_pixel(lx0 + t, ly0 + t, Rgb([84, 82, 80]));
    }

    // Halftone checkerboard patch in the lower-middle region.
    let hx0 = w * 43 / 100;
    let hx1 = (w * 62 / 100).min(w);
    let hy0 = h * 58 / 100;
    let hy1 = (h * 92 / 100).min(h);
    for y in hy0..hy1 {
        for x in hx0..hx1 {
            let cell = ((x - hx0) / 2 + (y - hy0) / 2) % 2;
            let v = if cell == 0 { 128u8 } else { 208u8 };
            img.put_pixel(x, y, Rgb([v, v, v]));
        }
    }

    // Saturated color gradient patch in the lower-right region.
    let cx0 = w * 66 / 100;
    let cx1 = (w * 95 / 100).max(cx0 + 1).min(w);
    let cy0 = h * 58 / 100;
    let cy1 = (h * 95 / 100).min(h);
    let cw = (cx1 - cx0).max(1);
    let ch = (cy1 - cy0).max(1);
    for y in cy0..cy1 {
        for x in cx0..cx1 {
            let r = 158 + (56 * (x - cx0) / cw) as u8;
            let g = 52 + (60 * (y - cy0) / ch) as u8;
            let b = 44 + (40 * ((x - cx0) + (y - cy0)) / (cw + ch)) as u8;
            img.put_pixel(x, y, Rgb([r, g, b]));
        }
    }

    DynamicImage::ImageRgb8(img)
}

fn fixture_spec(name: &str) -> &'static FixtureSpec {
    FIXTURES
        .iter()
        .find(|spec| spec.name == name)
        .unwrap_or_else(|| panic!("unknown fixture '{name}'"))
}

fn scale_label(scale: ScaleMode) -> &'static str {
    match scale {
        ScaleMode::X1 => "1x",
        ScaleMode::X2 => "2x",
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;

    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(&mut hex, "{byte:02x}").expect("writing to String cannot fail");
    }
    hex
}

fn restore_sha256(page: &DynamicImage, scale: ScaleMode, threads: usize) -> (String, Vec<u8>) {
    let restorer = Restorer::new(RestorerConfig {
        threads,
        ..RestorerConfig::default()
    })
    .expect("restorer");
    let req = RestoreRequest::new(
        scale,
        RestorationMethod::Classical(ClassicalConfig::default()),
        RegionPolicy::TextPrioritized(TextRegionConfig::default()),
    )
    .with_background(BackgroundPolicy::WhitenPaper);
    let result = restorer.restore_image(page, &req).expect("restore_image");
    assert!(
        !result.fallback_triggered,
        "fixture must not trigger safe fallback (scale={}, threads={threads})",
        scale_label(scale)
    );
    let rgb = result.image.to_rgb8();
    assert_eq!(
        (rgb.width(), rgb.height()),
        (
            page.width() * scale.factor() as u32,
            page.height() * scale.factor() as u32
        ),
        "unexpected output dimensions (scale={}, threads={threads})",
        scale_label(scale)
    );
    (sha256_hex(rgb.as_raw()), rgb.into_raw())
}

fn golden_mismatch_message(
    spec: &FixtureSpec,
    scale: ScaleMode,
    threads: usize,
    expected: &str,
    actual: &str,
) -> Option<String> {
    (expected != actual).then(|| {
        format!(
            "golden SHA-256 mismatch: fixture='{}' size={}x{} scale={} threads={threads} expected={expected} actual={actual}",
            spec.name,
            spec.width,
            spec.height,
            scale_label(scale),
        )
    })
}

fn collect_golden_failures(scale: ScaleMode, golden: &[GoldenCase<'_>]) -> Vec<String> {
    let mut failures = Vec::new();
    let mut checked = 0usize;
    for case in golden.iter().filter(|case| case.scale == scale) {
        let spec = fixture_spec(case.fixture);
        let page = fixture(spec);
        let (parallel_hash, parallel_pixels) = restore_sha256(&page, scale, 0);
        let (sequential_hash, sequential_pixels) = restore_sha256(&page, scale, 1);
        if parallel_hash != sequential_hash || parallel_pixels != sequential_pixels {
            failures.push(format!(
                "thread mismatch for fixture='{}' size={}x{} scale={} threads=0 hash={parallel_hash} threads=1 hash={sequential_hash} pixels_equal={}",
                spec.name,
                spec.width,
                spec.height,
                scale_label(scale),
                parallel_pixels == sequential_pixels,
            ));
        }
        for (threads, actual) in [
            (0usize, parallel_hash.as_str()),
            (1usize, sequential_hash.as_str()),
        ] {
            if let Some(message) =
                golden_mismatch_message(spec, scale, threads, case.expected_sha256, actual)
            {
                failures.push(message);
            }
        }
        checked += 1;
    }
    if checked == 0 {
        failures.push(format!(
            "no golden cases registered for scale {}",
            scale_label(scale)
        ));
    }
    failures
}

#[test]
fn bdd_classical_1x_golden_sha256_is_stable() {
    let failures = collect_golden_failures(ScaleMode::X1, GOLDEN);
    assert!(
        failures.is_empty(),
        "golden parity failures:\n{}",
        failures.join("\n")
    );
}

#[test]
fn bdd_classical_2x_threads_parallel_and_sequential_match_golden() {
    let failures = collect_golden_failures(ScaleMode::X2, GOLDEN);
    assert!(
        failures.is_empty(),
        "golden parity failures:\n{}",
        failures.join("\n")
    );
}

#[test]
fn bdd_tampered_golden_value_fails_with_fixture_size_expected_and_actual() {
    let base = &GOLDEN[0];
    let mut tampered_bytes = base.expected_sha256.as_bytes().to_vec();
    let last = tampered_bytes.len() - 1;
    tampered_bytes[last] = if tampered_bytes[last] == b'0' {
        b'1'
    } else {
        b'0'
    };
    let tampered_hash = String::from_utf8(tampered_bytes).expect("valid utf8");
    assert_ne!(tampered_hash, base.expected_sha256);

    let tampered = [GoldenCase {
        fixture: base.fixture,
        scale: base.scale,
        expected_sha256: &tampered_hash,
    }];
    let failures = collect_golden_failures(base.scale, &tampered);
    assert!(
        !failures.is_empty(),
        "one-char-tampered golden must produce a mismatch failure"
    );

    let spec = fixture_spec(base.fixture);
    let page = fixture(spec);
    let (actual, _) = restore_sha256(&page, base.scale, 0);
    for message in &failures {
        assert!(
            message.contains(spec.name),
            "message must include fixture name: {message}"
        );
        assert!(
            message.contains(&format!("{}x{}", spec.width, spec.height)),
            "message must include fixture size: {message}"
        );
        assert!(
            message.contains(&tampered_hash),
            "message must include expected SHA-256: {message}"
        );
        assert!(
            message.contains(&actual),
            "message must include actual SHA-256: {message}"
        );
    }
}
