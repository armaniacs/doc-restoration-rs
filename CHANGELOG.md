# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed
- Classical pipeline throughput (PBI-53..55, A4 150 DPI single page, Apple Silicon M1;
  raw rounds, commands and second-fixture hash in
  `docs/eval/2027-01-02-classical-perf-round3.md` / `-results.json`):
  1x interleaved A/B median (4 rounds, no rounds excluded, all rounds improved)
  73.76ms -> 59.70ms (-19.1%), 2x 52.46ms -> 47.16ms (-10.1%),
  1x single-threaded 233.13ms -> 189.84ms (-18.6%), 1x retired instructions
  11.48B -> 9.83B (-14.3%), 1x peak RSS ~169.8MB -> ~141.6MB (-16.6%).
  Outputs are bit-identical (1x/2x and 800x600 SHA-256 unchanged for threads=0
  and threads=1).
  - Binary morphology uses 64-bit bitset dilation with a source-work parallelism
    gate (`halftone.guard_dilate` 2.21 -> 1.06ms, `specks.dilate_r10`
    2.00 -> 0.99ms); `label_components` enumerates runs directly instead of
    materializing a per-pixel run-id plane (`specks.label` 2.63 -> 1.41ms).
  - Horizontal box-blur prefix sums and van Herk/Gil-Werman sweeps interleave
    four independent rows; per-pixel `%`/`/` loops were replaced with nested
    row/x loops; 1x no longer clones the working image for whiten/blend.
  - RGB blurred planes are no longer materialized: the vertical box blur and
    chroma/color-protection map run in one fixed 256-row band pass
    (`analysis.blurred_rgb_chroma`), and the halftone core f32 plane is removed.
- Research report: `docs/research/2027-01-02-performance-techniques-survey.md`.

### Notes
- `profile` feature stage-name migration: `analysis.blurred_rgb` +
  `analysis.chroma_pointwise` are merged into `analysis.blurred_rgb_chroma`
  (with nested `analysis.blurred_rgb_vertical`), and `analysis.ht_core_f32` was
  removed. Other stage names (`analysis.fullres.pass`, `analysis.ht_halo`,
  `classical.*`, `mask.*`, `halftone.*`, `box_blur.*`, `dilate.*`) are unchanged.
- Rejected after interleaved A/B measurements (details in
  `pbi/archive/2027-01-02-55-backlog-fused-rgb-blur-chroma-results.md`):
  whiten+blend+snap single-loop fusion (instructions -3.9% but wall +2.6%
  parallel / +7% sequential), classical fine_blur+sharpen_out fusion (wall
  +1.8%), and ring-buffered small-radius dilation (no measurable gain).

## [0.4.3] - 2027-01-01

### Added
- WebP image input and output in the CLI and GUI (PBI-49): CLI `inspect` / `restore` /
  `compare` accept `.webp` files, `restore -o out.webp` writes lossy WebP via the pure-Rust
  `webp-lossy` encoder, and `--webp-quality` (default 90, 1..=100) controls quality. The GUI
  opens `.webp` files and offers PNG / JPEG / WebP filters in the export dialog; the existing
  quality field is shared as "JPEG / WebP quality". WebP image output is single-page only,
  matching PNG/JPEG. The core `doc-restoration` crate stays format-agnostic and the default
  build remains pure Rust.

### Changed
- Classical pipeline throughput (PBI-51 and PBI-52, A4 150 DPI single page, Apple Silicon):
  1x median 98.4ms -> 80.5ms (about -18%, interleaved A/B rounds) with bit-identical output.
  - Small-radius max filter (`dilate_max_f32_small`, r = 1..=3): the horizontal pass now
    splits edges/interior and uses fixed tap counts per radius, letting LLVM vectorize; the
    single-plane microbenchmark improves r=1 1.99ms -> 0.98ms, r=2 2.53ms -> 1.38ms,
    r=3 3.22ms -> 2.00ms. The van Herk / Gil-Werman body is split into
    `dilate_max_f32_vhg`; the r <= 3 switch point was re-measured and kept.
  - Paper background reuse: when despeckle leaves the image unchanged it returns the luma
    plane and radius-12 paper background it computed, and the restorer reuses them for
    halftone masking and classical restoration (only when `ClassicalConfig::blur_radius == 12`,
    e.g. the Mild/Standard presets). When specks were removed or the radius differs, the
    background is recomputed from the post-despeckle image as before.

### Notes
- `webp-lossy` 0.2.0 (MIT OR Apache-2.0) and `image-webp` (MIT OR Apache-2.0) are newly
  recorded in `NOTICE`. Existing PNG/JPEG/PDF output behavior is unchanged.
- A fused box_blur experiment (PBI-50) was rejected after parallel A/B showed no gain or a
  regression (1.47ms split vs 1.51-1.62ms fused); details are in
  `pbi/archive/2027-01-01-50-backlog-box-blur-fused-bands-results.md`.

## [0.4.2] - 2026-12-31

### Added
- Feature-gated stage timing profiler (`profile` feature, disabled by default) with
  `doc_restoration::profile` (`scope`/`take`) and `bench_a4 --stages` to record per-stage
  medians as JSON, plus `bench_a4 --hash` for output SHA-256 parity checks (PBI-46).
  Default builds compile the instrumentation out (`profile_scope!` expands to the expression).

### Changed
- Classical 1x `whiten_paper_background` / `snap_near_white_paper` skip the identity
  `BilinearMap` and read the analysis planes directly when the analysis and output sizes
  match. Pixel output is bit-identical to v0.4.1 (SHA-256 parity verified for 1x/2x and
  threads=1), while retired instructions drop about 6% and process CPU about 2% (PBI-47).

### Notes
- A fused RGB unpack + box blur experiment (PBI-48) measured slower (5.93ms -> 7.96ms) and
  was not adopted; details are in `pbi/archive/2026-12-31-48-backlog-rgb-blur-fusion-results.md`.
- No model changes: official `v0.1.0` ONNX models and `crates/doc-restoration/manifest.json`
  are unchanged and remain compatible.

## [0.4.1] - 2026-12-30

### Fixed
- GUI e2e smoke: the WKWebView smoke could report a watchdog-only timeout on a busy
  machine (both the app and its WebContent process sit idle at 0% CPU after the
  driver injection; the injected JS never runs - a non-deterministic WebKit
  message-delivery stall, reproduced under synthetic CPU load). The in-app watchdog
  timeout is raised 90s -> 300s (hang detection unchanged), `scripts/e2e-gui.sh`
  now skips the smoke with a warning while the machine is saturated
  (`FORCE_GUI_SMOKE=1` overrides) and retries once after a failed attempt
  (`GUI_SMOKE_ATTEMPTS`), and timestamped smoke milestone logs on stderr make the
  pre-driver phase observable for future triage.

## [0.4.0] - 2026-12-29

### Changed
- Classical pipeline throughput (PBI-44 and follow-ups, A4 150 DPI single page, Apple Silicon):
  classical-1x 112.7ms -> 86.8ms median (-23.0%) and classical-2x 124.4ms -> 56.4ms median (-54.7%).
  Thread-pinned sequential (`threads == 1`) is unchanged in behavior and stays fully sequential.
  - Max filter (`dilate_max_f32`): van Herk / Gil-Werman block decomposition replaces the
    radius-gated ring/deque paths for both horizontal and vertical passes, so dilate now runs
    for any radius through one code path. Small radii (r <= 3) use a fused direct kernel that
    skips the auxiliary planes.
  - Component labeling (`label_components`, used by despeckle and seed-speck filtering): the
    sequential BFS flood fill is replaced by run-based union-find, parallelized over fixed
    256-row bands with a sequential boundary merge. Per-pixel component membership and size
    are pure functions of the mask, so parallel and sequential outputs are bit-identical.
  - Vertical box blur: row bands are fixed at 256 rows and each band re-seeds its sliding
    window sum, making the vertical pass row-parallel while keeping parallel and sequential
    outputs bit-identical.
  - 2x upscale (`upscale_original_2x`) and the feather-blend mask resample: the `image` crate's
    single-threaded `resize` (CatmullRom / Triangle) is replaced by row-parallel internal
    implementations (precomputed-tap Catmull-Rom 2x separable convolutions, inline bilinear
    mask sampling).
  - Coarse grid scan, halftone core conversion, and the text mask final reduce are parallelized;
    the mask fallback decision stays exact (integer high-count), only the reported
    `mask_stats.mean_weight` combines per-band partial sums in band order.

### Breaking Changes
- Pixel-level outputs of the classical pipeline may differ from v0.3.x by rounding: vertical box
  blur band re-seeding reorders FP additions, CatmullRom 2x upscale uses an in-house sampler
  (a = -0.5, per-pixel fixed-weight convolution), the feather-blend mask resample uses inline
  bilinear sampling instead of the `image` crate Triangle filter, and speck component pixel
  enumeration order changed from BFS to scan order. Parallel and sequential execution remain
  bit-identical to each other at the same version, and the 2x/1x quality invariants are covered
  by tests.
- `mask_stats.mean_weight` (reported statistic only; it does not influence pixel output or the
  fallback decision) may differ in the last ulp from v0.3.x because the sum is now combined
  from per-band partial sums.

### Notes
- A4 150 DPI benchmark details and stage breakdown: `pbi/archive/2026-12-29-44-backlog-dilate-vertical-pass-allocation.md` and its results memo.

## [0.3.0] - 2026-12-26

### Added
- `RestorationResult::used_mask: Option<GrayImage>` exposes the text soft mask actually used for blending (`TextPrioritized` / `CustomMask`; `None` for `FullPage`, `Original`, and safe fallback). CLI/GUI previews now reuse this mask instead of re-estimating from the raw image, so the displayed overlay matches the despeckled input used by restoration (PBI-39).

### Changed
- GUI preview cache now stores `Arc<RenderedSide>` (image + mask + metadata) instead of encoded PNG data URLs, computes diff overlays directly from `RgbImage` inputs, and enforces byte budgets on both page and preview caches (`gui/src-tauri/src/main.rs`, PBI-41). IPC response JSON shape is unchanged.
- Shared `doc-restoration-cli` app layer adds `PdfSession` and `InputDocument` (`crates/doc-restoration-cli/src/pdf.rs`, `src/pipeline.rs`, PBI-42): PDFs are parsed once per document, page info/loads reuse the session, and the `hayro` fallback reuses cached file bytes instead of rereading the file per page. GUI caches documents by path with count/byte limits. Existing `inspect_pdf` / `load_pdf_page_image` / `load_page` functions remain compatible wrappers.
- Deduplicated option conversion, tile invariants, image primitives, and test fixtures (PBI-40): CLI restore/compare share one `RestoreOptions` builder; `MethodChoice::to_model_spec` is the single ONNX spec conversion; GUI preview cache keys derive from normalized `RestoreOptions` fields; tile validation lives in `types::validate_tile_overlap`; bilinear sampling and blurred RGB planes live in shared internal modules; test ONNX/synthetic PDF builders are shared under `test_support`.
- ONNX model verification and plan lifecycle split (PBI-43): `Restorer` resolves and verifies a model once per session (pinned verified bytes), caches plans with one single-flight per `(sha256, tile_size, scale)`, and reuses both across pages/parallel batches without rereading or rehashing. `ModelManifest::to_model_spec_in_dir` / `to_model_spec_from_bytes` now return `ModelSource::VerifiedBytes` so manifest-verified assets are not rehashed by `Restorer`.

### Breaking Changes
- `RestorationResult` adds `used_mask`. Callers constructing `RestorationResult` literals must specify it (or consume results via `Restorer`). GUI mask overlay is no longer shown for `FullPage` or `Original` previews because no blend mask was used.
- `ModelSource::Bytes` now stores `Arc<Vec<u8>>` (still constructed via `ModelSpec::from_bytes(Vec<u8>, ...)`), and a new `ModelSource::VerifiedBytes { bytes, sha256 }` variant represents manifest-verified model bytes. `Restorer` session behavior is pinned: after a model is first resolved, replacing the file on disk does not affect that `Restorer` instance (create a new `Restorer` to re-verify new files).

### Notes
- A4 150 DPI benchmark and v0.2.0 comparison: [docs/eval/2026-12-26-v0.3.0-eval-and-bench.md](docs/eval/2026-12-26-v0.3.0-eval-and-bench.md). Official `v0.1.0` ONNX models and `crates/doc-restoration/manifest.json` are unchanged (crate-only patch line release, model `min_crate_version` remains `0.1.0`).

## [0.2.0] - 2026-12-25

### Added
- Protection-aware, print-ready paper background whitening (`BackgroundPolicy::WhitenPaper` default / `KeepOriginal`) via `RestoreRequest::background`, `RestoreRequest::new`, and `RestoreRequest::with_background` (`crates/doc-restoration/src/paper.rs`): 2D illumination-plane detrending with outlier rejection and morphological closing normalizes margins and scanner shading to pure white `RGB(255, 255, 255)` while protecting saturated graphics, yellow boxes, dense monochrome halftones, and interior light-gray shaded fills. Both `text-first` and `full-page` apply `snap_near_white_paper` on unprotected near-white neutral pixels; `Original` and safe fallbacks preserve the raw image.
- CLI `--no-whiten-bg` flag for `restore` and `compare` (`crates/doc-restoration-cli`), plus GUI print-white background checkbox (`紙地白化（印刷）`) wired to `PreviewCacheKey` and covered by automated WKWebView smoke testing (`whitenBg=ok`).
- Dev-profile optimization `[profile.dev.package.doc-restoration] opt-level = 2` in workspace `Cargo.toml` (reducing dev WKWebView smoke runtime from 90s timeout to ~15.5s and speeding up unit/E2E tests 5-8x).
- CI path filtering (`.github/workflows/ci.yml`) skipping macOS/Windows GUI builds on docs/site/research-only PRs (#25).
- Research harnesses for PBI-31 (region-limited and 90-degree vertical rotation 3-path comparison; `full_page` won all metrics/speed, rotation rejected) and PBI-32 (rights-clean real-capture protocol/audit/alignment harness; physical print/scan marked N/A) (#26).
- External zero-shot benchmark harness (PBI-38): PubLayNet `validation` 20-page baseline (`v0.1.0` frozen models) and local `hal-utokyo/Manga109-s` evaluation harness with license-ack and <20%-per-volume guards (#24).
- Multi-scale 2x candidate training config (`small_text_augment`), unit test, and PubLayNet/synthetic `val` head-to-head evaluation report (`v0.2.0-rc`, weights kept outside Git) (#27).

### Changed
- Regenerated GitHub Pages demo WebP assets (`site/assets/demo/`) with print-white background whitening (`3044.5 KiB -> 2515.8 KiB`, `-528.7 KiB`).

### Breaking Changes
- `RestoreRequest` adds `pub background: BackgroundPolicy`. Callers constructing `RestoreRequest` literals should switch to `RestoreRequest::new(...)` (optionally chained with `.with_background(...)`) or specify `background` explicitly.

### Notes
- Fully compatible with existing official `v0.1.0` ONNX models (`crates/doc-restoration/manifest.json` unchanged at `release_tag: "v0.1.0"`, `min_crate_version: "0.1.0"`). This is a crate-only release.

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
