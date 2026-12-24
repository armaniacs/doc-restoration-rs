# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1] - 2026-12-24

### Added
- One-command idempotent release automation (`make release`, `make release-check`, `make package-check`, and bash 3.2-compatible `scripts/release.sh`) with manifest SHA-256 asset checks, package auditing, git tag/GitHub Release/crates.io idempotency, and CI script syntax/help checks.
- Automated local home-path leak guard in `.github/workflows/ci.yml` and `scripts/release.sh`.

### Changed
- Scrubbed local home directory paths from PBI result docs and script examples, generalized repository visibility notes, and bumped workspace version to `0.1.1` (compatible with existing `v0.1.0` official ONNX models).

## [0.1.0] - 2026-12-24

### Added
- Pure-Rust core crate `doc-restoration` (`0.1.0`, `MIT OR Apache-2.0`, default `tract` feature with `tract-onnx = "=0.23.11"`): 1x/2x restoration abstraction, print-like classical presets (`mild`, `standard`, `crisp`) with isolated margin despeckle, text-prioritized soft mask with monochrome halftone guard (`estimate_halftone_guard`), ONNX monochrome tint clamp (`clamp_invented_chroma`), tiled `tract-onnx` inference with plan cache, and `Send + Sync` batch API (PBI-34, PBI-37c).
- Official metadata-only model manifest API (`ModelManifest`, `ModelEntry`, `MANIFEST_SCHEMA_VERSION`, `OFFICIAL_MANIFEST_JSON`, embedded `crates/doc-restoration/manifest.json`) with schema/uniqueness/path-traversal/HTTPS/semver/size/SHA-256 validation and offline local-store resolution (PBI-25).
- Standalone `crates/doc-restoration/examples/pdfukei_adapter.rs`, A4 150 DPI benchmark harness `crates/doc-restoration/examples/bench_a4.rs`, opt-in real-model E2E test (`DOCRES_TEST_MODEL_DIR`), crate-bundled `LICENSE-MIT` / `LICENSE-APACHE` / `NOTICE`, and CI package-contents auditing (PBI-25).
- Publication and integration docs: `docs/pdfukei-integration.md`, `docs/release-checklist.md`, and `docs/eval/2026-12-24-v0.1.0-eval-and-bench.md`.
- Pure-Rust PDF/JPEG/PNG pipeline and CLI `doc-restoration-cli` (`inspect`, `restore`, `compare`, physical MediaBox preservation on 2x PDF reconstruction) (PBI-35).
- Tauri v2 desktop visual-evaluation GUI `doc-restoration-gui` with zero-build Vanilla HTML/CSS/ES Modules frontend, multi-file tabs, A/B split/side-by-side/mask/diff-highlight modes, physical synchronized zoom, export, 3-OS CI, and automated macOS WKWebView smoke check (PBI-36).
- Round 2 synthetic research pipeline extensions (`research/doc-restoration/`): OFL-1.1 Mincho + Gothic fonts, `faded-scan` degradation, exact 2x2 area-averaged 2x LR/HR pairs, text-weighted/edge/stroke/enclosed-hole counter/chroma losses, residual-split auxiliary mask head (`aux_residual_split`), synthetic monochrome halftone augmentation, and multi-font H3 glyph fidelity checks (PBI-37, PBI-37b, PBI-37c).
- Round 1 research benchmark, evaluation harness, prototype, literature/license survey, second-order degradation, and stroke-loss ablation assets (PBI-21 through PBI-24, PBI-28 through PBI-30).

### Notes
- Model weights (`.onnx`, `.pt`, `.pth`, `.safetensors`), datasets, and private scan images are never bundled in Git or the crates.io tarball. Official v0.1.0 ONNX models are distributed via GitHub Release `v0.1.0` with SHA-256 verification.
- Published `doc-restoration = "=0.1.0"` on crates.io (`2026-12-23T22:45:20Z`) and created GitHub Release `v0.1.0`.
