use doc_restoration::RestorationError;
use thiserror::Error;

/// Structured errors shared by the CLI and future Tauri GUI.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("unsupported format: {0}")]
    UnsupportedFormat(String),

    #[error("unsupported PDF: {0}")]
    UnsupportedPdf(String),

    #[error(transparent)]
    Restoration(#[from] RestorationError),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("operation cancelled")]
    Cancelled,
}
