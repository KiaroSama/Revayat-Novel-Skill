use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use revayat_core::{
    Block, BookDocument, Footnote, FootnoteOrigin, InlineSpan, PublishedKind, TextRun, base_of,
    footnote_refs_with_local, parse_markup, published_digest, render_spans, rewrite_footnote_refs,
};
use serde::{Deserialize, Serialize};

use crate::{
    PipelineError,
    chunk::{self, Worksheet},
    page_jobs, storage,
    units::{check_preservation, replace_text, source_units},
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeReport {
    pub applied: Vec<String>,
    pub translator_notes: usize,
}

pub(crate) type NoteNumbers = BTreeMap<String, BTreeMap<String, u32>>;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChunkRevision {
    revision: String,
    note_numbers: NoteNumbers,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    edits: BTreeMap<String, String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChunkReceipt {
    source: String,
    before: ChunkRevision,
    after: ChunkRevision,
}

pub(crate) fn validate_reply(sheet: &Worksheet, reply: &Worksheet) -> Result<(), PipelineError> {
    if sheet.id != reply.id
        || sheet.request != reply.request
        || (reply.context.is_some() && reply.context != sheet.context)
    {
        return Err(PipelineError::Stale(reply.reply_filename().into()));
    }
    let mut seen = BTreeSet::new();
    for unit in &reply.units {
        if !seen.insert(unit.id.as_str()) {
            return Err(PipelineError::Duplicate(unit.id.clone()));
        }
    }
    if reply.units.len() < sheet.units.len() {
        return Err(PipelineError::Worksheet(format!(
            "missing units in {}",
            reply.id
        )));
    }
    let extras: BTreeSet<_> = reply.units[sheet.units.len()..]
        .iter()
        .map(|unit| unit.id.as_str())
        .collect();
    let mut anchored = BTreeSet::new();
    for (source, target) in sheet.units.iter().zip(&reply.units) {
        if (source.id.as_str(), source.kind) != (target.id.as_str(), target.kind) {
            return Err(PipelineError::Worksheet(format!(
                "expected {} in {}",
                source.id, sheet.id
            )));
        }
        check_preservation(&source.id, &source.text, &target.text)?;
        let source_notes = footnote_refs_with_local(&source.text, true);
        for note in footnote_refs_with_local(&target.text, true) {
            if source_notes.contains(&note) {
                continue;
            }
            if !local_note_id(&note)
                || !extras.contains(note.as_str())
                || !anchored.insert(note.clone())
                || matches!(
                    target.kind,
                    PublishedKind::Title
                        | PublishedKind::ChapterTitle
                        | PublishedKind::Header
                        | PublishedKind::Footer
                        | PublishedKind::Footnote
                )
            {
                return Err(PipelineError::Worksheet(format!(
                    "unbound or duplicate footnote {note} in {}",
                    target.id
                )));
            }
        }
    }
    for offered in &reply.units[sheet.units.len()..] {
        if offered.kind != PublishedKind::Footnote
            || !anchored.contains(&offered.id)
            || !footnote_refs_with_local(&offered.text, true).is_empty()
        {
            return Err(PipelineError::Worksheet(format!(
                "invalid translator footnote {}",
                offered.id
            )));
        }
        check_preservation(&offered.id, &offered.text, &offered.text)?;
    }
    Ok(())
}

fn local_note_id(id: &str) -> bool {
    id.strip_prefix("tr-").is_some_and(|suffix| {
        !suffix.is_empty()
            && suffix.len() <= 64
            && suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    })
}

fn stable_id<'a>(id: &'a str, owners: &BTreeSet<&str>) -> &'a str {
    if owners.contains(id) { id } else { base_of(id) }
}

pub fn adopt_translator_notes(
    book: &BookDocument,
    sheet: &Worksheet,
    reply: &Worksheet,
) -> Result<(Vec<Footnote>, BTreeMap<String, String>), PipelineError> {
    adopt_notes(book, sheet, reply, &mut NoteNumbers::new(), &mut None)
}

struct NoteInventory {
    locations: BTreeMap<String, Option<String>>,
    ids: BTreeSet<String>,
    last_number: u32,
}

impl NoteInventory {
    fn new(book: &BookDocument, note_numbers: &NoteNumbers) -> Result<Self, PipelineError> {
        #[cfg(test)]
        NOTE_INVENTORIES.with(|count| count.set(count.get() + 1));
        Ok(Self {
            locations: source_units(book)?
                .into_iter()
                .map(|unit| (unit.id, unit.chapter))
                .collect(),
            ids: book.footnotes.iter().map(|note| note.id.clone()).collect(),
            last_number: book
                .footnotes
                .iter()
                .map(|note| note.number)
                .chain(
                    note_numbers
                        .values()
                        .flat_map(|sheet| sheet.values().copied()),
                )
                .max()
                .unwrap_or_default(),
        })
    }
}

fn adopt_notes(
    book: &BookDocument,
    sheet: &Worksheet,
    reply: &Worksheet,
    note_numbers: &mut NoteNumbers,
    inventory: &mut Option<NoteInventory>,
) -> Result<(Vec<Footnote>, BTreeMap<String, String>), PipelineError> {
    validate_reply(sheet, reply)?;
    if reply.units.len() == sheet.units.len() {
        note_numbers.entry(sheet.id.clone()).or_default();
        return Ok((Vec::new(), BTreeMap::new()));
    }
    let inventory = match inventory {
        Some(inventory) => inventory,
        None => inventory.insert(NoteInventory::new(book, note_numbers)?),
    };
    let mut notes = Vec::new();
    let mut mapping = BTreeMap::new();
    let owned = note_numbers.entry(sheet.id.clone()).or_default();
    for item in &reply.units[sheet.units.len()..] {
        let anchor = reply.units[..sheet.units.len()]
            .iter()
            .find(|unit| footnote_refs_with_local(&unit.text, true).contains(&item.id))
            .ok_or_else(|| PipelineError::Worksheet(format!("missing anchor for {}", item.id)))?;
        let owner = if inventory.locations.contains_key(&anchor.id) {
            anchor.id.as_str()
        } else {
            base_of(&anchor.id)
        };
        let chapter = inventory
            .locations
            .get(owner)
            .and_then(Option::as_deref)
            .ok_or_else(|| {
                PipelineError::Worksheet(format!("footnote {} has no chapter", item.id))
            })?;
        let assigned = if let Some(&known) = owned.get(&item.id) {
            known
        } else {
            loop {
                inventory.last_number = inventory.last_number.checked_add(1).ok_or_else(|| {
                    PipelineError::Worksheet("footnote numbering overflow".into())
                })?;
                let number = inventory.last_number;
                if !inventory.ids.contains(format!("fn{number:04}").as_str()) {
                    owned.insert(item.id.clone(), number);
                    break number;
                }
            }
        };
        let id = format!("fn{assigned:04}");
        inventory.ids.insert(id.clone());
        let runs = parse_markup(&item.text)
            .into_iter()
            .map(|span| TextRun {
                text: span.text,
                bold: span.bold,
                italic: span.italic,
                verbatim: span.verbatim,
                ..Default::default()
            })
            .collect();
        notes.push(Footnote {
            id: id.clone(),
            number: assigned,
            origin_chapter: Some(chapter.into()),
            anchor_block: Some(owner.into()),
            origin: FootnoteOrigin::Translator,
            placement: revayat_core::NotePlacement::Footnote,
            blocks: vec![Block::Paragraph {
                page_break_before: None,
                id: format!("{id}-translation"),
                runs,
                style: None,
                align: None,
                rtl: revayat_core::has_persian(&item.text),
            }],
        });
        mapping.insert(item.id.clone(), id);
    }
    Ok((notes, mapping))
}

#[cfg(test)]
thread_local! {
    static NOTE_INVENTORIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub fn rejoin_units(
    book: &BookDocument,
    answers: &[(Worksheet, Worksheet)],
) -> Result<BTreeMap<String, String>, PipelineError> {
    for (sheet, reply) in answers {
        validate_reply(sheet, reply)?;
    }
    join_units(book, answers)
}

fn join_units(
    book: &BookDocument,
    answers: &[(Worksheet, Worksheet)],
) -> Result<BTreeMap<String, String>, PipelineError> {
    let source = source_units(book)?;
    let originals: BTreeMap<_, _> = source
        .iter()
        .map(|unit| (unit.id.as_str(), unit.text.as_str()))
        .collect();
    let owners = originals.keys().copied().collect::<BTreeSet<_>>();
    let mut grouped = BTreeMap::<&str, Vec<(&str, &str, &str)>>::new();
    let mut seen = BTreeSet::new();
    for (sheet, reply) in answers {
        for (source, target) in sheet.units.iter().zip(&reply.units) {
            let id = source.id.as_str();
            if !seen.insert(id) {
                return Err(PipelineError::Duplicate(id.into()));
            }
            let owner = stable_id(id, &owners);
            if !owners.contains(owner) {
                return Err(PipelineError::Worksheet(format!("unknown unit {id}")));
            }
            grouped
                .entry(owner)
                .or_default()
                .push((id, &source.text, &target.text));
        }
    }
    let mut result = BTreeMap::new();
    for (owner, mut parts) in grouped {
        if let [(id, source, target)] = parts.as_slice()
            && *id == owner
        {
            if originals.get(owner) != Some(source) {
                return Err(PipelineError::Worksheet(format!(
                    "stale source unit {owner}"
                )));
            }
            result.insert(owner.into(), (*target).into());
            continue;
        }
        parts.sort_by_key(|&(id, _, _)| revayat_core::index_of(id));
        let mut joined_source = Vec::new();
        let mut joined_target = Vec::<InlineSpan>::new();
        for (i, (id, source, target)) in parts.into_iter().enumerate() {
            if id != revayat_core::segment_id(owner, i + 1) {
                return Err(PipelineError::Worksheet(format!(
                    "incomplete segments for {owner}"
                )));
            }
            let source_spans = parse_markup(source);
            let target_spans = parse_markup(target);
            if let (Some(previous), Some(first)) = (joined_target.last_mut(), target_spans.first())
                && !previous.text.ends_with(char::is_whitespace)
                && !first.text.starts_with(char::is_whitespace)
            {
                let separator = joined_source
                    .last()
                    .and_then(|span: &InlineSpan| {
                        span.text
                            .rsplit_once(|ch: char| !ch.is_whitespace())
                            .map(|(_, end)| (span, end))
                    })
                    .filter(|(_, end)| !end.is_empty())
                    .or_else(|| {
                        source_spans
                            .first()
                            .and_then(|span| {
                                span.text
                                    .split_once(|ch: char| !ch.is_whitespace())
                                    .map(|(start, _)| (span, start))
                            })
                            .filter(|(_, start)| !start.is_empty())
                    });
                if let Some((source, separator)) = separator {
                    if previous.verbatim || previous.footnote.is_some() {
                        joined_target.push(InlineSpan {
                            text: separator.into(),
                            bold: source.bold,
                            italic: source.italic,
                            protected_run: source.protected_run,
                            ..Default::default()
                        });
                    } else {
                        previous.text.push_str(separator);
                    }
                }
            }
            joined_source.extend(source_spans);
            joined_target.extend(target_spans);
        }
        if originals.get(owner).is_none_or(|original| {
            render_spans(&joined_source) != render_spans(&parse_markup(original))
        }) {
            return Err(PipelineError::Worksheet(format!(
                "segments do not cover source unit {owner}"
            )));
        }
        result.insert(owner.into(), render_spans(&joined_target));
    }
    Ok(result)
}

pub fn apply_units(
    book: &mut BookDocument,
    texts: &BTreeMap<String, String>,
) -> Result<MergeReport, PipelineError> {
    let source = source_units(book)?;
    let source: BTreeMap<_, _> = source.iter().map(|unit| (unit.id.as_str(), unit)).collect();
    for (id, target) in texts {
        let Some(before) = source.get(id.as_str()) else {
            return Err(PipelineError::Worksheet(format!("unknown unit {id}")));
        };
        check_preservation(id, &before.text, target)?;
    }
    let mut candidate = book.clone();
    replace_text(&mut candidate, texts)?;
    candidate.validate()?;
    *book = candidate;
    Ok(MergeReport {
        applied: texts.keys().cloned().collect(),
        translator_notes: 0,
    })
}

pub(crate) fn apply_replies_with_notes(
    book: &mut BookDocument,
    mut answers: Vec<(Worksheet, Worksheet)>,
    note_numbers: &mut NoteNumbers,
) -> Result<MergeReport, PipelineError> {
    let mut candidate = book.clone();
    let mut count = 0;
    let mut inventory = None;
    for (sheet, reply) in &mut answers {
        let (notes, mapping) = adopt_notes(book, sheet, reply, note_numbers, &mut inventory)?;
        for target in reply.units.iter_mut().take(sheet.units.len()) {
            target.text = rewrite_footnote_refs(&target.text, &mapping);
        }
        count += notes.len();
        candidate.footnotes.extend(notes);
    }
    let texts = join_units(book, &answers)?;
    replace_text(&mut candidate, &texts)?;
    candidate.validate()?;
    *book = candidate;
    Ok(MergeReport {
        applied: texts.into_keys().collect(),
        translator_notes: count,
    })
}

fn chunk_revision(
    book: &BookDocument,
    source: &BookDocument,
    manifest: &chunk::WorksheetManifest,
    receipt_path: &Path,
) -> Result<ChunkRevision, PipelineError> {
    let current = published_digest(book)?;
    match storage::read_json::<ChunkReceipt>(receipt_path) {
        Ok(receipt) if receipt.source == manifest.revision && receipt.after.revision == current => {
            Ok(receipt.after)
        }
        Ok(receipt)
            if receipt.source == manifest.revision && receipt.before.revision == current =>
        {
            Ok(receipt.before)
        }
        Ok(_) => Err(PipelineError::Stale(receipt_path.into())),
        Err(PipelineError::Missing(_)) if book == source => Ok(ChunkRevision {
            revision: current,
            note_numbers: NoteNumbers::new(),
            edits: BTreeMap::new(),
        }),
        Err(PipelineError::Missing(_)) => Err(PipelineError::Stale(receipt_path.into())),
        Err(error) => Err(error),
    }
}

pub(crate) fn bind_editorial_changes(
    work: &Path,
    before: &BookDocument,
    book: &BookDocument,
) -> Result<(), PipelineError> {
    let dir = chunk::resolve_chunk_dir(work, None)?;
    let path = dir.join("merge-revisions.json");
    match storage::read(&path) {
        Ok(_) => {}
        Err(PipelineError::Missing(_)) => return Ok(()),
        Err(error) => return Err(error),
    }
    let source = chunk::load_original_source(before, &dir)?;
    let manifest = chunk::load_current(&source, &dir)?;
    let previous = chunk_revision(before, &source, &manifest, &path)?;
    let mut edits = previous.edits.clone();
    let originals = source_units(before)?
        .into_iter()
        .map(|unit| (unit.id, unit.text))
        .collect::<BTreeMap<_, _>>();
    let updated = source_units(book)?;
    let mut changed = BTreeSet::new();
    for unit in &updated {
        let old = originals
            .get(&unit.id)
            .ok_or_else(|| PipelineError::Stale(path.clone()))?;
        if *old != unit.text {
            changed.insert(unit.id.as_str());
            let raw = edits.entry(unit.id.clone()).or_insert_with(|| old.clone());
            if *raw == unit.text {
                edits.remove(&unit.id);
            }
        }
    }
    let mut exact = before.clone();
    page_jobs::copy_owned_units(&mut exact, book, &changed)?;
    if exact != *book {
        return Err(PipelineError::Workflow(
            "editorial changes must belong to identified chunk units".into(),
        ));
    }
    let after = ChunkRevision {
        revision: published_digest(book)?,
        note_numbers: previous.note_numbers.clone(),
        edits,
    };
    storage::write_json(
        &path,
        &ChunkReceipt {
            source: manifest.revision,
            before: previous,
            after,
        },
    )
}

fn preserve_editorial_changes(
    candidate: &mut BookDocument,
    approved: &BookDocument,
    edits: &BTreeMap<String, String>,
) -> Result<(), PipelineError> {
    if edits.is_empty() {
        return Ok(());
    }
    let units: BTreeMap<_, _> = source_units(candidate)?
        .into_iter()
        .map(|unit| (unit.id, unit.text))
        .collect();
    for (id, baseline) in edits {
        if units.get(id) != Some(baseline) {
            return Err(PipelineError::Workflow(format!(
                "reply conflicts with an authorized editorial edit in {id}"
            )));
        }
    }
    let ids = edits.keys().map(String::as_str).collect();
    page_jobs::copy_owned_units(candidate, approved, &ids)
}

pub(crate) fn check_chunk_candidate(
    book: &BookDocument,
    source: &BookDocument,
    manifest: &chunk::WorksheetManifest,
    dir: &Path,
    answers: Option<Vec<(Worksheet, Worksheet)>>,
) -> Result<bool, PipelineError> {
    let Some(answers) = answers else {
        chunk_revision(book, source, manifest, &dir.join("merge-revisions.json"))?;
        return Ok(false);
    };
    let (candidate, _) = replay_chunk(book, source, manifest, dir, answers)?;
    Ok(&candidate == book && book != source)
}

pub(crate) fn replay_chunk(
    book: &BookDocument,
    source: &BookDocument,
    manifest: &chunk::WorksheetManifest,
    dir: &Path,
    answers: Vec<(Worksheet, Worksheet)>,
) -> Result<(BookDocument, MergeReport), PipelineError> {
    let mut before = chunk_revision(book, source, manifest, &dir.join("merge-revisions.json"))?;
    let mut candidate = source.clone();
    let report = apply_replies_with_notes(&mut candidate, answers, &mut before.note_numbers)?;
    preserve_editorial_changes(&mut candidate, book, &before.edits)?;
    Ok((candidate, report))
}

pub fn merge_work_dir(work_dir: &Path) -> Result<MergeReport, PipelineError> {
    let _locator = chunk::lock_work_chunks(work_dir)?;
    let dir = chunk::resolve_chunk_dir(work_dir, None)?;
    let path = dir.join(chunk::MANIFEST_FILENAME);
    let receipt_path = dir.join("merge-revisions.json");
    let _guard = revayat_core::BookLock::acquire(&path)?;
    storage::edit_book(&work_dir.join(revayat_core::BOOK_FILENAME), |book| {
        let mut source = chunk::load_original_source(book, &dir)?;
        let manifest = chunk::load_current(&source, &dir)?;
        let before = chunk_revision(book, &source, &manifest, &receipt_path)?;
        let replies = manifest
            .sheets
            .into_iter()
            .map(|sheet| {
                let reply = chunk::read_reply(&dir, &sheet)?;
                Ok((sheet, reply))
            })
            .collect::<Result<_, PipelineError>>()?;
        let mut note_numbers = before.note_numbers.clone();
        let report = apply_replies_with_notes(&mut source, replies, &mut note_numbers)?;
        preserve_editorial_changes(&mut source, book, &before.edits)?;
        if *book == source {
            return Ok(MergeReport::default());
        }
        let after = ChunkRevision {
            revision: published_digest(&source)?,
            note_numbers,
            edits: before.edits.clone(),
        };
        storage::write_json(
            &receipt_path,
            &ChunkReceipt {
                source: manifest.revision,
                before,
                after,
            },
        )?;
        *book = source;
        Ok(report)
    })
}

#[cfg(test)]
mod ownership_index_tests {
    use super::*;
    use crate::chunk::WorksheetUnit;
    use revayat_core::{Chapter, SourceFormat, sha256_bytes};

    #[test]
    fn merge_index_counts_inventory_builds() -> Result<(), Box<dyn std::error::Error>> {
        for with_notes in [false, true] {
            let mut book =
                BookDocument::new(SourceFormat::Text, sha256_bytes(b"fixture"), "Book", "en");
            book.chapters.push(Chapter {
                id: "owned".into(),
                index: 1,
                blocks: (0..4)
                    .map(|index| Block::Heading {
                        page_break_before: None,
                        id: format!("text{index}"),
                        level: 1,
                        runs: vec![TextRun {
                            text: "Original heading.".into(),
                            ..Default::default()
                        }],
                    })
                    .collect(),
                ..Default::default()
            });
            let answers = (0..4)
                .map(|index| {
                    let sheet = Worksheet {
                        id: format!("sheet{index}"),
                        request: "sheet1:fixture".into(),
                        context: None,
                        units: vec![WorksheetUnit {
                            id: format!("text{index}"),
                            kind: PublishedKind::Heading,
                            text: "Original heading.".into(),
                        }],
                    };
                    let mut reply = sheet.clone();
                    reply.units[0].text = "نامه رسید.".into();
                    if with_notes {
                        reply.units[0].text.push_str("[[fn:tr-local]]");
                        reply.units.push(WorksheetUnit {
                            id: "tr-local".into(),
                            kind: PublishedKind::Footnote,
                            text: "توضیح".into(),
                        });
                    }
                    (sheet, reply)
                })
                .collect();
            NOTE_INVENTORIES.with(|count| count.set(0));
            apply_replies_with_notes(&mut book, answers, &mut NoteNumbers::new())?;
            assert_eq!(
                NOTE_INVENTORIES.with(std::cell::Cell::get),
                usize::from(with_notes)
            );
        }
        Ok(())
    }
}
