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
    storage,
    units::{check_preservation, replace_text, source_units},
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeReport {
    pub applied: Vec<String>,
    pub translator_notes: usize,
}

type NoteNumbers = BTreeMap<String, BTreeMap<String, u32>>;

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChunkRevision {
    revision: String,
    note_numbers: NoteNumbers,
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
    adopt_notes(book, sheet, reply, &mut NoteNumbers::new())
}

fn adopt_notes(
    book: &BookDocument,
    sheet: &Worksheet,
    reply: &Worksheet,
    note_numbers: &mut NoteNumbers,
) -> Result<(Vec<Footnote>, BTreeMap<String, String>), PipelineError> {
    validate_reply(sheet, reply)?;
    let source = source_units(book)?;
    let owners: BTreeSet<_> = source.iter().map(|unit| unit.id.as_str()).collect();
    let locations: BTreeMap<_, _> = source
        .iter()
        .map(|unit| (unit.id.as_str(), unit.chapter.as_deref()))
        .collect();
    let mut notes = Vec::new();
    let mut mapping = BTreeMap::new();
    let mut number = book
        .footnotes
        .iter()
        .map(|note| note.number)
        .chain(
            note_numbers
                .values()
                .flat_map(|sheet| sheet.values().copied()),
        )
        .max()
        .unwrap_or_default();
    let ids = book
        .footnotes
        .iter()
        .map(|note| note.id.as_str())
        .collect::<BTreeSet<_>>();
    let owned = note_numbers.entry(sheet.id.clone()).or_default();
    for item in &reply.units[sheet.units.len()..] {
        let anchor = reply.units[..sheet.units.len()]
            .iter()
            .find(|unit| footnote_refs_with_local(&unit.text, true).contains(&item.id))
            .ok_or_else(|| PipelineError::Worksheet(format!("missing anchor for {}", item.id)))?;
        let owner = stable_id(&anchor.id, &owners);
        let chapter = locations.get(owner).copied().flatten().ok_or_else(|| {
            PipelineError::Worksheet(format!("footnote {} has no chapter", item.id))
        })?;
        let assigned = if let Some(&known) = owned.get(&item.id) {
            known
        } else {
            loop {
                number = number.checked_add(1).ok_or_else(|| {
                    PipelineError::Worksheet("footnote numbering overflow".into())
                })?;
                if !ids.contains(format!("fn{number:04}").as_str()) {
                    owned.insert(item.id.clone(), number);
                    break number;
                }
            }
        };
        let id = format!("fn{assigned:04}");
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
                            .map(|(_, end)| end)
                    })
                    .filter(|end| !end.is_empty())
                    .or_else(|| {
                        source_spans
                            .first()
                            .and_then(|span| {
                                span.text
                                    .split_once(|ch: char| !ch.is_whitespace())
                                    .map(|(start, _)| start)
                            })
                            .filter(|start| !start.is_empty())
                    });
                if let Some(separator) = separator {
                    previous.text.push_str(separator);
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

pub(crate) fn apply_replies(
    book: &mut BookDocument,
    answers: Vec<(Worksheet, Worksheet)>,
) -> Result<MergeReport, PipelineError> {
    apply_replies_with_notes(book, answers, &mut NoteNumbers::new())
}

fn apply_replies_with_notes(
    book: &mut BookDocument,
    mut answers: Vec<(Worksheet, Worksheet)>,
    note_numbers: &mut NoteNumbers,
) -> Result<MergeReport, PipelineError> {
    let mut candidate = book.clone();
    let mut count = 0;
    for (sheet, reply) in &mut answers {
        let (notes, mapping) = adopt_notes(&candidate, sheet, reply, note_numbers)?;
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
        }),
        Err(PipelineError::Missing(_)) => Err(PipelineError::Stale(receipt_path.into())),
        Err(error) => Err(error),
    }
}

pub(crate) fn check_chunk_candidate(
    book: &BookDocument,
    source: &BookDocument,
    manifest: &chunk::WorksheetManifest,
    dir: &Path,
    answers: Option<Vec<(Worksheet, Worksheet)>>,
) -> Result<bool, PipelineError> {
    let mut before = chunk_revision(book, source, manifest, &dir.join("merge-revisions.json"))?;
    let Some(answers) = answers else {
        return Ok(false);
    };
    let mut candidate = source.clone();
    apply_replies_with_notes(&mut candidate, answers, &mut before.note_numbers)?;
    Ok(&candidate == book && book != source)
}

pub fn merge_work_dir(work_dir: &Path) -> Result<MergeReport, PipelineError> {
    let dir = work_dir.join(chunk::CHUNKS_DIR);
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
        if *book == source {
            return Ok(MergeReport::default());
        }
        let after = ChunkRevision {
            revision: published_digest(&source)?,
            note_numbers,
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
