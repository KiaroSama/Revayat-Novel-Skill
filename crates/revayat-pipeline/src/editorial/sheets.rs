use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use revayat_core::{BookDocument, published_digest, sha256_bytes};

use super::{
    EditorialManifest, EditorialSheet, EditorialUnit, FluencyEdit, FluencyRecord, manifest_path,
    meaning, reply_path,
};
use crate::{PipelineError, storage, units::check_preservation};

const MAX_UNITS: usize = 20;
const MAX_BYTES: usize = 32 * 1024;
const BOUND_REQUEST: &str = "editorial4:";
type Payload<'a> = (&'a EditorialSheet, &'a [EditorialUnit], &'a [String]);

pub(super) fn request(
    stage: &str,
    revision: &str,
    units: &[EditorialUnit],
    terms: &[String],
    meaning_approval: Option<&str>,
) -> Result<String, PipelineError> {
    let payload = (stage, revision, units, terms);
    if let Some(approval) = meaning_approval {
        return Ok(format!(
            "{BOUND_REQUEST}{}",
            sha256_bytes(&serde_json::to_vec(&(payload, approval))?)
        ));
    }
    Ok(format!(
        "editorial3:{}",
        sha256_bytes(&serde_json::to_vec(&payload)?)
    ))
}

fn previous_fluency(work: &Path) -> Result<Option<FluencyRecord>, PipelineError> {
    match storage::read_json(&reply_path(work, "fluency")) {
        Ok(record) => Ok(Some(record)),
        Err(PipelineError::Missing(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

fn same_revision(previous: &FluencyRecord, revision: &str) -> bool {
    previous
        .revision
        .as_deref()
        .is_none_or(|prior| prior == revision)
}

fn needs_binding(previous: &FluencyRecord, approval: &str) -> bool {
    previous.claims.request.starts_with(BOUND_REQUEST) || previous.meaning_sha256 != approval
}

pub(super) fn replacement_approval(
    work: &Path,
    book: &BookDocument,
) -> Result<Option<String>, PipelineError> {
    let Some(previous) = previous_fluency(work)? else {
        return Ok(None);
    };
    if !same_revision(&previous, &published_digest(book)?) {
        return Ok(None);
    }
    match meaning::approval(work, book) {
        Ok(approval) if needs_binding(&previous, &approval) => Ok(Some(approval)),
        Ok(_)
        | Err(PipelineError::Missing(_) | PipelineError::Stale(_) | PipelineError::Workflow(_)) => {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

pub(super) fn check_approval(
    work: &Path,
    manifest: &EditorialManifest,
    approval: &str,
) -> Result<Option<FluencyRecord>, PipelineError> {
    let previous = previous_fluency(work)?;
    match &manifest.meaning_approval {
        Some(expected) if expected != approval => {
            Err(PipelineError::Stale(manifest_path(work, "fluency")))
        }
        None if previous.as_ref().is_some_and(|previous| {
            same_revision(previous, &manifest.revision) && needs_binding(previous, approval)
        }) =>
        {
            Err(PipelineError::Workflow(
                "meaning approval changed; issue fresh fluency sheets before recording a review"
                    .into(),
            ))
        }
        _ => Ok(previous),
    }
}

pub(super) fn edits_for(
    manifest: &EditorialManifest,
    edits: &[FluencyEdit],
) -> Result<BTreeMap<String, String>, PipelineError> {
    let units: BTreeMap<_, _> = manifest
        .units
        .iter()
        .map(|unit| (unit.id.as_str(), &unit.target))
        .collect();
    let mut result = BTreeMap::new();
    for edit in edits {
        let Some(before) = units.get(edit.id.as_str()) else {
            return Err(PipelineError::Workflow(format!(
                "unknown editorial unit {}",
                edit.id
            )));
        };
        check_preservation(&edit.id, before, &edit.text)?;
        if revayat_core::footnote_refs_with_local(before, true)
            != revayat_core::footnote_refs_with_local(&edit.text, true)
        {
            return Err(PipelineError::Workflow(format!(
                "footnote markup changed in {}",
                edit.id
            )));
        }
        let old = revayat_core::plain_text(before);
        let new = revayat_core::plain_text(&edit.text);
        for term in &manifest.locked_terms {
            if old.matches(term).count() != new.matches(term).count() {
                return Err(PipelineError::Workflow(format!(
                    "locked term {term} changed in {}",
                    edit.id
                )));
            }
        }
        if result.insert(edit.id.clone(), edit.text.clone()).is_some() {
            return Err(PipelineError::Duplicate(edit.id.clone()));
        }
    }
    Ok(result)
}

pub(super) fn pack(
    request: &str,
    mut remaining: &[EditorialUnit],
    terms: &[String],
) -> Result<Vec<EditorialSheet>, PipelineError> {
    let mut sheets = Vec::new();
    while let Some(first) = remaining.first() {
        let mut packed = None;
        for count in 1..=remaining.len().min(MAX_UNITS) {
            let units = &remaining[..count];
            let sheet = EditorialSheet {
                request: format!(
                    "review2:{}",
                    sha256_bytes(&serde_json::to_vec(&(request, sheets.len(), units))?)
                ),
                units: units.iter().map(|unit| unit.id.clone()).collect(),
            };
            // JSON publication adds a trailing newline.
            if serde_json::to_vec_pretty(&(&sheet, units, terms))?.len() >= MAX_BYTES {
                break;
            }
            packed = Some(sheet);
        }
        let sheet = packed.ok_or_else(|| {
            PipelineError::Budget(format!(
                "review unit {} with its locked terms exceeds {MAX_BYTES} bytes; reduce the locked terms or split the unit before issuing a review",
                first.id
            ))
        })?;
        remaining = &remaining[sheet.units.len()..];
        sheets.push(sheet);
    }
    Ok(sheets)
}

fn issued<'a>(
    directory: &'a Path,
    manifest: &'a EditorialManifest,
) -> impl Iterator<Item = (PathBuf, Payload<'a>)> {
    let mut offset = 0;
    manifest
        .sheets
        .iter()
        .enumerate()
        .map(move |(index, sheet)| {
            let end = offset + sheet.units.len();
            let units = &manifest.units[offset..end];
            offset = end;
            (
                directory.join(format!("sheet-{:04}.json", index + 1)),
                (sheet, units, manifest.locked_terms.as_slice()),
            )
        })
}

pub(super) fn write(directory: &Path, manifest: &EditorialManifest) -> Result<(), PipelineError> {
    for (path, payload) in issued(directory, manifest) {
        storage::write_json(&path, &payload)?;
    }
    Ok(())
}

pub(super) fn validate(
    directory: &Path,
    manifest: &EditorialManifest,
) -> Result<(), PipelineError> {
    for (path, payload) in issued(directory, manifest) {
        match storage::read_json::<(EditorialSheet, Vec<EditorialUnit>, Vec<String>)>(&path) {
            Ok((sheet, units, terms))
                if (&sheet, units.as_slice(), terms.as_slice()) == payload => {}
            Ok(_) | Err(PipelineError::Missing(_) | PipelineError::Json(_)) => {
                return Err(PipelineError::Stale(path));
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}
