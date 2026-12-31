//! Shared pure-Rust PDF/JPEG/PNG/WebP pipeline for `doc-restoration` CLI and GUI.

pub mod error;
pub mod options;
pub mod pdf;
pub mod pipeline;

pub use error::AppError;
pub use options::{
    detect_input_format, detect_output_format, parse_compare_methods, parse_page_range,
    InputFormat, MethodChoice, OutputFormat, ProgressEvent, RegionChoice, RestoreOptions,
};
pub use pdf::{
    inspect_pdf, load_pdf_page_image, page_media_boxes, write_pdf_from_pages, DocumentInfo,
    PageGeometry, PageInfo, PdfSession,
};
pub use pipeline::{
    compare_file, inspect_input, load_page, preview_page, restore_file, save_image_atomic,
    CompareSummary, InputDocument, PagePreview, RestoreSummary,
};
