use std::path::{Path, PathBuf};

use revayat_core::{
    BookDocument, RunState, Severity, SignoffState, StageStatus, TranslationStage,
    published_digest, sha256_bytes, sha256_file,
};
use serde::{Deserialize, Serialize};

use crate::{
    PipelineError,
    editorial::{EditorialStatus, fluency, meaning},
    pages, qa, storage,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceFile {
    pub path: PathBuf,
    pub sha256: String,
}

impl EvidenceFile {
    pub fn capture(path: &Path) -> Result<Self, PipelineError> {
        let path = path
            .canonicalize()
            .map_err(|error| crate::error::io_error("resolve evidence", path, error))?;
        Ok(Self {
            sha256: sha256_file(&path)?,
            path,
        })
    }

    fn check(&self) -> Result<(), PipelineError> {
        if !self.path.is_absolute() || sha256_file(&self.path)? != self.sha256 {
            return Err(PipelineError::Stale(self.path.clone()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderEvidence {
    pub document: EvidenceFile,
    pub pdf: EvidenceFile,
    pub pages: Vec<EvidenceFile>,
}

impl RenderEvidence {
    pub fn write(&self, path: &Path) -> Result<(), PipelineError> {
        storage::write_json(path, self)
    }
}

pub fn check_delivery_document(work: &Path, document: &Path) -> Result<(), PipelineError> {
    let book = revayat_core::load_book(work.join(revayat_core::BOOK_FILENAME))?;
    let state = RunState::load(work)?;
    let verdict = check_signoff(work, &book, &state, &published_digest(&book)?);
    if verdict != SignoffState::Approved {
        return Err(PipelineError::Workflow(format!("delivery is {verdict:?}")));
    }
    let path = state
        .stages
        .get(&TranslationStage::FinalReviewDelivery)
        .and_then(|record| record.artifact_path.as_ref())
        .ok_or_else(|| PipelineError::Workflow("missing final review receipt".into()))?;
    let receipt: EvidenceFile = storage::read_json(path)?;
    receipt.check()?;
    let evidence: StageEvidence = storage::read_json(&receipt.path)?;
    if evidence.document.as_ref() != Some(&EvidenceFile::capture(document)?) {
        return Err(PipelineError::Stale(document.into()));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageEvidence {
    pub stage: TranslationStage,
    pub revision: String,
    pub document: Option<EvidenceFile>,
    pub rendering: Option<EvidenceFile>,
    pub reviewed_pages: Vec<String>,
}

fn check_evidence(
    work: &Path,
    book: &BookDocument,
    state: &RunState,
    evidence: &StageEvidence,
) -> Result<(), PipelineError> {
    use TranslationStage::*;
    if evidence.stage == InitialTranslation && !qa::qa_content(work, book)?.ok() {
        return Err(PipelineError::Workflow(
            "book or source coverage failed QA".into(),
        ));
    }
    if evidence.stage == IndependentReview {
        meaning::approval(work, book)?;
        if fluency::status_for(work, book)? != EditorialStatus::Accepted {
            return Err(PipelineError::Workflow(
                "current complete fluency approval is required".into(),
            ));
        }
    }
    if matches!(
        evidence.stage,
        TypesettingLayout | RecheckAndRepair | FinalReviewDelivery
    ) {
        let document = evidence
            .document
            .as_ref()
            .ok_or_else(|| PipelineError::Workflow("stage requires a checked DOCX".into()))?;
        document.check()?;
        if revayat_ooxml::check_docx(&document.path, Some(book))?
            .findings
            .iter()
            .any(|finding| finding.severity == Severity::Error)
        {
            return Err(PipelineError::Workflow(
                "stage DOCX failed package checks".into(),
            ));
        }
        if evidence.stage >= RecheckAndRepair {
            let rendering = evidence.rendering.as_ref().ok_or_else(|| {
                PipelineError::Workflow("stage requires a render-evidence file".into())
            })?;
            rendering.check()?;
            let rendering: RenderEvidence = storage::read_json(&rendering.path)?;
            if &rendering.document != document
                || rendering.pages.is_empty()
                || evidence
                    .reviewed_pages
                    .iter()
                    .ne(rendering.pages.iter().map(|page| &page.sha256))
            {
                return Err(PipelineError::Workflow(
                    "review must cover every rendered page of this DOCX in order".into(),
                ));
            }
            rendering.pdf.check()?;
            let pdf = revayat_ingest::inspect_pdf(&rendering.pdf.path)?;
            if pdf.page_count != rendering.pages.len() {
                return Err(PipelineError::Workflow(
                    "rendered PDF and review page counts differ".into(),
                ));
            }
            for page in rendering.pages {
                page.check()?;
                let reader = image::ImageReader::open(&page.path)
                    .and_then(image::ImageReader::with_guessed_format)
                    .map_err(|error| {
                        crate::error::io_error("inspect render page", &page.path, error)
                    })?;
                if reader.format() != Some(image::ImageFormat::Png) {
                    return Err(PipelineError::Workflow(
                        "visual evidence must contain rendered PNG pages".into(),
                    ));
                }
                reader
                    .into_dimensions()
                    .map_err(|source| PipelineError::Image {
                        path: page.path,
                        source,
                    })?;
            }
            if !pages::all_pdf_pages_accepted(work, book, state)? {
                return Err(PipelineError::Workflow(
                    "source PDF page review is incomplete or stale".into(),
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn check_signoff(
    work: &Path,
    book: &BookDocument,
    state: &RunState,
    revision: &str,
) -> SignoffState {
    for stage in TranslationStage::ALL {
        let Some(record) = state
            .stages
            .get(&stage)
            .filter(|record| record.revision == revision)
        else {
            return SignoffState::Pending(stage);
        };
        if record.status != StageStatus::Verified {
            return state.signoff(revision);
        }
        let verified = record.artifact_path.as_ref().is_some_and(|path| {
            let Ok(receipt) = storage::read_json::<EvidenceFile>(path) else {
                return false;
            };
            let Ok(bytes) = storage::read(&receipt.path) else {
                return false;
            };
            if !receipt.path.is_absolute() || sha256_bytes(&bytes) != receipt.sha256 {
                return false;
            }
            serde_json::from_slice::<StageEvidence>(&bytes).is_ok_and(|evidence| {
                evidence.revision == revision
                    && evidence.stage == stage
                    && check_evidence(work, book, state, &evidence).is_ok()
            })
        });
        if !verified {
            return SignoffState::Rejected(stage);
        }
    }
    state.signoff(revision)
}

pub(crate) fn record_stage(
    work: &Path,
    book: &BookDocument,
    stage: TranslationStage,
    artifact: &Path,
    verified_findings: usize,
) -> Result<(), PipelineError> {
    let revision = published_digest(book)?;
    let mut state = RunState::load(work)?;
    let artifact = EvidenceFile::capture(artifact)?;
    let bytes = storage::read(&artifact.path)?;
    let evidence: StageEvidence = serde_json::from_slice(&bytes)?;
    if sha256_bytes(&bytes) != artifact.sha256
        || evidence.revision != revision
        || evidence.stage != stage
    {
        return Err(PipelineError::Stale(artifact.path));
    }
    match check_signoff(work, book, &state, &revision) {
        SignoffState::Pending(previous) | SignoffState::Rejected(previous) if previous < stage => {
            return Err(PipelineError::Workflow(format!(
                "stage {previous:?} must be verified first"
            )));
        }
        _ => {}
    }
    check_evidence(work, book, &state, &evidence)?;
    let stage_file = work
        .join("pages")
        .canonicalize()
        .or_else(|error| {
            if error.kind() != std::io::ErrorKind::NotFound {
                return Err(error);
            }
            Ok::<_, std::io::Error>(work.canonicalize()?.join("pages"))
        })
        .map_err(|error| crate::error::io_error("resolve working directory", work, error))?
        .join(format!("stage-{stage:?}-{}.json", artifact.sha256));
    storage::write_json(&stage_file, &artifact)?;
    state.record(
        stage,
        StageStatus::Verified,
        Some(stage_file),
        &revision,
        verified_findings,
    )?;
    state.save(work)?;
    Ok(())
}
