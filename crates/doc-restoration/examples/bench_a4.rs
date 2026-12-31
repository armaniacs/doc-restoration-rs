//! Release benchmark harness for A4 150 DPI synthetic document restoration.
//!
//! Outputs one JSON line per benchmark target so runs can be wrapped with
//! `/usr/bin/time -l` (macOS) or `/usr/bin/time -v` (Linux) for isolated peak RSS.
//!
//! Example:
//!   cargo build --release -p doc-restoration --example bench_a4
//!   /usr/bin/time -l target/release/examples/bench_a4 --only classical-1x --runs 3
//!
//! Stage breakdown (`--stages`) requires the `profile` feature:
//!   cargo build --release -p doc-restoration --example bench_a4 --features profile
//!   target/release/examples/bench_a4 --only classical-1x --runs 5 --stages

use std::env;
use std::path::PathBuf;
use std::time::Instant;

#[cfg(feature = "tract")]
use doc_restoration::ModelManifest;
use doc_restoration::{
    ClassicalConfig, RegionPolicy, RestorationMethod, RestoreRequest, Restorer, RestorerConfig,
    ScaleMode, TextRegionConfig,
};
use image::{DynamicImage, Rgb, RgbImage};
use rayon::ThreadPoolBuilder;

struct BenchConfig {
    model_dir: Option<PathBuf>,
    only: Option<String>,
    full_page: bool,
    threads: usize,
    runs: usize,
    override_size: Option<(u32, u32)>,
    stages: bool,
    hash: bool,
}

fn synthetic_a4_page(width: u32, height: u32) -> DynamicImage {
    let mut img = RgbImage::from_pixel(width, height, Rgb([238, 236, 231]));
    let margin_x = width / 12;
    let margin_y = height / 14;
    let step_y = (height / 36).max(16);
    let glyph_w = (width / 70).max(8);
    let glyph_h = (step_y * 2 / 3).max(10);
    let pitch_x = glyph_w + 4;

    // Text-like strokes across the page body.
    let mut y = margin_y;
    while y + glyph_h < height - margin_y {
        let row_end = if (y / step_y) % 2 == 0 {
            width - margin_x
        } else {
            (width * 2) / 3
        };
        let mut x = margin_x;
        while x + glyph_w < row_end {
            for dy in 0..glyph_h {
                img.put_pixel(x, y + dy, Rgb([72, 72, 72]));
                if x + 1 < width {
                    img.put_pixel(x + 1, y + dy, Rgb([78, 78, 78]));
                }
                if x + glyph_w - 2 < width {
                    img.put_pixel(x + glyph_w - 2, y + dy, Rgb([74, 74, 74]));
                }
            }
            for dx in 0..glyph_w {
                img.put_pixel(x + dx, y, Rgb([72, 72, 72]));
                img.put_pixel(x + dx, y + glyph_h / 2, Rgb([78, 78, 78]));
            }
            x += pitch_x;
        }
        y += step_y;
    }

    // Color photo/diagram patch in the bottom-right corner.
    let px0 = (width * 2) / 3;
    let py0 = (height * 3) / 4;
    let pw = width / 4;
    let ph = height / 6;
    for dy in 0..ph {
        for dx in 0..pw {
            let r = (140 + (dx * 90) / pw.max(1)).min(255) as u8;
            let g = (70 + (dy * 100) / ph.max(1)).min(255) as u8;
            let b = (55 + ((dx + dy) * 70) / (pw + ph).max(1)).min(255) as u8;
            if px0 + dx < width && py0 + dy < height {
                img.put_pixel(px0 + dx, py0 + dy, Rgb([r, g, b]));
            }
        }
    }
    DynamicImage::ImageRgb8(img)
}

fn parse_size(raw: &str) -> Result<(u32, u32), String> {
    let (w, h) = raw
        .split_once('x')
        .ok_or_else(|| format!("expected WxH for --size, got {raw}"))?;
    let w = w
        .parse::<u32>()
        .map_err(|e| format!("invalid width in --size: {e}"))?;
    let h = h
        .parse::<u32>()
        .map_err(|e| format!("invalid height in --size: {e}"))?;
    if w == 0 || h == 0 {
        return Err("--size dimensions must be > 0".to_string());
    }
    Ok((w, h))
}

fn parse_args() -> Result<BenchConfig, String> {
    let mut cfg = BenchConfig {
        model_dir: None,
        only: None,
        full_page: false,
        threads: 0,
        runs: 3,
        override_size: None,
        stages: false,
        hash: false,
    };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--model-dir" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--model-dir requires a path".to_string())?;
                cfg.model_dir = Some(PathBuf::from(v));
            }
            "--only" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--only requires a target name".to_string())?;
                cfg.only = Some(v);
            }
            "--region" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--region requires text-first or full-page".to_string())?;
                match v.as_str() {
                    "text-first" => cfg.full_page = false,
                    "full-page" => cfg.full_page = true,
                    other => return Err(format!("invalid --region: {other}")),
                }
            }
            "--threads" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--threads requires an integer".to_string())?;
                cfg.threads = v
                    .parse::<usize>()
                    .map_err(|e| format!("invalid --threads: {e}"))?;
            }
            "--runs" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--runs requires an integer".to_string())?;
                cfg.runs = v
                    .parse::<usize>()
                    .map_err(|e| format!("invalid --runs: {e}"))?;
                if cfg.runs == 0 {
                    return Err("--runs must be >= 1".to_string());
                }
            }
            "--size" => {
                let v = args
                    .next()
                    .ok_or_else(|| "--size requires WxH".to_string())?;
                cfg.override_size = Some(parse_size(&v)?);
            }
            "--stages" => cfg.stages = true,
            "--hash" => cfg.hash = true,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(cfg)
}

fn region_policy(full_page: bool) -> (RegionPolicy, &'static str) {
    if full_page {
        (RegionPolicy::FullPage, "full-page")
    } else {
        (
            RegionPolicy::TextPrioritized(TextRegionConfig::default()),
            "text-first",
        )
    }
}

fn measure_target(
    name: &str,
    req: &RestoreRequest,
    in_size: (u32, u32),
    region_label: &str,
    cfg: &BenchConfig,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let img = synthetic_a4_page(in_size.0, in_size.1);
    let restorer = Restorer::new(RestorerConfig {
        threads: cfg.threads,
        use_plan_cache: true,
        ..RestorerConfig::default()
    })?;

    #[cfg(feature = "profile")]
    let mut stage_runs: Vec<std::collections::BTreeMap<&'static str, f64>> = Vec::new();

    #[allow(unused_mut)]
    let mut run_once = || -> Result<(u32, u32, f64), Box<dyn std::error::Error + Send + Sync>> {
        #[cfg(feature = "profile")]
        let _ = doc_restoration::profile::take();
        let t0 = Instant::now();
        let res = restorer.restore_image(&img, req)?;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        #[cfg(feature = "profile")]
        {
            let mut per_run: std::collections::BTreeMap<&'static str, f64> =
                std::collections::BTreeMap::new();
            for rec in doc_restoration::profile::take() {
                *per_run.entry(rec.name).or_insert(0.0) += rec.elapsed.as_secs_f64() * 1000.0;
            }
            if cfg.stages {
                stage_runs.push(per_run);
            }
        }
        Ok((res.image.width(), res.image.height(), ms))
    };

    let (ow, oh, warmup_ms) = run_once()?;
    let mut times = Vec::with_capacity(cfg.runs);
    for _ in 0..cfg.runs {
        let (_, _, ms) = run_once()?;
        times.push(ms);
    }
    #[cfg(feature = "profile")]
    if cfg.stages && !stage_runs.is_empty() {
        stage_runs.remove(0); // drop the warmup run
    }
    times.sort_by(|a, b| a.total_cmp(b));
    let min_ms = times[0];
    let max_ms = times[times.len() - 1];
    let median_ms = times[times.len() / 2];

    let stages_json = {
        #[cfg(feature = "profile")]
        {
            if cfg.stages {
                let mut per_name: std::collections::BTreeMap<&'static str, Vec<f64>> =
                    std::collections::BTreeMap::new();
                for run in &stage_runs {
                    for (k, &v) in run {
                        per_name.entry(k).or_default().push(v);
                    }
                }
                let mut medians: Vec<(&'static str, f64)> = per_name
                    .into_iter()
                    .map(|(k, mut vs)| {
                        vs.sort_by(|a, b| a.total_cmp(b));
                        (k, vs[vs.len() / 2])
                    })
                    .collect();
                medians.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
                let body = medians
                    .iter()
                    .map(|(k, v)| format!("\"{k}\":{v:.3}"))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(",\"stages_ms\":{{{body}}}")
            } else {
                String::new()
            }
        }
        #[cfg(not(feature = "profile"))]
        {
            String::new()
        }
    };

    let hash_json = if cfg.hash {
        use sha2::{Digest, Sha256};
        let res = restorer.restore_image(&img, req)?;
        let rgb = res.image.to_rgb8();
        let digest = Sha256::digest(rgb.as_raw());
        let mut hex = String::with_capacity(64);
        for b in digest {
            hex.push_str(&format!("{b:02x}"));
        }
        format!(",\"output_sha256\":\"{hex}\"")
    } else {
        String::new()
    };

    println!(
        "{{\"target\":\"{name}\",\"input\":\"{}x{}\",\"output\":\"{ow}x{oh}\",\"region\":\"{region_label}\",\"threads\":{},\"runs\":{},\"warmup_ms\":{warmup_ms:.2},\"median_ms\":{median_ms:.2},\"min_ms\":{min_ms:.2},\"max_ms\":{max_ms:.2}{stages_json}{hash_json}}}",
        in_size.0, in_size.1, cfg.threads, cfg.runs
    );
    Ok(())
}

fn run_all(cfg: &BenchConfig) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if cfg.stages {
        #[cfg(not(feature = "profile"))]
        return Err("--stages requires building bench_a4 with `--features profile`".into());
    }
    let wants = |name: &str| match cfg.only.as_deref() {
        None => true,
        Some(only) => only == name,
    };
    let (region, region_label) = region_policy(cfg.full_page);

    let mut matched = false;
    if wants("classical-1x") {
        matched = true;
        let req = RestoreRequest::new(
            ScaleMode::X1,
            RestorationMethod::Classical(ClassicalConfig::default()),
            region.clone(),
        );
        let sz = cfg.override_size.unwrap_or((1240, 1754));
        measure_target("classical-1x", &req, sz, region_label, cfg)?;
    }
    if wants("classical-2x") {
        matched = true;
        let req = RestoreRequest::new(
            ScaleMode::X2,
            RestorationMethod::Classical(ClassicalConfig::default()),
            region.clone(),
        );
        let sz = cfg.override_size.unwrap_or((620, 877));
        measure_target("classical-2x", &req, sz, region_label, cfg)?;
    }

    if let Some(ref model_dir) = cfg.model_dir {
        #[cfg(not(feature = "tract"))]
        {
            let _ = model_dir;
            return Err("ONNX benchmarks require default feature `tract`".into());
        }
        #[cfg(feature = "tract")]
        {
            let manifest = ModelManifest::official()?;
            for entry in &manifest.models {
                if !wants(&entry.id) {
                    continue;
                }
                matched = true;
                let spec = entry.to_model_spec_in_dir(model_dir)?;
                let default_sz = match entry.scale {
                    ScaleMode::X1 => (1240, 1754),
                    ScaleMode::X2 => (620, 877),
                };
                let sz = cfg.override_size.unwrap_or(default_sz);
                let req = RestoreRequest::new(
                    entry.scale,
                    RestorationMethod::OnnxModel(spec),
                    region.clone(),
                );
                measure_target(&entry.id, &req, sz, region_label, cfg)?;
            }
        }
    }

    if !matched {
        return Err(format!("no benchmark target matched {:?}", cfg.only).into());
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let cfg = parse_args()?;
    if cfg.threads > 0 {
        let pool = ThreadPoolBuilder::new().num_threads(cfg.threads).build()?;
        pool.install(|| run_all(&cfg))
    } else {
        run_all(&cfg)
    }
}
