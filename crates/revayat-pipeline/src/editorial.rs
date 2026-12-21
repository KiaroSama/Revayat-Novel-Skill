use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use revayat_core::{BookDocument, Finding, Severity, load_book, published_digest, sha256_bytes};
use serde::{Deserialize, Serialize};

use crate::{PipelineError, chunk, merge, pages, storage, units::source_units};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorialStatus {
    Pending,
    Accepted,
    ChangesRequested,
    Refused,
    Applied,
    Stale,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorialUnit {
    pub id: String,
    pub source: Option<String>,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorialManifest {
    pub revision: String,
    pub request: String,
    pub units: Vec<EditorialUnit>,
    pub locked_terms: Vec<String>,
    pub sheets: Vec<EditorialSheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meaning_approval: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorialSheet {
    pub request: String,
    pub units: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewClaims {
    pub request: String,
    pub sheets: Vec<String>,
    pub reviewed: BTreeSet<String>,
}

impl ReviewClaims {
    fn validate(&self, manifest: &EditorialManifest) -> Result<(), PipelineError> {
        if self.request != manifest.request
            || self
                .sheets
                .iter()
                .ne(manifest.sheets.iter().map(|sheet| &sheet.request))
            || self.reviewed != manifest.units.iter().map(|unit| unit.id.clone()).collect()
        {
            return Err(PipelineError::Workflow(
                "review must identify every current sheet and reviewed unit".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FluencyEdit {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FluencyRecord {
    claims: ReviewClaims,
    meaning_sha256: String,
    edits: Vec<FluencyEdit>,
    applied_revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revision: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MeaningRecord {
    claims: ReviewClaims,
    findings: Vec<Finding>,
    repairs: revayat_core::RepairLedger,
}

fn book_path(work: &Path) -> PathBuf {
    work.join(revayat_core::BOOK_FILENAME)
}
fn manifest_path(work: &Path, stage: &str) -> PathBuf {
    work.join(stage).join("manifest.json")
}
fn reply_path(work: &Path, stage: &str) -> PathBuf {
    work.join(stage).join("review.json")
}

pub(crate) fn original_units(work: &Path) -> Result<BTreeMap<String, String>, PipelineError> {
    Ok(original_inventory(work)?.units)
}

pub(crate) struct OriginalInventory {
    pub units: BTreeMap<String, String>,
    pub prompts: Vec<(crate::prompt::PromptBinding, BTreeSet<String>)>,
}

pub const INTAKE_SOURCE_FILENAME: &str = "intake-source.json";

pub fn intake_source_identity(book: &BookDocument) -> Result<String, PipelineError> {
    Ok(format!(
        "intake1:{}",
        sha256_bytes(book.to_json()?.as_bytes())
    ))
}

pub fn glossary_count_source(
    work: &Path,
    glossary: &Path,
) -> Result<(BTreeMap<String, String>, bool), PipelineError> {
    let book = load_book(book_path(work))?;
    let inventory = original_inventory_for(work, &book, false)?;
    if !inventory.units.is_empty() || !inventory.prompts.is_empty() {
        let output = glossary
            .canonicalize()
            .map_err(|error| crate::error::io_error("resolve glossary", glossary, error))?;
        let bound = inventory
            .prompts
            .iter()
            .any(|(prompt, _)| prompt.glossary_input() == Some(&output));
        return Ok((inventory.units, bound));
    }
    let receipt = work.join(INTAKE_SOURCE_FILENAME);
    match storage::read_json::<String>(&receipt) {
        Ok(identity) if identity == intake_source_identity(&book)? => {}
        Ok(_) | Err(PipelineError::Missing(_)) => return Err(PipelineError::Workflow(
            "original source cannot be verified; restore its original worksheets or extract the retained source in a new work directory".into(),
        )),
        Err(error) => return Err(error),
    }
    Ok((
        source_units(&book)?
            .into_iter()
            .filter(|unit| unit.eligible())
            .map(|unit| (unit.id, unit.text))
            .collect(),
        false,
    ))
}

pub(crate) fn original_inventory(work: &Path) -> Result<OriginalInventory, PipelineError> {
    let book = load_book(book_path(work))?;
    original_inventory_for(work, &book, false)
}

fn original_inventory_for(
    work: &Path,
    book: &BookDocument,
    resume_edit: bool,
) -> Result<OriginalInventory, PipelineError> {
    if let Some(inventory) = crate::batch::original_inventory(work, book)? {
        return Ok(inventory);
    }
    let chunks = chunk::resolve_chunk_dir(work, None)?;
    let path = chunks.join(chunk::MANIFEST_FILENAME);
    let (sheets, prompt) = match path
        .try_exists()
        .map_err(|error| crate::error::io_error("check", &path, error))?
    {
        true => {
            let manifest = chunk::load_original(book, &chunks)?;
            (manifest.sheets, manifest.prompt)
        }
        false => match if resume_edit {
            pages::load_plan_for_edit_recovery(work, book)
        } else {
            pages::load_plan(work, book)
        } {
            Ok(plan) => (
                plan.jobs
                    .into_iter()
                    .flat_map(|job| std::iter::once(job.sheet).chain(job.additional_sheets))
                    .collect(),
                plan.prompt,
            ),
            Err(PipelineError::Missing(_)) => {
                return Ok(OriginalInventory {
                    units: BTreeMap::new(),
                    prompts: Vec::new(),
                });
            }
            Err(error) => return Err(error),
        },
    };
    let owners: BTreeSet<_> = source_units(book)?
        .into_iter()
        .map(|unit| unit.id)
        .collect();
    let mut groups = BTreeMap::<String, Vec<(usize, String)>>::new();
    for unit in sheets.into_iter().flat_map(|sheet| sheet.units) {
        let owner = if owners.contains(&unit.id) {
            &unit.id
        } else {
            revayat_core::base_of(&unit.id)
        };
        groups
            .entry(owner.into())
            .or_default()
            .push((revayat_core::index_of(&unit.id), unit.text));
    }
    let units: BTreeMap<_, _> = groups
        .into_iter()
        .map(|(id, mut parts)| {
            parts.sort_by_key(|part| part.0);
            let mut spans = Vec::new();
            for (_, part) in parts {
                spans.extend(revayat_core::parse_markup(&part));
            }
            (id, revayat_core::render_spans(&spans))
        })
        .collect();
    let prompts = prompt
        .into_iter()
        .map(|binding| (binding, units.keys().cloned().collect()))
        .collect();
    Ok(OriginalInventory { units, prompts })
}

pub fn glossary_review(
    work: &Path,
    glossary: &revayat_persian::glossary::Glossary,
) -> Result<Vec<String>, PipelineError> {
    glossary_findings(
        &load_book(book_path(work))?,
        &original_units(work)?,
        glossary,
    )
}

pub(crate) fn glossary_findings(
    book: &BookDocument,
    originals: &BTreeMap<String, String>,
    glossary: &revayat_persian::glossary::Glossary,
) -> Result<Vec<String>, PipelineError> {
    use revayat_persian::glossary::{self, MentionBlock, Translation};

    if originals.is_empty() {
        return Err(PipelineError::Workflow(
            "glossary review requires original worksheets".into(),
        ));
    }
    let units = source_units(book)?;
    let current = units
        .iter()
        .map(|unit| (unit.id.as_str(), unit))
        .collect::<BTreeMap<_, _>>();
    let paired = originals
        .iter()
        .map(|(id, source)| {
            let unit = current
                .get(id.as_str())
                .ok_or_else(|| PipelineError::Workflow(format!("missing translated unit {id}")))?;
            Ok(Translation {
                id,
                source,
                target: &unit.text,
            })
        })
        .collect::<Result<Vec<_>, PipelineError>>()?;
    let mut problems = glossary::voice_problems(glossary);
    for block in &paired {
        let ambiguous = glossary::ambiguous_source_terms(glossary, block.source, &book.language)
            .map_err(|error| PipelineError::Workflow(error.to_string()))?;
        problems.extend(ambiguous.into_iter().map(|term| {
            format!(
                "{}: ambiguous source term {term:?}; review it in context",
                block.id
            )
        }));
    }
    let findings = glossary::check_source(glossary, paired, &book.language)
        .map_err(|error| PipelineError::Workflow(error.to_string()))?;
    problems.extend(findings.into_iter().map(|finding| {
        format!(
            "{}: missing locked rendering {} ({})",
            finding.block, finding.expected, finding.entry
        )
    }));
    let mut planned = units
        .iter()
        .map(|unit| MentionBlock {
            id: unit.id.clone(),
            chapter: unit.chapter.clone().unwrap_or_default(),
            target: unit.text.clone(),
        })
        .collect::<Vec<_>>();
    glossary::enforce_first_mentions(glossary, &mut planned)
        .map_err(|error| PipelineError::Workflow(error.to_string()))?;
    problems.extend(
        units
            .iter()
            .zip(planned)
            .filter(|(unit, placement)| unit.text != placement.target)
            .map(|(unit, _)| format!("{}: locked term introduction differs from policy", unit.id)),
    );
    Ok(problems)
}

fn generate(
    work: &Path,
    book: &BookDocument,
    stage: &str,
    terms: &[String],
    resume_edit: bool,
    meaning_approval: Option<String>,
) -> Result<EditorialManifest, PipelineError> {
    let revision = published_digest(book)?;
    let originals = if stage == "meaning" {
        original_inventory_for(work, book, resume_edit)?.units
    } else {
        BTreeMap::new()
    };
    let units = source_units(book)?
        .into_iter()
        .filter(|unit| unit.eligible() || originals.contains_key(&unit.id))
        .map(|unit| {
            let source = originals.get(&unit.id).cloned();
            if stage == "meaning" && source.is_none() && !unit.translator_note {
                return Err(PipelineError::Workflow(format!(
                    "missing original for {}",
                    unit.id
                )));
            }
            Ok(EditorialUnit {
                source,
                id: unit.id,
                target: unit.text,
            })
        })
        .collect::<Result<Vec<_>, PipelineError>>()?;
    if stage == "meaning"
        && units.iter().filter(|unit| unit.source.is_some()).count() != originals.len()
    {
        return Err(PipelineError::Workflow(
            "a source unit is missing from the book".into(),
        ));
    }
    let locked_terms = terms
        .iter()
        .map(|term| term.trim())
        .filter(|term| !term.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let request = sheets::request(
        stage,
        &revision,
        &units,
        &locked_terms,
        meaning_approval.as_deref(),
    )?;
    let sheets = sheets::pack(&request, &units, &locked_terms)?;
    Ok(EditorialManifest {
        revision,
        request,
        units,
        locked_terms,
        sheets,
        meaning_approval,
    })
}

mod sheets;

fn sheets_for(
    work: &Path,
    stage: &str,
    terms: &[String],
) -> Result<EditorialManifest, PipelineError> {
    let path = manifest_path(work, stage);
    storage::create_dir(&work.join(stage))?;
    let _lock = revayat_core::BookLock::acquire(&path)?;
    let _book_lock = revayat_core::BookLock::acquire(book_path(work))?;
    let book = load_book(book_path(work))?;
    let meaning_approval = if stage == "fluency" {
        sheets::replacement_approval(work, &book)?
    } else {
        None
    };
    let manifest = generate(work, &book, stage, terms, false, meaning_approval)?;
    sheets::write(&work.join(stage), &manifest)?;
    storage::write_json(&path, &manifest)?;
    Ok(manifest)
}

fn write_review<T: Serialize + PartialEq + serde::de::DeserializeOwned>(
    path: &Path,
    review: &T,
) -> Result<(), PipelineError> {
    match storage::read(path) {
        Ok(bytes) => {
            if serde_json::from_slice::<T>(&bytes)
                .as_ref()
                .is_ok_and(|old| old == review)
            {
                return Ok(());
            }
            let archive = path.with_file_name(format!("review-{}.json", sha256_bytes(&bytes)));
            if !archive.exists() {
                storage::write(&archive, &bytes)?;
            }
        }
        Err(PipelineError::Missing(_)) => {}
        Err(error) => return Err(error),
    }
    storage::write_json(path, review)
}

fn current(
    work: &Path,
    book: &BookDocument,
    stage: &str,
    resume_edit: bool,
) -> Result<EditorialManifest, PipelineError> {
    let path = manifest_path(work, stage);
    let manifest: EditorialManifest = storage::read_json(&path)?;
    if (stage != "fluency" && manifest.meaning_approval.is_some())
        || manifest
            != generate(
                work,
                book,
                stage,
                &manifest.locked_terms,
                resume_edit,
                manifest.meaning_approval.clone(),
            )?
    {
        return Err(PipelineError::Stale(path));
    }
    sheets::validate(&work.join(stage), &manifest)?;
    Ok(manifest)
}

pub mod fluency {
    use super::*;
    const STAGE: &str = "fluency";

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct PendingApplication {
        before: String,
        after: String,
        proposal: FluencyRecord,
        report: merge::MergeReport,
    }

    fn journal(work: &Path) -> PathBuf {
        work.join(STAGE).join("apply-pending.json")
    }

    pub fn sheets(
        work: &Path,
        locked_terms: &[String],
    ) -> Result<EditorialManifest, PipelineError> {
        sheets_for(work, STAGE, locked_terms)
    }

    pub fn record(
        work: &Path,
        claims: ReviewClaims,
        edits: Vec<FluencyEdit>,
    ) -> Result<EditorialStatus, PipelineError> {
        let _lock = revayat_core::BookLock::acquire(manifest_path(work, STAGE))?;
        let _book_lock = revayat_core::BookLock::acquire(book_path(work))?;
        if journal(work)
            .try_exists()
            .map_err(|error| crate::error::io_error("check", &journal(work), error))?
        {
            return Err(PipelineError::Workflow(
                "resume the pending fluency application first".into(),
            ));
        }
        let book = load_book(book_path(work))?;
        let manifest = current(work, &book, STAGE, false)?;
        claims.validate(&manifest)?;
        sheets::edits_for(&manifest, &edits)?;
        let meaning_sha256 = meaning::approval(work, &book)?;
        let previous = sheets::check_approval(work, &manifest, &meaning_sha256)?;
        let result = if edits.is_empty() {
            EditorialStatus::Accepted
        } else {
            EditorialStatus::ChangesRequested
        };
        let revision = previous
            .filter(|previous| previous.claims == claims)
            .map_or(Some(manifest.revision), |previous| previous.revision);
        write_review(
            &reply_path(work, STAGE),
            &FluencyRecord {
                claims,
                meaning_sha256,
                edits,
                applied_revision: None,
                revision,
            },
        )?;
        Ok(result)
    }

    pub fn apply(work: &Path) -> Result<merge::MergeReport, PipelineError> {
        let _lock = revayat_core::BookLock::acquire(manifest_path(work, STAGE))?;
        let path = reply_path(work, STAGE);
        let journal = journal(work);
        let pending = pages::edit_book_revision(work, |book| {
            let record: FluencyRecord = storage::read_json(&path)?;
            let before = published_digest(book)?;
            let replay = match storage::read_json::<PendingApplication>(&journal) {
                Ok(pending) => {
                    let mut applied = pending.proposal.clone();
                    applied.applied_revision = Some(pending.after.clone());
                    if before == pending.after && (record == pending.proposal || record == applied)
                    {
                        return Ok(pending);
                    }
                    if before != pending.before || record != pending.proposal {
                        return Err(PipelineError::Stale(journal.clone()));
                    }
                    Some(pending)
                }
                Err(PipelineError::Missing(_)) => None,
                Err(error) => return Err(error),
            };
            if record.applied_revision.is_some() || record.edits.is_empty() {
                return Err(PipelineError::Workflow("no unapplied fluency edits".into()));
            }
            let manifest = current(work, book, STAGE, false)?;
            record.claims.validate(&manifest)?;
            if meaning::approval_for_edit(work, book, replay.is_some())? != record.meaning_sha256 {
                return Err(PipelineError::Stale(path.clone()));
            }
            let report = merge::apply_units(book, &sheets::edits_for(&manifest, &record.edits)?)?;
            let after = published_digest(book)?;
            if before == after {
                return Err(PipelineError::Workflow(
                    "fluency edits made no change".into(),
                ));
            }
            let pending = PendingApplication {
                before,
                after,
                proposal: record,
                report,
            };
            if let Some(replay) = replay {
                if replay != pending {
                    return Err(PipelineError::Stale(journal.clone()));
                }
            } else {
                storage::write_json(&journal, &pending)?;
            }
            Ok(pending)
        })?;
        let mut applied = pending.proposal.clone();
        applied.applied_revision = Some(pending.after);
        let live: FluencyRecord = storage::read_json(&path)?;
        if live != applied && live != pending.proposal {
            return Err(PipelineError::Stale(path));
        }
        write_review(&path, &applied)?;
        std::fs::remove_file(&journal)
            .map_err(|error| crate::error::io_error("remove", &journal, error))?;
        Ok(pending.report)
    }

    pub fn status(work: &Path) -> Result<EditorialStatus, PipelineError> {
        status_for(work, &load_book(book_path(work))?)
    }

    pub(crate) fn status_for(
        work: &Path,
        book: &BookDocument,
    ) -> Result<EditorialStatus, PipelineError> {
        if journal(work)
            .try_exists()
            .map_err(|error| crate::error::io_error("check", &journal(work), error))?
        {
            return Ok(EditorialStatus::Pending);
        }
        let path = reply_path(work, STAGE);
        let record: FluencyRecord = match storage::read_json(&path) {
            Ok(record) => record,
            Err(PipelineError::Missing(_)) => return Ok(EditorialStatus::Pending),
            Err(error) => return Err(error),
        };
        if let Some(revision) = record.applied_revision {
            return Ok(if published_digest(book)? == revision {
                EditorialStatus::Applied
            } else {
                EditorialStatus::Stale
            });
        }
        match current(work, book, STAGE, false) {
            Ok(manifest) if manifest.request == record.claims.request => {
                record.claims.validate(&manifest)?;
                if meaning::approval(work, book)? != record.meaning_sha256 {
                    return Ok(EditorialStatus::Stale);
                }
                sheets::edits_for(&manifest, &record.edits)?;
                Ok(if record.edits.is_empty() {
                    EditorialStatus::Accepted
                } else {
                    EditorialStatus::ChangesRequested
                })
            }
            Ok(_) | Err(PipelineError::Stale(_)) => Ok(EditorialStatus::Stale),
            Err(error) => Err(error),
        }
    }
}

pub mod meaning {
    use super::*;
    const STAGE: &str = "meaning";

    pub fn sheets(work: &Path) -> Result<EditorialManifest, PipelineError> {
        sheets_for(work, STAGE, &[])
    }

    pub fn record(
        work: &Path,
        claims: ReviewClaims,
        findings: Vec<Finding>,
    ) -> Result<EditorialStatus, PipelineError> {
        let _lock = revayat_core::BookLock::acquire(manifest_path(work, STAGE))?;
        let _book_lock = revayat_core::BookLock::acquire(book_path(work))?;
        let book = load_book(book_path(work))?;
        let manifest = current(work, &book, STAGE, false)?;
        let path = reply_path(work, STAGE);
        let mut repairs = match storage::read_json::<MeaningRecord>(&path) {
            Ok(previous) if previous.claims == claims && previous.findings == findings => {
                return checked(&manifest, &previous);
            }
            Ok(previous) => previous.repairs,
            Err(PipelineError::Missing(_)) => Default::default(),
            Err(error) => return Err(error),
        };
        let mut record = MeaningRecord {
            claims,
            findings,
            repairs: Default::default(),
        };
        checked(&manifest, &record)?;
        let event = sha256_bytes(&serde_json::to_vec(&(&record.claims, &record.findings))?);
        let mut arguments = BTreeMap::<(&str, &str), Vec<&str>>::new();
        for finding in record
            .findings
            .iter()
            .filter(|finding| finding.severity == Severity::Error)
        {
            arguments
                .entry((&finding.unit, &finding.code))
                .or_default()
                .push(&finding.detail);
        }
        let mut seen = BTreeSet::new();
        for ((id, code), arguments) in arguments {
            let unit = manifest
                .units
                .iter()
                .find(|unit| unit.id == id)
                .ok_or_else(|| PipelineError::Workflow(format!("unknown meaning unit {id}")))?;
            let key = serde_json::to_string(&(id, code))?;
            let source = serde_json::to_string(&(&book.source_sha256, id, &unit.source))?;
            let _ = repairs.record_attempt(
                &key,
                &source,
                &unit.target,
                &arguments.join("\n\n"),
                &event,
            );
            seen.insert(key);
        }
        repairs.close_absent(&seen);
        record.repairs = repairs;
        let verdict = checked(&manifest, &record)?;
        write_review(&path, &record)?;
        Ok(verdict)
    }

    fn checked(
        manifest: &EditorialManifest,
        record: &MeaningRecord,
    ) -> Result<EditorialStatus, PipelineError> {
        record.claims.validate(manifest)?;
        if record.findings.iter().any(|finding| {
            !record.claims.reviewed.contains(&finding.unit)
                || finding.code.trim().is_empty()
                || finding.detail.trim().is_empty()
        }) {
            return Err(PipelineError::Workflow(
                "meaning review must account for each current unit".into(),
            ));
        }
        if !record.repairs.blocked().is_empty() {
            return Ok(EditorialStatus::Refused);
        }
        Ok(
            if record
                .findings
                .iter()
                .any(|finding| finding.severity == Severity::Error)
            {
                EditorialStatus::ChangesRequested
            } else {
                EditorialStatus::Accepted
            },
        )
    }

    pub fn status(work: &Path) -> Result<EditorialStatus, PipelineError> {
        let book = load_book(book_path(work))?;
        let record: MeaningRecord = match storage::read_json(&reply_path(work, STAGE)) {
            Ok(record) => record,
            Err(PipelineError::Missing(_)) => return Ok(EditorialStatus::Pending),
            Err(error) => return Err(error),
        };
        match current(work, &book, STAGE, false) {
            Ok(manifest) if manifest.request == record.claims.request => {
                checked(&manifest, &record)
            }
            Ok(_) | Err(PipelineError::Stale(_)) => Ok(EditorialStatus::Stale),
            Err(error) => Err(error),
        }
    }

    pub(crate) fn approval(work: &Path, book: &BookDocument) -> Result<String, PipelineError> {
        approval_for_edit(work, book, false)
    }

    pub(super) fn approval_for_edit(
        work: &Path,
        book: &BookDocument,
        resume_edit: bool,
    ) -> Result<String, PipelineError> {
        let path = reply_path(work, STAGE);
        let bytes = storage::read(&path)?;
        let record = serde_json::from_slice(&bytes)?;
        if checked(&current(work, book, STAGE, resume_edit)?, &record)? != EditorialStatus::Accepted
        {
            return Err(PipelineError::Workflow(
                "meaning review has unresolved findings".into(),
            ));
        }
        Ok(sha256_bytes(&bytes))
    }
}
