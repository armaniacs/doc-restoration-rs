//! Pure-Rust text-first 1x/2x document restoration and super-resolution library.
//!
//! ```
//! use doc_restoration::{
//!     ClassicalConfig, RegionPolicy, RestorationMethod, RestoreRequest,
//!     Restorer, RestorerConfig, ScaleMode, TextRegionConfig,
//! };
//! use image::{DynamicImage, Rgb, RgbImage};
//!
//! let restorer = Restorer::new(RestorerConfig::default()).unwrap();
//! let img = DynamicImage::ImageRgb8(RgbImage::from_pixel(32, 32, Rgb([240, 240, 240])));
//! let res = restorer.restore_image(&img, &RestoreRequest {
//!     scale: ScaleMode::X1,
//!     method: RestorationMethod::Classical(ClassicalConfig::default()),
//!     region: RegionPolicy::TextPrioritized(TextRegionConfig::default()),
//! }).unwrap();
//! assert_eq!((res.image.width(), res.image.height()), (32, 32));
//! ```

mod classical;
pub mod error;
mod mask;
mod onnx;
pub mod restorer;
#[cfg(any(feature = "tract", test))]
mod tiling;
pub mod types;

pub use error::RestorationError;
pub use restorer::Restorer;
pub use types::{
    ClassicalConfig, ClassicalPreset, MaskStats, ModelSource, ModelSpec, RegionPolicy,
    RestorationMethod, RestorationResult, RestoreRequest, RestorerConfig, ScaleMode,
    TextRegionConfig,
};
