use std::{
    cell::OnceCell,
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use revayat_core::{
    Block, BookDocument, FootnoteOrigin, RunState, base_of, load_book, published_digest,
    sha256_bytes,
};
use revayat_ingest::OcrReviewIndex;

use crate::{
    PipelineError,
    chunk::{self, ChunkBudget, Worksheet},
    pages::{PageJob, PagePlan, page_books},
    prompt::PromptSource,
    storage,
    units::{source_units, walk},
};

pub(crate) struct PageWorksheets {
    pub first: Worksheet,
    pub additional: Vec<Worksheet>,
    pub unit_ids: Vec<String>,
}

pub(crate) fn adopted_transcript(subset: &BookDocument, page: u32) -> bool {
    let id = format!("p{page:04}-ocr-");
    subset
        .chapters
        .iter()
        .flat_map(|chapter| &chapter.blocks)
        .any(|block| block.id().starts_with(&id))
}

#[derive(Default)]
pub(crate) struct ScanReview {
    index: OnceCell<OcrReviewIndex>,
    failure: OnceCell<String>,
}

impl ScanReview {
    fn index(
        &self,
        work: &Path,
        subset: &BookDocument,
        page: u32,
    ) -> Result<&OcrReviewIndex, PipelineError> {
        if let Some(index) = self.index.get() {
            return Ok(index);
        }
        if let Some(failure) = self.failure.get() {
            return Err(PipelineError::Workflow(failure.clone()));
        }
        #[cfg(test)]
        crate::pages::scan_index_tests::record_package_load();
        let index =
            OcrReviewIndex::load(work, &subset.source_sha256, page).inspect_err(|error| {
                self.failure.get_or_init(|| error.to_string());
            })?;
        Ok(self.index.get_or_init(|| index))
    }

    pub(crate) fn bind(
        &self,
        work: &Path,
        subset: &BookDocument,
        job: &PageJob,
        review_exists: bool,
    ) -> Result<Option<String>, PipelineError> {
        let adopted = adopted_transcript(subset, job.page);
        if job.source_pdf.as_ref().is_some_and(|source| source.scanned)
            && (review_exists || adopted)
        {
            let digest = self
                .index(work, subset, job.page)?
                .source_page_digest(subset, job.page, adopted)?;
            Ok(Some(digest.into()))
        } else {
            Ok(None)
        }
    }
}

pub(crate) fn require_scanned_review(
    work: &Path,
    job: &PageJob,
    subset: &BookDocument,
    scan: &ScanReview,
) -> Result<(), PipelineError> {
    if job.source_pdf.as_ref().is_some_and(|source| source.scanned) {
        if subset.chapters.iter().any(|chapter| {
            chapter
                .provenance
                .as_ref()
                .and_then(|source| source.source_locator.as_deref())
                == Some(revayat_ingest::MINERU_SOURCE_FILENAME)
        }) {
            return Err(PipelineError::Workflow(format!(
                "MinerU scan prose on page {} requires extraction with reviewed OCR",
                job.page
            )));
        }
        let adopted = adopted_transcript(subset, job.page);
        let current = scan
            .index(work, subset, job.page)?
            .page_digest(job.page, adopted)?;
        if job.ocr_review_sha256.as_deref() != Some(current) {
            return Err(PipelineError::Workflow(format!(
                "scan review is not current for page {}",
                job.page
            )));
        }
    }
    Ok(())
}

pub(crate) fn sheets(
    subset: &BookDocument,
    page: u32,
    binding: &str,
    budget: ChunkBudget,
    prompt: &PromptSource,
) -> Result<PageWorksheets, PipelineError> {
    let mut groups = Vec::new();
    let mut active = Vec::new();
    for unit in source_units(subset)?.iter().filter(|unit| unit.eligible()) {
        for part in chunk::parts(unit, budget, prompt)? {
            active.push(part);
            if !chunk::budget_fits(budget, &active, prompt.frame(&active)?.as_deref()) {
                let last = active
                    .pop()
                    .ok_or_else(|| PipelineError::Budget(unit.id.clone()))?;
                if active.is_empty()
                    || !chunk::budget_fits(budget, &active, prompt.frame(&active)?.as_deref())
                {
                    return Err(PipelineError::Budget(unit.id.clone()));
                }
                groups.push(std::mem::take(&mut active));
                active.push(last);
            }
        }
    }
    if groups.is_empty() || !active.is_empty() {
        groups.push(active);
    }
    let unit_ids = groups
        .iter()
        .flatten()
        .map(|unit| unit.id.clone())
        .collect();
    let mut sheets = groups.into_iter().enumerate().map(|(index, units)| {
        let context = prompt.frame(&units)?;
        if !chunk::budget_fits(budget, &units, context.as_deref()) {
            return Err(PipelineError::Budget(format!(
                "page {page} exceeds the worksheet limits"
            )));
        }
        chunk::create_sheet(sheet_id(page, index), binding, units, context)
    });
    let first = sheets
        .next()
        .transpose()?
        .ok_or_else(|| PipelineError::Budget("missing page worksheet".into()))?;
    Ok(PageWorksheets {
        first,
        additional: sheets.collect::<Result<_, _>>()?,
        unit_ids,
    })
}

pub(crate) fn validate_worksheets(
    work: &Path,
    book: &BookDocument,
    plan: &PagePlan,
    reissue_plain: bool,
    state: Option<&RunState>,
) -> Result<(), PipelineError> {
    let manifest = work.join("pages").join(chunk::MANIFEST_FILENAME);
    let snapshot = snapshot(work);
    let source = load_book(&snapshot)?;
    if plan.prompt.is_some() != plan.prompt_source_revision.is_some() {
        return Err(PipelineError::Stale(manifest));
    }
    if let Some(revision) = &plan.prompt_source_revision
        && published_digest(&source)? != *revision
    {
        return Err(PipelineError::Stale(snapshot));
    }
    let prompt = PromptSource::reopen(&source, plan.prompt.as_ref())?;
    let original_pages = page_books(&source)?;
    for job in &plan.jobs {
        let binding = format!(
            "{}:{}:{}",
            job.source, plan.budget.max_chars, plan.budget.max_tokens
        );
        if (book.source_format == revayat_core::SourceFormat::Pdf)
            != job
                .source_pdf
                .as_ref()
                .is_some_and(|source| source.page_number == job.page)
            || job.unit_ids.iter().ne(job
                .sheets()
                .flat_map(|sheet| sheet.units.iter().map(|unit| &unit.id)))
        {
            return Err(PipelineError::Stale(manifest));
        }
        let original = original_pages
            .get(&job.page)
            .ok_or_else(|| PipelineError::Stale(manifest.clone()))?;
        if sha256_bytes(original.to_json()?.as_bytes()) != job.source {
            return Err(PipelineError::Stale(manifest));
        }
        let expected = sheets(original, job.page, &binding, plan.budget, &prompt)?;
        if expected.first != job.sheet
            || expected.additional != job.additional_sheets
            || expected.unit_ids != job.unit_ids
        {
            return Err(PipelineError::Stale(manifest));
        }
    }
    validate_live_neighbors(work, &source, book, plan, &prompt, state)?;
    chunk::verify_issued_sheets(
        &work.join("pages"),
        plan.jobs.iter().flat_map(PageJob::sheets),
        reissue_plain,
    )
}

fn validate_live_neighbors(
    work: &Path,
    source: &BookDocument,
    book: &BookDocument,
    plan: &PagePlan,
    prompt: &PromptSource,
    state: Option<&RunState>,
) -> Result<(), PipelineError> {
    let neighbor_ids: BTreeSet<_> = plan
        .jobs
        .iter()
        .flat_map(|job| job.sheets())
        .flat_map(|sheet| prompt.neighbor_ids(&sheet.units))
        .collect();
    if neighbor_ids.is_empty() {
        return Ok(());
    }
    let loaded;
    let state = if let Some(state) = state {
        state
    } else {
        loaded = RunState::load(work)?;
        &loaded
    };
    let original = source_units(source)?
        .into_iter()
        .map(|unit| (unit.id.clone(), unit))
        .collect::<BTreeMap<_, _>>();
    let live = source_units(book)?
        .into_iter()
        .map(|unit| (unit.id.clone(), unit))
        .collect::<BTreeMap<_, _>>();
    for job in &plan.jobs {
        if state
            .pages
            .get(&job.page)
            .is_some_and(|page| page.translation.is_some())
        {
            continue;
        }
        for part in &job.unit_ids {
            let owner = if original.contains_key(part) {
                part.as_str()
            } else {
                base_of(part)
            };
            if neighbor_ids.contains(owner) && original.get(owner) != live.get(owner) {
                return Err(PipelineError::Workflow(
                    "worksheet neighbor source changed".into(),
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn sheet_id(page: u32, index: usize) -> String {
    if index == 0 {
        format!("page-{page:04}")
    } else {
        format!("page-{page:04}-{index:03}")
    }
}

pub(crate) fn snapshot(work: &Path) -> PathBuf {
    work.join("pages").join("source-book.json")
}

pub(crate) fn save_snapshot(work: &Path, book: &BookDocument) -> Result<(), PipelineError> {
    let path = snapshot(work);
    if path
        .try_exists()
        .map_err(|error| crate::error::io_error("check", &path, error))?
    {
        if load_book(&path)? != *book {
            return Err(PipelineError::Stale(path));
        }
        return Ok(());
    }
    storage::write_json(&path, book)
}

pub(crate) fn restore_source(
    book: &mut BookDocument,
    source: &BookDocument,
    unit_ids: &[String],
) -> Result<(), PipelineError> {
    let known: BTreeSet<_> = source_units(source)?
        .into_iter()
        .map(|unit| unit.id)
        .collect();
    let ids: BTreeSet<_> = unit_ids
        .iter()
        .map(|id| {
            if known.contains(id) {
                id.as_str()
            } else {
                base_of(id)
            }
        })
        .collect();
    book.footnotes.retain(|note| {
        note.origin != FootnoteOrigin::Translator
            || note
                .anchor_block
                .as_deref()
                .is_none_or(|anchor| !ids.contains(anchor))
    });
    copy_owned_units(book, source, &ids)
}

pub(crate) fn copy_owned_units(
    book: &mut BookDocument,
    source: &BookDocument,
    ids: &BTreeSet<&str>,
) -> Result<(), PipelineError> {
    let mut original = BTreeMap::new();
    let mut remember = |block: &Block| {
        if ids.contains(block.id()) {
            original.insert(block.id().to_owned(), block.clone());
        }
    };
    for chapter in &source.chapters {
        walk(&chapter.blocks, &mut remember);
    }
    for note in &source.footnotes {
        walk(&note.blocks, &mut remember);
    }
    for section in &mut book.sections {
        if let Some(before) = source.sections.iter().find(|s| s.index == section.index) {
            if ids.contains(format!("section-{}:header", section.index).as_str()) {
                section
                    .furniture
                    .header
                    .clone_from(&before.furniture.header);
            }
            if ids.contains(format!("section-{}:footer", section.index).as_str()) {
                section
                    .furniture
                    .footer
                    .clone_from(&before.furniture.footer);
            }
        }
    }
    if ids.contains("title") {
        book.title.clone_from(&source.title);
    }
    for chapter in &mut book.chapters {
        if ids.contains(chapter.id.as_str())
            && let Some(before) = source
                .chapters
                .iter()
                .find(|before| before.id == chapter.id)
        {
            chapter.title.clone_from(&before.title);
        }
        restore_blocks(&mut chapter.blocks, &mut original);
    }
    for note in &mut book.footnotes {
        restore_blocks(&mut note.blocks, &mut original);
    }
    if !original.is_empty() {
        return Err(PipelineError::Workflow(
            "cannot restore all original page units".into(),
        ));
    }
    Ok(())
}

fn restore_blocks(blocks: &mut [Block], original: &mut BTreeMap<String, Block>) {
    for block in blocks {
        if let Some(before) = original.remove(block.id()) {
            *block = before;
        } else if let Block::Table { rows, .. } = block {
            for cell in rows.iter_mut().flat_map(|row| &mut row.cells) {
                restore_blocks(&mut cell.blocks, original);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use revayat_core::{
        Chapter, Footnote, SourceFormat, TableCell, TableRow, TextRun, sha256_bytes,
    };

    fn text(id: &str, contents: &str, note: Option<&str>) -> Block {
        Block::Paragraph {
            page_break_before: None,
            id: id.into(),
            runs: vec![TextRun {
                text: contents.into(),
                footnote_ref: note.map(str::to_owned),
                ..Default::default()
            }],
            style: None,
            align: None,
            rtl: false,
        }
    }

    #[test]
    fn restores_nested_source_and_removes_only_notes_owned_by_the_retried_page()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut source = BookDocument::new(
            SourceFormat::Text,
            sha256_bytes(b"synthetic"),
            "Original title",
            "en",
        );
        let table = |cell: Block| Block::Table {
            id: "table".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    blocks: vec![cell],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        };
        source.chapters.push(Chapter {
            id: "chapter".into(),
            index: 1,
            title: "Source chapter".into(),
            blocks: vec![
                table(text("cell", "Read this source cell.", Some("fn0001"))),
                text("later", "Different page.", None),
            ],
            ..Default::default()
        });
        source.footnotes.push(Footnote {
            id: "fn0001".into(),
            number: 1,
            origin_chapter: Some("chapter".into()),
            anchor_block: Some("cell".into()),
            blocks: vec![text("old-note", "Source note.", None)],
            ..Default::default()
        });
        let mut target = source.clone();
        target.title = "نامه".into();
        target.chapters[0].title = "فصل".into();
        target.chapters[0].blocks[0] = table(text("cell", "یادداشت تازه", Some("fn0002")));
        target.chapters[0].blocks[1] = text("later", "ترجمهٔ صفحهٔ بعد", Some("fn0003"));
        target.footnotes[0].blocks[0] = text("old-note", "پانویس منبع", None);
        for (number, anchor) in [(2, "cell"), (3, "later")] {
            target.footnotes.push(Footnote {
                id: format!("fn{number:04}"),
                number,
                origin_chapter: Some("chapter".into()),
                anchor_block: Some(anchor.into()),
                origin: FootnoteOrigin::Translator,
                blocks: vec![text(&format!("note-{number}"), "پانویس مترجم", None)],
                ..Default::default()
            });
        }
        let later = target.chapters[0].blocks[1].clone();
        restore_source(
            &mut target,
            &source,
            &[
                "title".into(),
                "chapter".into(),
                "cell#1".into(),
                "old-note".into(),
            ],
        )?;
        assert_eq!(
            target.chapters[0].blocks,
            [source.chapters[0].blocks[0].clone(), later]
        );
        assert_eq!(target.title, source.title);
        assert_eq!(target.chapters[0].title, source.chapters[0].title);
        assert_eq!(target.footnotes[0], source.footnotes[0]);
        assert_eq!(target.footnotes[1].id, "fn0003");
        assert_eq!(target.footnotes.len(), 2);
        target.validate()?;
        Ok(())
    }

    #[test]
    fn snapshot_is_idempotent_and_refuses_replacement() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let mut source = BookDocument::new(
            SourceFormat::Text,
            sha256_bytes(b"synthetic source"),
            "A title",
            "en",
        );
        save_snapshot(root.path(), &source)?;
        let path = snapshot(root.path());
        let original = std::fs::read(&path)?;
        save_snapshot(root.path(), &source)?;
        source.title.push('!');
        assert!(matches!(
            save_snapshot(root.path(), &source),
            Err(PipelineError::Stale(_))
        ));
        assert_eq!(std::fs::read(path)?, original);
        Ok(())
    }
}
