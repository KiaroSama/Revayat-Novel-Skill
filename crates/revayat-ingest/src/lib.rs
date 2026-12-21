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

pub use assets::read_utf8_text;
pub use assets::write_new as publish_input;
pub use epub::read_epub;
pub use error::IngestError;
pub use ocr::{
    MINERU_SOURCE_FILENAME, OcrPage, OcrToken, import_mineru, import_mineru_with_assets,
    import_mineru_with_source, locate_tesseract, locate_tool, parse_tesseract_tsv,
    run_tesseract_tsv,
};
pub use ocr_layout::{OcrLayout, RasterBasis, scan_layout};
pub use ocr_review::{
    MAX_OCR_BYTES, OCR_ADOPTION_FILENAME, OcrReviewIndex, charge_ocr_sidecar, publish_ocr_sidecar,
    read_pdf_with_reviewed_ocr, verify_ocr_source_page, verify_pdf_derivations,
    verify_reviewed_ocr_page,
};
pub use pdf::{
    PdfBookmark, PdfDestination, PdfLink, PdfNavigation, PdfPageSummary, PdfSummary, inspect_pdf,
    native_scan_rasters, read_pdf, read_pdf_navigation, render_pdf_pages, render_pdf_selection,
    rendered_pdf_font_names, verify_rendered_pdf_pages,
};
pub use pdf_pages::{PDF_SOURCE_FILENAME, PdfSourcePage, split_source_pages, stage_pdf_source};
pub use scan_clean::{ScanSurvey, clean, preview, survey};
pub use web::{
    FetchedPage, fetch_url, import_html_files, import_url, import_url_snapshot,
    import_url_with_image_hosts, parse_html_chapter,
};
