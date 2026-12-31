use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use doc_restoration::{BackgroundPolicy, ClassicalConfig, ClassicalPreset, ScaleMode};
use doc_restoration_cli::{
    compare_file, inspect_input, parse_compare_methods, restore_file, AppError, MethodChoice,
    RegionChoice, RestoreOptions,
};

#[derive(Debug, Parser)]
#[command(
    name = "doc-restoration",
    version,
    about = "Pure-Rust text-first 1x/2x document restoration CLI for PDF, JPEG, PNG, and WebP"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliScale {
    #[value(name = "1x")]
    X1,
    #[value(name = "2x")]
    X2,
}

impl From<CliScale> for ScaleMode {
    fn from(v: CliScale) -> Self {
        match v {
            CliScale::X1 => ScaleMode::X1,
            CliScale::X2 => ScaleMode::X2,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliMethod {
    Original,
    Classical,
    Onnx,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliRegion {
    #[value(name = "text-first")]
    TextFirst,
    #[value(name = "full-page")]
    FullPage,
}

impl From<CliRegion> for RegionChoice {
    fn from(v: CliRegion) -> Self {
        match v {
            CliRegion::TextFirst => RegionChoice::TextFirst,
            CliRegion::FullPage => RegionChoice::FullPage,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliStrength {
    Mild,
    Standard,
    Crisp,
}

impl From<CliStrength> for ClassicalPreset {
    fn from(v: CliStrength) -> Self {
        match v {
            CliStrength::Mild => ClassicalPreset::Mild,
            CliStrength::Standard => ClassicalPreset::Standard,
            CliStrength::Crisp => ClassicalPreset::Crisp,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_restore_options(
    method: MethodChoice,
    scale: CliScale,
    region: CliRegion,
    strength: CliStrength,
    no_despeckle: bool,
    no_whiten_bg: bool,
    pages: Option<String>,
    dpi: f32,
    jpeg_quality: u8,
    webp_quality: u8,
) -> RestoreOptions {
    let mut classical = ClassicalConfig::from_preset(strength.into());
    if no_despeckle {
        classical.despeckle_max_area = 0;
    }
    RestoreOptions {
        scale: scale.into(),
        method,
        region: region.into(),
        background: if no_whiten_bg {
            BackgroundPolicy::KeepOriginal
        } else {
            BackgroundPolicy::WhitenPaper
        },
        classical,
        dpi,
        jpeg_quality,
        webp_quality,
        pages,
        ..RestoreOptions::default()
    }
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Inspect page count, physical dimensions (pt), embedded image size, and estimated DPI.
    Inspect {
        input: PathBuf,
        #[arg(long)]
        json: bool,
    },

    /// Restore a PDF, JPEG, PNG, or WebP file.
    Restore {
        input: PathBuf,
        #[arg(short = 'o', long = "output")]
        output: PathBuf,
        #[arg(long, value_enum, default_value = "1x")]
        scale: CliScale,
        #[arg(long, value_enum, default_value = "classical")]
        method: CliMethod,
        #[arg(long)]
        model: Option<PathBuf>,
        #[arg(long = "model-sha256")]
        model_sha256: Option<String>,
        #[arg(long = "tile-size", default_value_t = 256)]
        tile_size: usize,
        #[arg(long, default_value_t = 16)]
        overlap: usize,
        #[arg(long, value_enum, default_value = "text-first")]
        region: CliRegion,
        #[arg(long, value_enum, default_value = "standard")]
        strength: CliStrength,
        #[arg(long = "no-despeckle")]
        no_despeckle: bool,
        #[arg(long = "no-whiten-bg")]
        no_whiten_bg: bool,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long, default_value_t = 150.0)]
        dpi: f32,
        #[arg(long = "jpeg-quality", default_value_t = 90)]
        jpeg_quality: u8,
        #[arg(long = "webp-quality", default_value_t = 90)]
        webp_quality: u8,
    },

    /// Compare multiple restoration methods side by side for visual inspection.
    Compare {
        input: PathBuf,
        #[arg(short = 'o', long = "output")]
        output_dir: PathBuf,
        #[arg(long, default_value = "original,classical")]
        methods: String,
        #[arg(long, value_enum, default_value = "1x")]
        scale: CliScale,
        #[arg(long, value_enum, default_value = "text-first")]
        region: CliRegion,
        #[arg(long, value_enum, default_value = "standard")]
        strength: CliStrength,
        #[arg(long = "no-despeckle")]
        no_despeckle: bool,
        #[arg(long = "no-whiten-bg")]
        no_whiten_bg: bool,
        #[arg(long = "tile-size", default_value_t = 256)]
        tile_size: usize,
        #[arg(long, default_value_t = 16)]
        overlap: usize,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long, default_value_t = 150.0)]
        dpi: f32,
    },
}

fn run(cli: Cli) -> Result<(), AppError> {
    match cli.command {
        Commands::Inspect { input, json } => {
            let info = inspect_input(&input)?;
            if json {
                let text = serde_json::to_string_pretty(&info)
                    .map_err(|e| AppError::InvalidInput(e.to_string()))?;
                println!("{text}");
            } else {
                println!("format: {:?}, pages: {}", info.format, info.page_count);
                for p in info.pages {
                    let img_desc = match p.embedded_image_size {
                        Some((w, h)) => format!("{w}x{h}"),
                        None => "vector/mixed".to_string(),
                    };
                    let dpi_desc = match p.estimated_dpi {
                        Some(d) => format!("{d:.1}"),
                        None => "n/a".to_string(),
                    };
                    println!(
                        "  page {}: {:.2}x{:.2} pt, rotate={} deg, single_scan={}, image={}, est_dpi={}",
                        p.page_number,
                        p.width_pt,
                        p.height_pt,
                        p.rotation_deg,
                        p.single_scan_image,
                        img_desc,
                        dpi_desc
                    );
                }
            }
            Ok(())
        }
        Commands::Restore {
            input,
            output,
            scale,
            method,
            model,
            model_sha256,
            tile_size,
            overlap,
            region,
            strength,
            no_despeckle,
            no_whiten_bg,
            pages,
            dpi,
            jpeg_quality,
            webp_quality,
        } => {
            let method_choice = match method {
                CliMethod::Original => MethodChoice::Original,
                CliMethod::Classical => MethodChoice::Classical,
                CliMethod::Onnx => {
                    let model_path = model.ok_or_else(|| {
                        AppError::InvalidInput(
                            "--model <path> is required when --method onnx".into(),
                        )
                    })?;
                    MethodChoice::Onnx {
                        model_path,
                        expected_sha256: model_sha256,
                        tile_size,
                        overlap,
                    }
                }
            };
            let opts = build_restore_options(
                method_choice,
                scale,
                region,
                strength,
                no_despeckle,
                no_whiten_bg,
                pages,
                dpi,
                jpeg_quality,
                webp_quality,
            );
            let summary = restore_file(&input, &output, &opts, None, |ev| {
                eprintln!("[{}/{}] {}", ev.current_page, ev.total_pages, ev.phase);
            })?;
            println!(
                "restored {} page(s) to {} in {} ms",
                summary.processed_pages,
                summary.output_path.display(),
                summary.elapsed_ms
            );
            if !summary.fallback_pages.is_empty() {
                println!(
                    "notice: no text region detected (safe fallback used) on page(s): {:?}",
                    summary.fallback_pages
                );
            }
            Ok(())
        }
        Commands::Compare {
            input,
            output_dir,
            methods,
            scale,
            region,
            strength,
            no_despeckle,
            no_whiten_bg,
            tile_size,
            overlap,
            pages,
            dpi,
        } => {
            let parsed_methods = parse_compare_methods(&methods, tile_size, overlap)?;
            let opts = build_restore_options(
                MethodChoice::Classical,
                scale,
                region,
                strength,
                no_despeckle,
                no_whiten_bg,
                pages,
                dpi,
                RestoreOptions::default().jpeg_quality,
                RestoreOptions::default().webp_quality,
            );
            let summary = compare_file(&input, &output_dir, &parsed_methods, &opts, |ev| {
                eprintln!("[{}/{}] {}", ev.current_page, ev.total_pages, ev.phase);
            })?;
            println!(
                "compared {} method(s) across {} page(s) into {} ({} files, {} ms)",
                summary.method_labels.len(),
                summary.pages,
                summary.output_dir.display(),
                summary.written_files.len(),
                summary.elapsed_ms
            );
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_and_compare_share_option_construction() {
        let restore_like = build_restore_options(
            MethodChoice::Classical,
            CliScale::X2,
            CliRegion::FullPage,
            CliStrength::Crisp,
            true,
            true,
            Some("1-2".to_string()),
            200.0,
            90,
            90,
        );
        let compare_like = build_restore_options(
            MethodChoice::Classical,
            CliScale::X2,
            CliRegion::FullPage,
            CliStrength::Crisp,
            true,
            true,
            Some("1-2".to_string()),
            200.0,
            RestoreOptions::default().jpeg_quality,
            RestoreOptions::default().webp_quality,
        );
        assert_eq!(
            serde_json::to_value(&restore_like).unwrap(),
            serde_json::to_value(&compare_like).unwrap()
        );
        let left = restore_like.to_restore_request().unwrap();
        let right = compare_like.to_restore_request().unwrap();
        assert_eq!(format!("{left:?}"), format!("{right:?}"));
        assert_eq!(restore_like.classical.despeckle_max_area, 0);
        assert_eq!(restore_like.background, BackgroundPolicy::KeepOriginal);
        assert_eq!(restore_like.dpi, 200.0);
    }
}
