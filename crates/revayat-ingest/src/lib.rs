#![forbid(unsafe_code)]

mod assets;
pub mod compute;
mod dom;
mod epub;
mod error;
mod ocr;
mod ocr_layout;
mod ocr_review;
mod pdf;
mod pdf_pages;
mod scan_clean;
mod web;

pub use assets::write_new as publish_input;
pub use epub::read_epub;
pub use error::IngestError;
pub use ocr::{
    OcrPage, OcrToken, import_mineru, import_mineru_with_assets, locate_tesseract, locate_tool,
    parse_tesseract_tsv, run_tesseract_tsv,
};
pub use ocr_layout::{OcrLayout, RasterBasis, scan_layout};
pub use ocr_review::{read_pdf_with_reviewed_ocr, verify_reviewed_ocr_page};
pub use pdf::{
    PdfPageSummary, PdfSummary, inspect_pdf, native_scan_rasters, read_pdf, render_pdf_pages,
    render_pdf_selection,
};
pub use pdf_pages::{PDF_SOURCE_FILENAME, PdfSourcePage, split_source_pages, stage_pdf_source};
pub use scan_clean::{ScanSurvey, clean, preview, survey};
pub use web::{FetchedPage, fetch_url, import_html_files, import_url, parse_html_chapter};
