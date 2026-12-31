//! Pure-Rust text-first 1x/2x document restoration and super-resolution library.
//!
//! ```
//! use doc_restoration::{
//!     BackgroundPolicy, ClassicalConfig, ModelManifest, RegionPolicy, RestorationMethod,
//!     RestoreRequest, Restorer, RestorerConfig, ScaleMode, TextRegionConfig,
//! };
//! use image::{DynamicImage, Rgb, RgbImage};
//!
//! let manifest = ModelManifest::official().unwrap();
//! assert!(manifest.get("text-first-1x-aux-v0.1.0").is_some());
//!
//! let restorer = Restorer::new(RestorerConfig::default()).unwrap();
//! let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(32, 32, Rgb([240, 240, 240])));
//! let res = restorer.restore_image(&img, &RestoreRequest::new(
//!     ScaleMode::X1,
//!     RestorationMethod::Classical(ClassicalConfig::default()),
//!     RegionPolicy::TextPrioritized(TextRegionConfig::default()),
//! ).with_background(BackgroundPolicy::WhitenPaper)).unwrap();
//! assert_eq!((res.image.width(), res.image.height()), (32, 32));
//! ```

/// Times `$expr` as a named stage when the `profile` feature is enabled.
/// With the default feature set this expands to `$expr` with no runtime cost.
macro_rules! profile_scope {
    ($name:literal, $expr:expr) => {{
        #[cfg(feature = "profile")]
        let _profile_scope_guard = $crate::profile::scope($name);
        $expr
    }};
}
pub(crate) use profile_scope;

mod classical;
pub mod error;
mod interp;
pub mod manifest;
mod mask;
mod onnx;
mod paper;
mod parallel;
#[cfg(feature = "profile")]
pub mod profile;
pub mod restorer;
#[cfg(all(test, feature = "tract"))]
mod test_support;
#[cfg(any(feature = "tract", test))]
mod tiling;
pub mod types;

pub use error::RestorationError;
pub use manifest::{ModelEntry, ModelManifest, MANIFEST_SCHEMA_VERSION, OFFICIAL_MANIFEST_JSON};
pub use restorer::Restorer;
pub use types::{
    BackgroundPolicy, ClassicalConfig, ClassicalPreset, MaskStats, ModelSource, ModelSpec,
    RegionPolicy, RestorationMethod, RestorationResult, RestoreRequest, RestorerConfig, ScaleMode,
    TextRegionConfig,
};
