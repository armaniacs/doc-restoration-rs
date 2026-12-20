//! Loads an ONNX model with tract, runs it over a batch of tiles stored as raw little-endian
//! f32 (N x 3 x T x T), writes the outputs in the same layout and prints a JSON timing report.

use std::fs;
use std::process::ExitCode;
use std::time::Instant;
use tract_onnx::prelude::*;

struct Args {
    model: String,
    input: String,
    output: String,
    tile: usize,
    warmup: usize,
    repeat: usize,
}

fn parse_args() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let model = it
        .next()
        .ok_or("usage: docres-tract-harness <model.onnx> --input F --output F --tile T")?;
    let (mut input, mut output, mut tile, mut warmup, mut repeat) =
        (None, None, None, 1usize, 1usize);
    while let Some(flag) = it.next() {
        let value = it
            .next()
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag.as_str() {
            "--input" => input = Some(value),
            "--output" => output = Some(value),
            "--tile" => tile = Some(value.parse::<usize>().map_err(|e| e.to_string())?),
            "--warmup" => {
                warmup = value
                    .parse()
                    .map_err(|e: std::num::ParseIntError| e.to_string())?
            }
            "--repeat" => {
                repeat = value
                    .parse()
                    .map_err(|e: std::num::ParseIntError| e.to_string())?
            }
            other => return Err(format!("unknown flag {other}")),
        }
    }
    Ok(Args {
        model,
        input: input.ok_or("--input is required")?,
        output: output.ok_or("--output is required")?,
        tile: tile.ok_or("--tile is required")?,
        warmup,
        repeat: repeat.max(1),
    })
}

fn median(values: &mut Vec<f64>) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    values[values.len() / 2]
}

fn run(args: &Args) -> TractResult<serde_json::Value> {
    let t = args.tile;
    let load_start = Instant::now();
    let model = tract_onnx::onnx()
        .model_for_path(&args.model)?
        .with_input_fact(
            0,
            InferenceFact::dt_shape(f32::datum_type(), tvec!(1, 3, t, t)),
        )?
        .into_optimized()?
        .into_runnable()?;
    let load_ms = load_start.elapsed().as_secs_f64() * 1000.0;

    let bytes = fs::read(&args.input)?;
    let per_tile = 3 * t * t;
    if bytes.len() % (per_tile * 4) != 0 || bytes.is_empty() {
        anyhow::bail!(
            "input size {} is not a multiple of one tile ({} bytes)",
            bytes.len(),
            per_tile * 4
        );
    }
    let floats: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let tiles = floats.len() / per_tile;

    let run_tile = |i: usize| -> TractResult<Vec<f32>> {
        let slice = floats[i * per_tile..(i + 1) * per_tile].to_vec();
        let input: Tensor = tract_ndarray::Array4::from_shape_vec((1, 3, t, t), slice)?.into();
        let result = model.run(tvec!(input.into()))?;
        Ok(result[0]
            .to_plain_array_view::<f32>()?
            .iter()
            .cloned()
            .collect())
    };

    let mut output = Vec::with_capacity(floats.len());
    let cold_start = Instant::now();
    for i in 0..tiles {
        output.extend(run_tile(i)?);
    }
    let cold_total_ms = cold_start.elapsed().as_secs_f64() * 1000.0;
    if output.iter().any(|v| !v.is_finite()) {
        anyhow::bail!("model produced non-finite values");
    }

    for _ in 0..args.warmup {
        run_tile(0)?;
    }
    let mut per_tile_ms = Vec::new();
    for _ in 0..args.repeat {
        for i in 0..tiles.min(4) {
            let start = Instant::now();
            run_tile(i)?;
            per_tile_ms.push(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
    let warm_median_ms = median(&mut per_tile_ms);

    let mut out_bytes = Vec::with_capacity(output.len() * 4);
    for v in &output {
        out_bytes.extend_from_slice(&v.to_le_bytes());
    }
    fs::write(&args.output, out_bytes)?;

    Ok(serde_json::json!({
        "tiles": tiles,
        "tile": t,
        "load_optimize_ms": load_ms,
        "first_pass_total_ms": cold_total_ms,
        "warm_per_tile_median_ms": warm_median_ms,
        "tract_version": "0.23.11",
    }))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}
