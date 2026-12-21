use std::path::Path;

use revayat_core::{BookDocument, PageState, RunState, SourceFormat};

use super::{PagePlan, load_plan, page_books, preview_path, receipt, record};
use crate::{
    PipelineError,
    page_jobs::{ScanReview, require_scanned_review},
};

pub(super) fn require_bound_scan_reviews(
    work: &Path,
    book: &BookDocument,
    plan: &PagePlan,
) -> Result<(), PipelineError> {
    if plan.jobs.iter().any(|job| job.ocr_review_sha256.is_some()) {
        let scan = ScanReview::default();
        let subsets = page_books(book)?;
        for job in plan
            .jobs
            .iter()
            .filter(|job| job.ocr_review_sha256.is_some())
        {
            require_scanned_review(work, job, &subsets[&job.page], &scan)?;
        }
    }
    Ok(())
}

pub(crate) fn all_pdf_pages_accepted(
    work: &Path,
    book: &BookDocument,
    state: &RunState,
    scan: &ScanReview,
) -> Result<bool, PipelineError> {
    if book.source_format != SourceFormat::Pdf {
        return Ok(true);
    }
    let plan = load_plan(work, book)?;
    let subsets = page_books(book)?;
    for job in &plan.jobs {
        let entry = record(state, job.page)?;
        let subset = &subsets[&job.page];
        if entry.state != PageState::Accepted
            || entry.source != job.source
            || receipt::require_translation(work, job.page, entry, subset).is_err()
            || receipt::require_preview(&preview_path(work, job.page), entry).is_err()
            || receipt::require_review(work, job, entry).is_err()
            || require_scanned_review(work, job, subset, scan).is_err()
        {
            return Ok(false);
        }
    }
    Ok(true)
}
