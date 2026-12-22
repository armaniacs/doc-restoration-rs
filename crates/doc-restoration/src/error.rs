use thiserror::Error;

/// Structured errors returned by the `doc-restoration` library.
#[derive(Debug, Error)]
pub enum RestorationError {
    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("model load error: {0}")]
    ModelLoadError(String),

    #[error(
        "image too large: {width}x{height} ({pixels} pixels exceeds limit {max_pixels})"
    )]
    ImageTooLarge {
        width: u32,
        height: u32,
        pixels: u64,
        max_pixels: u64,
    },

    #[error("unsupported feature: {0}")]
    UnsupportedFeature(String),

    #[error("inference error: {0}")]
    InferenceError(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("operation cancelled")]
    Cancelled,
}
