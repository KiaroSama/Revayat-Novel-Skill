use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    time::Duration,
};

use revayat_core::{
    Block, BookDocument, MAX_REPAIR_ATTEMPTS, PageRecord, PageState, RunState, SignoffState,
    SourceFormat, TranslationStage, load_book, published_digest, sha256_bytes, sha256_file,
};
use revayat_ingest::{PDF_SOURCE_FILENAME, PdfSourcePage, split_source_pages};
use serde::{Deserialize, Serialize};

use crate::{
    PipelineError,
    chunk::{self, ChunkBudget, Worksheet},
    merge::{self, MergeReport},
    page_evidence, page_jobs, storage,
    units::walk,
};

pub use crate::page_evidence::PageRenderEvidence;

const PAGES_DIR: &str = "pages";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageJob {
    pub page: u32,
    pub source: String,
    pub unit_ids: Vec<String>,
    pub sheet: Worksheet,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_sheets: Vec<Worksheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_pdf: Option<PdfSourcePage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ocr_review_sha256: Option<String>,
}

impl PageJob {
    fn sheets(&self) -> impl Iterator<Item = &Worksheet> {
        std::iter::once(&self.sheet).chain(&self.additional_sheets)
    }

    fn answers(&self, work: &Path) -> Result<Vec<(Worksheet, Worksheet)>, PipelineError> {
        self.sheets()
            .filter(|sheet| !sheet.units.is_empty())
            .map(|sheet| {
                let reply = chunk::read_reply(&work.join(PAGES_DIR), sheet)?;
                merge::validate_reply(sheet, &reply)?;
                Ok((sheet.clone(), reply))
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PagePlan {
    pub source_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_format: Option<SourceFormat>,
    pub budget: ChunkBudget,
    pub jobs: Vec<PageJob>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagesStatus {
    pub pages: BTreeMap<u32, PageState>,
    pub signoff: SignoffState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VisualReview {
    pub preview_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visual_sha256: Option<String>,
    pub layout_matches: bool,
    pub text_readable: bool,
    pub direction_correct: bool,
    pub images_preserved: bool,
    pub notes_preserved: bool,
}

impl VisualReview {
    fn passes(&self) -> bool {
        self.layout_matches
            && self.text_readable
            && self.direction_correct
            && self.images_preserved
            && self.notes_preserved
    }
}

fn book_path(work: &Path) -> PathBuf {
    work.join(revayat_core::BOOK_FILENAME)
}
fn manifest_path(work: &Path) -> PathBuf {
    work.join(PAGES_DIR).join(chunk::MANIFEST_FILENAME)
}
fn preview_path(work: &Path, page: u32) -> PathBuf {
    work.join("previews").join(format!("page-{page:04}.docx"))
}
fn review_path(work: &Path, page: u32) -> PathBuf {
    work.join(PAGES_DIR).join(format!("review-{page:04}.json"))
}

fn page_books(book: &BookDocument) -> Result<BTreeMap<u32, BookDocument>, PipelineError> {
    let mut pages = BTreeMap::<u32, BookDocument>::new();
    for chapter in &book.chapters {
        let spans: Vec<_> = chapter
            .blocks
            .split(|block| matches!(block, Block::PageBreak { .. }))
            .collect();
        let explicit = chapter
            .provenance
            .as_ref()
            .map(|p| p.pages.as_slice())
            .unwrap_or_default();
        let start = chapter.index.max(1);
        if (book.source_format == SourceFormat::Pdf || explicit.len() > 1)
            && explicit.len() != spans.len()
        {
            return Err(PipelineError::Workflow(format!(
                "no block-to-page boundaries for chapter {}",
                chapter.id
            )));
        }
        for (i, blocks) in spans.into_iter().enumerate() {
            let offset =
                u32::try_from(i).map_err(|_| PipelineError::Workflow("too many pages".into()))?;
            let number = explicit
                .get(i)
                .map(|entry| entry.page_number)
                .or_else(|| {
                    explicit
                        .first()
                        .map_or(Some(start), |entry| Some(entry.page_number))
                        .and_then(|first| first.checked_add(offset))
                })
                .ok_or_else(|| PipelineError::Workflow("page numbering overflow".into()))?;
            let page = pages.entry(number).or_insert_with(|| {
                let mut page = book.clone();
                page.title.clear();
                page.chapters.clear();
                page.footnotes.clear();
                page.assets.clear();
                page
            });
            let mut part = chapter.clone();
            if i > 0 {
                part.title.clear();
            }
            part.blocks = blocks.to_vec();
            if let Some(provenance) = &mut part.provenance {
                provenance.pages.retain(|entry| entry.page_number == number);
            }
            page.chapters.push(part);
        }
    }
    if let Some(mut entry) = pages.first_entry() {
        entry.get_mut().title.clone_from(&book.title);
    }
    for page in pages.values_mut() {
        let mut refs = BTreeSet::new();
        let mut assets = BTreeSet::new();
        let mut inspect = |block: &Block| {
            refs.extend(
                block
                    .runs()
                    .iter()
                    .filter_map(|run| run.footnote_ref.clone()),
            );
        };
        for chapter in &page.chapters {
            walk(&chapter.blocks, &mut inspect);
        }
        page.footnotes.extend(
            book.footnotes
                .iter()
                .filter(|note| refs.contains(&note.id))
                .cloned(),
        );
        let mut inspect_asset = |block: &Block| {
            if let Block::Image { asset_id, .. } = block {
                assets.insert(asset_id.clone());
            }
        };
        for chapter in &page.chapters {
            walk(&chapter.blocks, &mut inspect_asset);
        }
        for note in &page.footnotes {
            walk(&note.blocks, &mut inspect_asset);
        }
        page.assets.extend(
            book.assets
                .iter()
                .filter(|asset| assets.contains(&asset.id))
                .cloned(),
        );
    }
    Ok(pages)
}

fn source_id(book: &BookDocument) -> Result<String, PipelineError> {
    // Translations can replace runs and add notes, but cannot redefine page ownership.
    let chapters: Vec<_> = book
        .chapters
        .iter()
        .map(|chapter| {
            let mut blocks = Vec::new();
            walk(&chapter.blocks, &mut |block| {
                blocks.push((
                    block.id().to_owned(),
                    matches!(block, Block::PageBreak { .. }),
                ))
            });
            (&chapter.id, chapter.index, &chapter.provenance, blocks)
        })
        .collect();
    Ok(sha256_bytes(&serde_json::to_vec(&(
        &book.source_sha256,
        &book.page_geometry,
        &book.assets,
        chapters,
    ))?))
}

fn page_hash(page: &BookDocument) -> Result<String, PipelineError> {
    Ok(sha256_bytes(page.to_json()?.as_bytes()))
}

fn make_plan(
    work: &Path,
    book: &BookDocument,
    budget: ChunkBudget,
    sources: Vec<PdfSourcePage>,
) -> Result<PagePlan, PipelineError> {
    if budget.max_chars == 0 || budget.max_tokens == 0 {
        return Err(PipelineError::Budget("limits must be positive".into()));
    }
    let source_sha256 = source_id(book)?;
    let mut jobs = Vec::new();
    let pages = page_books(book)?;
    if book.source_format == SourceFormat::Pdf
        && !pages
            .keys()
            .copied()
            .eq(sources.iter().map(|source| source.page_number))
    {
        return Err(PipelineError::Workflow(
            "PDF page ownership does not match source".into(),
        ));
    }
    let mut sources = sources.into_iter();
    for (page, subset) in pages {
        let source = page_hash(&subset)?;
        let binding = format!("{source}:{}:{}", budget.max_chars, budget.max_tokens);
        let worksheets = page_jobs::sheets(&subset, page, &binding, budget)?;
        let source_pdf = sources.next();
        let ocr_review_sha256 = if source_pdf.as_ref().is_some_and(|source| source.scanned)
            && work.join("ocr_review.json").is_file()
        {
            Some(scanned_review(work, page, &subset)?)
        } else {
            None
        };
        jobs.push(PageJob {
            page,
            source,
            unit_ids: worksheets.unit_ids,
            sheet: worksheets.first,
            additional_sheets: worksheets.additional,
            source_pdf,
            ocr_review_sha256,
        });
    }
    if jobs.is_empty() {
        return Err(PipelineError::Workflow("book has no pages".into()));
    }
    Ok(PagePlan {
        source_sha256,
        source_format: Some(book.source_format),
        budget,
        jobs,
    })
}

fn scanned_review(work: &Path, page: u32, subset: &BookDocument) -> Result<String, PipelineError> {
    let id = format!("p{page:04}-ocr-");
    let adopted_transcript = subset
        .chapters
        .iter()
        .flat_map(|chapter| &chapter.blocks)
        .any(|block| block.id().starts_with(&id));
    Ok(revayat_ingest::verify_reviewed_ocr_page(
        work,
        &subset.source_sha256,
        page,
        adopted_transcript,
    )?)
}

fn require_scanned_review(
    work: &Path,
    job: &PageJob,
    subset: &BookDocument,
) -> Result<(), PipelineError> {
    if job.source_pdf.as_ref().is_some_and(|source| source.scanned) {
        let current = scanned_review(work, job.page, subset)?;
        if job.ocr_review_sha256.as_deref() != Some(current.as_str()) {
            return Err(PipelineError::Workflow(format!(
                "scan review is not current for page {}",
                job.page
            )));
        }
    }
    Ok(())
}

pub(crate) fn load_plan(work: &Path, book: &BookDocument) -> Result<PagePlan, PipelineError> {
    let path = manifest_path(work);
    let plan: PagePlan = storage::read_json(&path)?;
    if plan.source_sha256 != source_id(book)?
        || (book.source_format == SourceFormat::Pdf
            && plan.source_format != Some(SourceFormat::Pdf))
        || plan
            .source_format
            .is_some_and(|format| format != book.source_format)
    {
        return Err(PipelineError::Stale(path));
    }
    let live = page_books(book)?;
    if live.len() != plan.jobs.len()
        || live
            .keys()
            .copied()
            .ne(plan.jobs.iter().map(|job| job.page))
    {
        return Err(PipelineError::Stale(path));
    }
    for job in &plan.jobs {
        let binding = format!(
            "{}:{}:{}",
            job.source, plan.budget.max_chars, plan.budget.max_tokens
        );
        if (book.source_format == SourceFormat::Pdf)
            != job
                .source_pdf
                .as_ref()
                .is_some_and(|source| source.page_number == job.page)
            || job.unit_ids.iter().ne(job
                .sheets()
                .flat_map(|sheet| sheet.units.iter().map(|unit| &unit.id)))
        {
            return Err(PipelineError::Stale(path));
        }
        for (index, sheet) in job.sheets().enumerate() {
            let expected = chunk::create_sheet(
                page_jobs::sheet_id(job.page, index),
                &binding,
                sheet.units.clone(),
            )?;
            if *sheet != expected || !chunk::budget_fits(plan.budget, &sheet.units) {
                return Err(PipelineError::Stale(path));
            }
        }
    }
    Ok(plan)
}

fn workflow_lock(work: &Path) -> Result<revayat_core::BookLock, PipelineError> {
    Ok(revayat_core::BookLock::acquire(
        work.join("pages-workflow"),
    )?)
}

pub fn build(work: &Path, budget: ChunkBudget) -> Result<PagePlan, PipelineError> {
    let _guard = workflow_lock(work)?;
    let book = load_book(book_path(work))?;
    let path = manifest_path(work);
    if path
        .try_exists()
        .map_err(|err| crate::error::io_error("check", &path, err))?
    {
        let plan = load_plan(work, &book)?;
        if plan.budget != budget {
            return Err(PipelineError::Stale(path));
        }
        for source in plan.jobs.iter().filter_map(|job| job.source_pdf.as_ref()) {
            page_evidence::source_path(work, source)?;
        }
        return Ok(plan);
    }
    let sources = if book.source_format == SourceFormat::Pdf {
        split_source_pages(
            &work.join(PDF_SOURCE_FILENAME),
            &book.source_sha256,
            &work.join(PAGES_DIR).join("source"),
        )?
    } else {
        Vec::new()
    };
    let plan = make_plan(work, &book, budget, sources)?;
    page_jobs::save_snapshot(work, &book)?;
    let mut state = RunState::load(work)?;
    for job in &plan.jobs {
        state.note_page_source(job.page, &job.source)?;
        for sheet in job.sheets() {
            chunk::write_sheet(&work.join(PAGES_DIR), sheet)?;
        }
    }
    state.save(work)?;
    storage::write_json(&path, &plan)?;
    Ok(plan)
}

fn page_subset(book: &BookDocument, page: u32) -> Result<BookDocument, PipelineError> {
    page_books(book)?
        .remove(&page)
        .ok_or_else(|| PipelineError::Workflow(format!("unknown page {page}")))
}

fn job(plan: &PagePlan, page: u32) -> Result<&PageJob, PipelineError> {
    plan.jobs
        .iter()
        .find(|job| job.page == page)
        .ok_or_else(|| PipelineError::Workflow(format!("unknown page {page}")))
}

fn record(state: &RunState, page: u32) -> Result<&PageRecord, PipelineError> {
    state
        .pages
        .get(&page)
        .ok_or_else(|| PipelineError::Workflow(format!("untracked page {page}")))
}

fn record_mut(state: &mut RunState, page: u32) -> Result<&mut PageRecord, PipelineError> {
    state
        .pages
        .get_mut(&page)
        .ok_or_else(|| PipelineError::Workflow(format!("untracked page {page}")))
}

fn require_translation(
    work: &Path,
    page: u32,
    record: &PageRecord,
    subset: &BookDocument,
) -> Result<(), PipelineError> {
    if record.translation.as_deref() != Some(page_hash(subset)?.as_str()) {
        return Err(PipelineError::Stale(book_path(work)));
    }
    if !matches!(
        record.state,
        PageState::Merged
            | PageState::Rendered
            | PageState::QaPassed
            | PageState::Accepted
            | PageState::Failed
    ) {
        return Err(PipelineError::Workflow(format!(
            "page {page} has no merged translation"
        )));
    }
    Ok(())
}

fn require_preview(path: &Path, record: &PageRecord) -> Result<String, PipelineError> {
    let rendered = sha256_file(path)?;
    if record.render.as_deref() != Some(rendered.as_str()) {
        return Err(PipelineError::Stale(path.into()));
    }
    Ok(rendered)
}

fn observe(
    work: &Path,
    book: &BookDocument,
    plan: &PagePlan,
    state: &RunState,
) -> Result<PagesStatus, PipelineError> {
    let subsets = page_books(book)?;
    let mut pages = BTreeMap::new();
    for job in &plan.jobs {
        let subset = subsets
            .get(&job.page)
            .ok_or_else(|| PipelineError::Stale(manifest_path(work)))?;
        let record = record(state, job.page)?;
        if record.source != job.source {
            return Err(PipelineError::Stale(manifest_path(work)));
        }
        let observed = if record.translation.is_none() {
            if page_hash(subset)? != job.source {
                PageState::Failed
            } else if job.sheet.units.is_empty() {
                PageState::Extracted
            } else {
                match job.answers(work) {
                    Ok(_) => PageState::Translated,
                    Err(PipelineError::Missing(_)) => PageState::Extracted,
                    Err(_) => PageState::Failed,
                }
            }
        } else if require_translation(work, job.page, record, subset).is_err() {
            PageState::Failed
        } else if (record.render.is_some()
            && require_preview(&preview_path(work, job.page), record).is_err())
            || (record.qa.is_some()
                && (require_review(work, job, record).is_err()
                    || require_scanned_review(work, job, subset).is_err()))
        {
            PageState::Merged
        } else {
            record.state
        };
        pages.insert(job.page, observed);
    }
    Ok(PagesStatus {
        pages,
        signoff: check_signoff(work, book, state, &published_digest(book)?),
    })
}

pub(crate) use crate::stages::check_signoff;

pub fn status(work: &Path) -> Result<PagesStatus, PipelineError> {
    let _guard = workflow_lock(work)?;
    let book = load_book(book_path(work))?;
    let plan = load_plan(work, &book)?;
    observe(work, &book, &plan, &RunState::load(work)?)
}

pub fn next(work: &Path) -> Result<Option<PageJob>, PipelineError> {
    let _guard = workflow_lock(work)?;
    let book = load_book(book_path(work))?;
    let plan = load_plan(work, &book)?;
    let current = observe(work, &book, &plan, &RunState::load(work)?)?;
    Ok(plan
        .jobs
        .into_iter()
        .find(|job| current.pages.get(&job.page) != Some(&PageState::Accepted)))
}

pub fn merge(work: &Path, page: u32) -> Result<MergeReport, PipelineError> {
    let _guard = workflow_lock(work)?;
    let mut state = RunState::load(work)?;
    let entry = record_mut(&mut state, page)?;
    if entry.state == PageState::Accepted || entry.attempts >= MAX_REPAIR_ATTEMPTS {
        return Err(PipelineError::Workflow(format!(
            "page {page} is accepted or exhausted its merge attempts"
        )));
    }
    entry.attempts += 1;
    state.save(work)?;
    let result = storage::edit_book(&book_path(work), |book| {
        let plan = load_plan(work, book)?;
        let job = job(&plan, page)?;
        let subset = page_subset(book, page)?;
        let entry = record(&state, page)?;
        if entry.source != job.source {
            return Err(PipelineError::Stale(manifest_path(work)));
        }
        if entry.translation.is_some() {
            require_translation(work, page, entry, &subset)?;
            let snapshot = load_book(page_jobs::snapshot(work))?;
            let source = page_subset(&snapshot, page)?;
            if page_hash(&source)? != job.source {
                return Err(PipelineError::Stale(page_jobs::snapshot(work)));
            }
            page_jobs::restore_source(book, &source, &job.unit_ids)?;
        } else if page_hash(&subset)? != job.source {
            return Err(PipelineError::Stale(manifest_path(work)));
        }
        let report = merge::apply_replies(book, job.answers(work)?)?;
        Ok((report, page_hash(&page_subset(book, page)?)?))
    });
    let entry = record_mut(&mut state, page)?;
    let (report, translation) = match result {
        Ok(merged) => merged,
        Err(error) => {
            entry.last_failure = Some("merge-refused".into());
            entry.state = PageState::Failed;
            state.save(work)?;
            return Err(error);
        }
    };
    entry.translation = Some(translation);
    entry.render = None;
    entry.qa = None;
    entry.last_failure = None;
    entry.state = PageState::Merged;
    state.save(work)?;
    Ok(report)
}

pub fn preview(work: &Path, page: u32) -> Result<revayat_ooxml::BuildReport, PipelineError> {
    let _guard = workflow_lock(work)?;
    let book = load_book(book_path(work))?;
    let plan = load_plan(work, &book)?;
    let job = job(&plan, page)?;
    let mut subset = page_subset(&book, page)?;
    let mut state = RunState::load(work)?;
    let entry = record_mut(&mut state, page)?;
    require_translation(work, page, entry, &subset)?;
    if let Some(source) = &job.source_pdf {
        subset.page_geometry = source.geometry;
    }
    let destination = preview_path(work, page);
    let report = revayat_ooxml::build_docx(
        &subset,
        &destination,
        &revayat_ooxml::BuildOptions {
            assets_dir: work.join("assets"),
            toc: false,
            page_numbers: false,
            ..Default::default()
        },
    )?;
    entry.render = Some(report.sha256.clone());
    entry.qa = None;
    entry.state = if job.source_pdf.is_some() {
        PageState::Merged
    } else {
        PageState::Rendered
    };
    state.save(work)?;
    Ok(report)
}

pub fn render(
    work: &Path,
    page: u32,
    timeout: Duration,
) -> Result<PageRenderEvidence, PipelineError> {
    let _guard = workflow_lock(work)?;
    let book = load_book(book_path(work))?;
    let plan = load_plan(work, &book)?;
    let job = job(&plan, page)?;
    let source = job
        .source_pdf
        .as_ref()
        .ok_or_else(|| PipelineError::Workflow("no manifested PDF source".into()))?;
    let mut subset = page_subset(&book, page)?;
    let mut state = RunState::load(work)?;
    let entry = record_mut(&mut state, page)?;
    require_translation(work, page, entry, &subset)?;
    subset.page_geometry = source.geometry;
    require_scanned_review(work, job, &subset)?;
    let preview = preview_path(work, page);
    let hash = require_preview(&preview, entry)?;
    entry.qa = None;
    entry.state = PageState::Merged;
    state.save(work)?;
    let result = page_evidence::render(work, source, &subset, &preview, hash, timeout);
    let entry = record_mut(&mut state, page)?;
    entry.last_failure = match &result {
        Ok(report) if report.findings.is_empty() => None,
        Ok(_) => Some("render-findings".into()),
        Err(_) => Some("render-refused".into()),
    };
    entry.state = if entry.last_failure.is_none() {
        PageState::Rendered
    } else {
        PageState::Failed
    };
    state.save(work)?;
    result
}

pub fn review(work: &Path, page: u32, review: &VisualReview) -> Result<PageState, PipelineError> {
    let _guard = workflow_lock(work)?;
    let book = load_book(book_path(work))?;
    let plan = load_plan(work, &book)?;
    let job = job(&plan, page)?;
    let mut state = RunState::load(work)?;
    let entry = record_mut(&mut state, page)?;
    let subset = page_subset(&book, page)?;
    require_translation(work, page, entry, &subset)?;
    require_scanned_review(work, job, &subset)?;
    let path = preview_path(work, page);
    if review.preview_sha256 != require_preview(&path, entry)? {
        return Err(PipelineError::Stale(path));
    }
    if let Some(source) = &job.source_pdf {
        if !matches!(
            entry.state,
            PageState::Rendered | PageState::QaPassed | PageState::Accepted
        ) {
            return Err(PipelineError::Workflow(format!(
                "page {page} has no current verified render"
            )));
        }
        page_evidence::require_current(
            work,
            source,
            &review.preview_sha256,
            review.visual_sha256.as_deref(),
        )?;
    }
    let path = review_path(work, page);
    storage::write_json(&path, review)?;
    entry.qa = Some(sha256_file(path)?);
    let result = if review.passes() {
        PageState::QaPassed
    } else {
        PageState::Failed
    };
    entry.last_failure = (result == PageState::Failed).then(|| "visual-review-failed".into());
    entry.state = result;
    state.save(work)?;
    Ok(result)
}

pub fn accept(work: &Path, page: u32) -> Result<PageState, PipelineError> {
    let _guard = workflow_lock(work)?;
    let book = load_book(book_path(work))?;
    let plan = load_plan(work, &book)?;
    let job = job(&plan, page)?;
    let mut state = RunState::load(work)?;
    let entry = record_mut(&mut state, page)?;
    let subset = page_subset(&book, page)?;
    require_translation(work, page, entry, &subset)?;
    require_scanned_review(work, job, &subset)?;
    require_preview(&preview_path(work, page), entry)?;
    require_review(work, job, entry)?;
    entry.state = PageState::Accepted;
    state.save(work)?;
    Ok(PageState::Accepted)
}

fn require_review(work: &Path, job: &PageJob, entry: &PageRecord) -> Result<(), PipelineError> {
    let path = review_path(work, job.page);
    let review: VisualReview = storage::read_json(&path)?;
    if entry.qa.as_deref() != Some(sha256_file(&path)?.as_str())
        || entry.render.as_deref() != Some(review.preview_sha256.as_str())
    {
        return Err(PipelineError::Stale(path));
    }
    if !review.passes() || !matches!(entry.state, PageState::QaPassed | PageState::Accepted) {
        return Err(PipelineError::Workflow(format!(
            "page {} has not passed review",
            job.page
        )));
    }
    if let Some(source) = &job.source_pdf {
        page_evidence::require_current(
            work,
            source,
            &review.preview_sha256,
            review.visual_sha256.as_deref(),
        )?;
    }
    Ok(())
}

pub(crate) fn all_pdf_pages_accepted(
    work: &Path,
    book: &BookDocument,
    state: &RunState,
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
            || require_translation(work, job.page, entry, subset).is_err()
            || require_preview(&preview_path(work, job.page), entry).is_err()
            || require_review(work, job, entry).is_err()
            || require_scanned_review(work, job, subset).is_err()
        {
            return Ok(false);
        }
    }
    Ok(true)
}

pub fn record_stage(
    work: &Path,
    stage: TranslationStage,
    artifact: &Path,
    verified_findings: usize,
) -> Result<(), PipelineError> {
    let _guard = workflow_lock(work)?;
    let _book_lock = revayat_core::BookLock::acquire(book_path(work))?;
    let book = load_book(book_path(work))?;
    crate::stages::record_stage(work, &book, stage, artifact, verified_findings)
}
