use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use revayat_core::{
    BookDocument, BookLock, CoreError, FootnoteOrigin, MAX_REPAIR_ATTEMPTS, PageRecord, PageState,
    RunState, base_of, footnote_refs_with_local, load_book, published_digest, sha256_file,
};
use serde::{Deserialize, Serialize};

use super::{
    PAGES_DIR, PageJob, PagePlan, VisualReview, book_path, job, manifest_path, page_books,
    page_hash, page_subset, read_plan, record, record_mut, review_path,
};
use crate::{
    PipelineError,
    chunk::Worksheet,
    merge::{MergeReport, NoteNumbers},
    page_evidence, page_jobs, storage,
    units::source_units,
};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingEdit {
    version: u8,
    before_book: String,
    after_book: String,
    before_state: RunState,
    after_state: RunState,
}

fn edit_journal(work: &Path) -> PathBuf {
    work.join("editorial-edit-pending.json")
}

pub(super) fn require_no_edit(work: &Path) -> Result<(), PipelineError> {
    let journal = edit_journal(work);
    if journal
        .try_exists()
        .map_err(|error| crate::error::io_error("check", &journal, error))?
    {
        return Err(PipelineError::Workflow(
            "resume the pending editorial book edit before working on pages".into(),
        ));
    }
    Ok(())
}

pub(super) fn validate_edit_predecessor(work: &Path) -> Result<(), PipelineError> {
    let journal = edit_journal(work);
    match storage::read_json::<PendingEdit>(&journal) {
        Ok(pending)
            if pending.version == 1
                && pending.before_book == sha256_file(book_path(work))?
                && pending.before_state == RunState::load(work)? =>
        {
            Ok(())
        }
        Ok(_) => Err(PipelineError::Stale(journal)),
        Err(PipelineError::Missing(_)) => Ok(()),
        Err(error) => Err(error),
    }
}

fn invalidate_edits(
    work: &Path,
    before: &BookDocument,
    after: &BookDocument,
    state: &mut RunState,
) -> Result<(), PipelineError> {
    if !state.pages.is_empty() {
        let plan = read_plan(work, before, None, None)?;
        let original = page_books(before)?;
        let updated = page_books(after)?;
        if updated.keys().ne(original.keys()) {
            return Err(PipelineError::Stale(manifest_path(work)));
        }
        for job in plan.jobs {
            let entry = record_mut(state, job.page)?;
            let old = &original[&job.page];
            let new = &updated[&job.page];
            if entry.source != job.source {
                return Err(PipelineError::Stale(manifest_path(work)));
            }
            if entry.translation.is_some() {
                require_translation(work, job.page, entry, old)?;
            }
            let shared_section_changed = old.sections.iter().any(|section| {
                before
                    .sections
                    .iter()
                    .find(|item| item.index == section.index)
                    != after
                        .sections
                        .iter()
                        .find(|item| item.index == section.index)
            });
            let revision = page_hash(new)?;
            if old != new || shared_section_changed {
                if entry.translation.is_none() {
                    return Err(PipelineError::Workflow(format!(
                        "merge page {} before editing its translation",
                        job.page
                    )));
                }
                entry.translation = Some(revision);
                entry.render = None;
                entry.qa = None;
                entry.state = PageState::Merged;
                entry.last_failure = None;
            }
        }
    }
    if !state.stages.is_empty() && published_digest(before)? != published_digest(after)? {
        state.stages.clear();
    }
    Ok(())
}

fn finish_edit(work: &Path, pending: &PendingEdit) -> Result<(), PipelineError> {
    let path = book_path(work);
    let _lock = BookLock::acquire(&path)?;
    let journal = edit_journal(work);
    let state = RunState::load(work)?;
    if sha256_file(&path)? != pending.after_book
        || (state != pending.before_state && state != pending.after_state)
    {
        return Err(PipelineError::Stale(journal));
    }
    if state != pending.after_state {
        pending.after_state.save(work)?;
    }
    std::fs::remove_file(&journal)
        .map_err(|error| crate::error::io_error("remove", &journal, error))?;
    Ok(())
}

pub(super) fn edit_book_revision<T>(
    work: &Path,
    edit: impl FnOnce(&mut BookDocument) -> Result<T, PipelineError>,
) -> Result<T, PipelineError> {
    let _chunk_lock = crate::chunk::lock_work_chunks(work)?;
    for page in RunState::load(work)?.pages.keys() {
        require_no_pending_merge(work, *page)?;
    }
    let journal = edit_journal(work);
    let path = book_path(work);
    let mut pending = match storage::read_json::<PendingEdit>(&journal) {
        Ok(pending) if pending.version == 1 => Some(pending),
        Ok(_) => return Err(PipelineError::Stale(journal)),
        Err(PipelineError::Missing(_)) => None,
        Err(error) => return Err(error),
    };
    if let Some(current) = &pending
        && sha256_file(&path)? == current.after_book
    {
        finish_edit(work, current)?;
        pending = None;
    }
    let (output, committed) = storage::edit_book(&path, |book| {
        let before = book.clone();
        let before_book = sha256_file(&path)?;
        let before_state = RunState::load(work)?;
        if let Some(pending) = &pending
            && (pending.before_book != before_book || pending.before_state != before_state)
        {
            return Err(PipelineError::Stale(journal.clone()));
        }
        let output = edit(book)?;
        let mut after_state = before_state.clone();
        if before != *book {
            invalidate_edits(work, &before, book, &mut after_state)?;
            crate::merge::bind_editorial_changes(work, &before, book)?;
        }
        if pending.is_none() && before_state == after_state {
            return Ok((output, None));
        }
        let receipt = PendingEdit {
            version: 1,
            before_book,
            after_book: page_hash(book)?,
            before_state,
            after_state,
        };
        if let Some(pending) = &pending {
            if *pending != receipt {
                return Err(PipelineError::Stale(journal.clone()));
            }
        } else {
            storage::write_json(&journal, &receipt)?;
        }
        Ok((output, Some(receipt)))
    })?;
    if let Some(committed) = committed {
        finish_edit(work, &committed)?;
    }
    Ok(output)
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingMerge {
    version: u8,
    page: u32,
    requests: Vec<String>,
    before_book: String,
    after_book: String,
    prior: PageRecord,
    next: PageRecord,
    report: MergeReport,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notes: Option<NoteChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteLedger {
    version: u8,
    sheets: BTreeMap<String, SheetNotes>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SheetNotes {
    request: String,
    entries: BTreeMap<String, NoteAllocation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteAllocation {
    owner: String,
    number: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteChange {
    before: NoteLedger,
    after: NoteLedger,
}

fn note_path(work: &Path) -> PathBuf {
    work.join(PAGES_DIR).join("note-allocations.json")
}

fn note_ledger(path: &Path) -> Result<NoteLedger, PipelineError> {
    match storage::read_json::<NoteLedger>(path) {
        Ok(ledger) if ledger.version == 1 => Ok(ledger),
        Ok(_) => Err(PipelineError::Stale(path.into())),
        Err(PipelineError::Missing(_)) => Ok(NoteLedger {
            version: 1,
            sheets: BTreeMap::new(),
        }),
        Err(error) => Err(error),
    }
}

fn note_owner<'a>(id: &'a str, owners: &BTreeSet<String>) -> &'a str {
    if owners.contains(id) { id } else { base_of(id) }
}

fn reserved_notes(
    path: &Path,
    ledger: &NoteLedger,
    plan: &PagePlan,
    job: &PageJob,
    book: &BookDocument,
    owners: &BTreeSet<String>,
) -> Result<NoteNumbers, PipelineError> {
    let expected: BTreeMap<_, _> = plan
        .jobs
        .iter()
        .flat_map(PageJob::sheets)
        .map(|sheet| (sheet.id.as_str(), sheet))
        .collect();
    let notes_by_number: BTreeMap<_, _> = book
        .footnotes
        .iter()
        .map(|note| (note.number, note))
        .collect();
    let mut seen = BTreeSet::new();
    let mut numbers = NoteNumbers::new();
    for (id, sheet) in &ledger.sheets {
        let request = expected
            .get(id.as_str())
            .ok_or_else(|| PipelineError::Stale(path.into()))?;
        if request.request != sheet.request {
            return Err(PipelineError::Stale(path.into()));
        }
        for (local, reservation) in &sheet.entries {
            let number = reservation.number;
            if number == 0
                || !seen.insert(number)
                || !request
                    .units
                    .iter()
                    .any(|unit| note_owner(&unit.id, owners) == reservation.owner)
                || notes_by_number.get(&number).is_some_and(|note| {
                    note.origin != FootnoteOrigin::Translator
                        || note.id != format!("fn{number:04}")
                        || note.anchor_block.as_deref() != Some(reservation.owner.as_str())
                })
            {
                return Err(PipelineError::Stale(path.into()));
            }
            numbers
                .entry(id.clone())
                .or_default()
                .insert(local.clone(), number);
        }
    }
    let assigned: BTreeSet<_> = job
        .unit_ids
        .iter()
        .map(|id| note_owner(id, owners))
        .collect();
    if book.footnotes.iter().any(|note| {
        note.origin == FootnoteOrigin::Translator
            && note
                .anchor_block
                .as_deref()
                .is_some_and(|anchor| assigned.contains(anchor))
            && !seen.contains(&note.number)
    }) {
        return Err(PipelineError::Workflow(format!(
            "page {} has translator notes without verified allocation history",
            job.page
        )));
    }
    Ok(numbers)
}

fn requested_note_owners(
    answers: &[(Worksheet, Worksheet)],
    owners: &BTreeSet<String>,
) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut requested = BTreeMap::<String, BTreeMap<String, String>>::new();
    for (sheet, reply) in answers {
        for unit in reply.units.iter().take(sheet.units.len()) {
            for note in footnote_refs_with_local(&unit.text, true)
                .into_iter()
                .filter(|id| id.starts_with("tr-"))
            {
                requested
                    .entry(sheet.id.clone())
                    .or_default()
                    .insert(note, note_owner(&unit.id, owners).into());
            }
        }
    }
    requested
}

fn next_record(prior: &PageRecord, translation: String) -> PageRecord {
    PageRecord {
        state: PageState::Merged,
        source: prior.source.clone(),
        translation: Some(translation),
        render: None,
        qa: None,
        attempts: prior.attempts + 1,
        last_failure: None,
    }
}

fn prepare_source(
    work: &Path,
    book: &mut BookDocument,
    job: &PageJob,
    entry: &PageRecord,
) -> Result<(), PipelineError> {
    let subset = page_subset(book, job.page)?;
    if entry.source != job.source {
        return Err(PipelineError::Stale(manifest_path(work)));
    }
    if entry.translation.is_some() {
        require_translation(work, job.page, entry, &subset)?;
        let snapshot = load_book(page_jobs::snapshot(work))?;
        let source = page_subset(&snapshot, job.page)?;
        if page_hash(&source)? != job.source {
            return Err(PipelineError::Stale(page_jobs::snapshot(work)));
        }
        page_jobs::restore_source(book, &source, &job.unit_ids)?;
    } else if page_hash(&subset)? != job.source {
        return Err(PipelineError::Stale(manifest_path(work)));
    }
    Ok(())
}

fn merge_journal(work: &Path, page: u32) -> PathBuf {
    work.join(PAGES_DIR)
        .join(format!("merge-{page:04}-pending.json"))
}

pub(super) fn require_no_pending_merge(work: &Path, page: u32) -> Result<(), PipelineError> {
    let journal = merge_journal(work, page);
    if journal
        .try_exists()
        .map_err(|error| crate::error::io_error("check", &journal, error))?
    {
        return Err(PipelineError::Workflow(format!(
            "resume the pending merge for page {page} first"
        )));
    }
    Ok(())
}

pub(super) fn merge(work: &Path, page: u32) -> Result<MergeReport, PipelineError> {
    let journal = merge_journal(work, page);
    let pending = match storage::read_json::<PendingMerge>(&journal) {
        Ok(value) => Some(value),
        Err(PipelineError::Missing(_)) => None,
        Err(error) => return Err(error),
    };
    let mut state = RunState::load(work)?;
    for other in state.pages.keys().copied().filter(|other| *other != page) {
        require_no_pending_merge(work, other)?;
    }
    let current = record(&state, page)?;
    let prior = pending.as_ref().map_or(current, |pending| &pending.prior);
    if prior.state == PageState::Accepted || prior.attempts >= MAX_REPAIR_ATTEMPTS {
        return Err(PipelineError::Workflow(format!(
            "page {page} is accepted or exhausted its merge attempts"
        )));
    }
    let path = book_path(work);
    let mut count_refusal = false;
    let receipt = storage::edit_book(&path, |book| {
        let before_book = sha256_file(&path)?;
        let mut recovered_state = None;
        if let Some(pending) = &pending {
            if pending.version != 1 || pending.page != page {
                return Err(PipelineError::Stale(journal.clone()));
            }
            if pending.after_book == before_book
                && (current == prior || current == &pending.next)
                && pending.next == next_record(prior, page_hash(&page_subset(book, page)?)?)
            {
                let mut verified = state.clone();
                *record_mut(&mut verified, page)? = pending.next.clone();
                recovered_state = Some(verified);
            } else if pending.before_book != before_book || current != prior {
                return Err(PipelineError::Stale(journal.clone()));
            }
        }
        require_no_edit(work)?;
        let plan = read_plan(work, book, None, recovered_state.as_ref())?;
        let job = job(&plan, page)?;
        let requests = job
            .sheets()
            .map(|sheet| sheet.request.clone())
            .collect::<Vec<_>>();
        if let Some(pending) = &pending {
            if pending.requests != requests || prior.source != job.source {
                return Err(PipelineError::Stale(journal.clone()));
            }
            if recovered_state.is_some() {
                if let Some(change) = &pending.notes {
                    let unit_ids = source_units(book)?
                        .into_iter()
                        .map(|unit| unit.id)
                        .collect();
                    reserved_notes(&note_path(work), &change.after, &plan, job, book, &unit_ids)?;
                }
                return Ok(None);
            }
        }
        let notes_path = note_path(work);
        let ledger = note_ledger(&notes_path)?;
        let unit_ids = source_units(book)?
            .into_iter()
            .map(|unit| unit.id)
            .collect();
        let mut numbers = reserved_notes(&notes_path, &ledger, &plan, job, book, &unit_ids)?;
        prepare_source(work, book, job, prior)?;
        count_refusal = pending.is_none();
        let answers = job.answers(work)?;
        let mut anchors = requested_note_owners(&answers, &unit_ids);
        let mut updated = ledger.clone();
        let report = crate::merge::apply_replies_with_notes(book, answers, &mut numbers)?;
        for sheet in job.sheets() {
            let Some(owners) = anchors.remove(&sheet.id) else {
                continue;
            };
            let reservations =
                updated
                    .sheets
                    .entry(sheet.id.clone())
                    .or_insert_with(|| SheetNotes {
                        request: sheet.request.clone(),
                        entries: BTreeMap::new(),
                    });
            for (local, owner) in owners {
                if reservations
                    .entries
                    .get(&local)
                    .is_some_and(|old| old.owner != owner)
                {
                    return Err(PipelineError::Worksheet(format!(
                        "translator note {local} changed owner"
                    )));
                }
                let number = numbers
                    .get(&sheet.id)
                    .and_then(|sheet| sheet.get(&local))
                    .copied()
                    .ok_or_else(|| PipelineError::Stale(notes_path.clone()))?;
                reservations
                    .entries
                    .insert(local, NoteAllocation { owner, number });
            }
        }
        count_refusal = false;
        let next = next_record(prior, page_hash(&page_subset(book, page)?)?);
        let candidate = PendingMerge {
            version: 1,
            page,
            requests,
            before_book,
            after_book: page_hash(book)?,
            prior: prior.clone(),
            next,
            report,
            notes: (ledger != updated).then_some(NoteChange {
                before: ledger,
                after: updated,
            }),
        };
        if let Some(pending) = &pending {
            if *pending != candidate {
                return Err(PipelineError::Stale(journal.clone()));
            }
        } else {
            storage::write_json(&journal, &candidate)?;
        }
        Ok(Some(candidate))
    });
    let receipt = match receipt {
        Ok(staged) => staged
            .or(pending)
            .ok_or_else(|| PipelineError::Stale(journal.clone()))?,
        Err(error) => {
            if count_refusal
                && !matches!(
                    error,
                    PipelineError::Missing(_)
                        | PipelineError::Io { .. }
                        | PipelineError::Core(CoreError::Io { .. } | CoreError::LockBusy(_))
                )
            {
                let entry = record_mut(&mut state, page)?;
                entry.attempts += 1;
                entry.state = PageState::Failed;
                entry.last_failure = Some("merge-refused".into());
                state.save(work)?;
            }
            return Err(error);
        }
    };
    let _book_lock = BookLock::acquire(&path)?;
    if sha256_file(&path)? != receipt.after_book {
        return Err(PipelineError::Stale(journal));
    }
    let current = record_mut(&mut state, page)?;
    if let Some(change) = &receipt.notes {
        let notes_path = note_path(work);
        let current_notes = note_ledger(&notes_path)?;
        if current_notes != change.after {
            if current_notes != change.before {
                return Err(PipelineError::Stale(notes_path));
            }
            storage::write_json(&notes_path, &change.after)?;
        }
    }
    if *current != receipt.next {
        *current = receipt.next;
        state.save(work)?;
    }
    std::fs::remove_file(&journal)
        .map_err(|error| crate::error::io_error("remove", &journal, error))?;
    Ok(receipt.report)
}

pub(super) fn require_translation(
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

pub(super) fn require_preview(path: &Path, record: &PageRecord) -> Result<String, PipelineError> {
    let rendered = sha256_file(path)?;
    if record.render.as_deref() != Some(rendered.as_str()) {
        return Err(PipelineError::Stale(path.into()));
    }
    Ok(rendered)
}

pub(super) fn require_current_review(
    work: &Path,
    job: &PageJob,
    entry: &PageRecord,
) -> Result<VisualReview, PipelineError> {
    let path = review_path(work, job.page);
    let review: VisualReview = storage::read_json(&path)?;
    if entry.qa.as_deref() != Some(sha256_file(&path)?.as_str())
        || entry.render.as_deref() != Some(review.preview_sha256.as_str())
    {
        return Err(PipelineError::Stale(path));
    }
    if let Some(source) = &job.source_pdf {
        page_evidence::require_current(
            work,
            source,
            &review.preview_sha256,
            review.visual_sha256.as_deref(),
        )?;
    }
    Ok(review)
}

pub(super) fn require_review(
    work: &Path,
    job: &PageJob,
    entry: &PageRecord,
) -> Result<(), PipelineError> {
    if !require_current_review(work, job, entry)?.passes()
        || !matches!(entry.state, PageState::QaPassed | PageState::Accepted)
    {
        return Err(PipelineError::Workflow(format!(
            "page {} has not passed review",
            job.page
        )));
    }
    Ok(())
}
