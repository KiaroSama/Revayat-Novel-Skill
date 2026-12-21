use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

use revayat_core::{
    BookDocument, RunState, Severity, SignoffState, StageStatus, TranslationStage,
    published_digest, sha256_bytes, sha256_file,
};
use revayat_ooxml::{FONT_PROFILE_FILENAME, FONT_PROFILE_PART, FontProfile, FontRole, Package};
use serde::{Deserialize, Serialize};

use crate::{
    PipelineError,
    editorial::{EditorialStatus, fluency, meaning},
    page_jobs::ScanReview,
    pages, qa, storage,
};

#[cfg(test)]
#[path = "stages/font_review_tests.rs"]
mod font_review_tests;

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

// This version pins the Hayro raster settings shared by export and verification.
const RENDER_EVIDENCE_SCHEMA: &str = "revayat-novel/render-evidence@2";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderPage {
    pub number: usize,
    pub path: PathBuf,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderEvidence {
    schema: String,
    dpi: f32,
    pub document: EvidenceFile,
    pub pdf: EvidenceFile,
    pub pages: Vec<RenderPage>,
}

impl RenderEvidence {
    pub fn capture(
        document: EvidenceFile,
        pdf: EvidenceFile,
        paths: &[PathBuf],
        dpi: f32,
    ) -> Result<Self, PipelineError> {
        let root = render_root(&pdf)?;
        let pages = paths
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let file = EvidenceFile::capture(path)?;
                Ok(RenderPage {
                    number: index + 1,
                    path: file
                        .path
                        .strip_prefix(root)
                        .map_err(|_| {
                            PipelineError::Workflow(
                                "render page is outside the PDF directory".into(),
                            )
                        })?
                        .to_owned(),
                    sha256: file.sha256,
                })
            })
            .collect::<Result<_, PipelineError>>()?;
        let evidence = Self {
            schema: RENDER_EVIDENCE_SCHEMA.into(),
            dpi,
            document,
            pdf,
            pages,
        };
        evidence.check_rasters()?;
        Ok(evidence)
    }

    pub fn write(&self, path: &Path) -> Result<(), PipelineError> {
        storage::write_json(path, self)
    }

    fn read(path: &Path) -> Result<Self, PipelineError> {
        #[derive(Deserialize)]
        struct Schema {
            schema: Option<String>,
        }
        let bytes = storage::read(path)?;
        let schema: Schema = serde_json::from_slice(&bytes)?;
        if schema.schema.as_deref() != Some(RENDER_EVIDENCE_SCHEMA) {
            return Err(PipelineError::Workflow(
                "legacy or unsupported render evidence requires a fresh render and review".into(),
            ));
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    fn check_rasters(&self) -> Result<(), PipelineError> {
        let root = render_root(&self.pdf)?;
        let directory = self.pages.first().and_then(|page| page.path.parent());
        let pages = self
            .pages
            .iter()
            .enumerate()
            .map(|(index, page)| {
                let number = index + 1;
                let name = format!("page-{number:04}.png");
                if page.number != number
                    || page.path.parent() != directory
                    || page
                        .path
                        .file_name()
                        .is_none_or(|file| file != name.as_str())
                    || !page
                        .path
                        .components()
                        .all(|part| matches!(part, Component::Normal(_)))
                {
                    return Err(PipelineError::Workflow(format!(
                        "invalid generated raster location for PDF page {number}"
                    )));
                }
                let path = root.join(&page.path);
                let resolved = path
                    .canonicalize()
                    .map_err(|error| crate::error::io_error("resolve render page", &path, error))?;
                if resolved.as_os_str() != path.as_os_str() {
                    return Err(PipelineError::Workflow(format!(
                        "aliased raster location for PDF page {number}"
                    )));
                }
                Ok((path, page.sha256.as_str()))
            })
            .collect::<Result<Vec<_>, PipelineError>>()?;
        Ok(revayat_ingest::verify_rendered_pdf_pages(
            &self.pdf.path,
            &self.pdf.sha256,
            self.dpi,
            &pages,
        )?)
    }
}

fn render_root(pdf: &EvidenceFile) -> Result<&Path, PipelineError> {
    pdf.path
        .parent()
        .filter(|parent| parent.is_absolute())
        .ok_or_else(|| {
            PipelineError::Workflow("rendered PDF evidence needs an absolute path".into())
        })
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

pub const FONT_REVIEW_FILENAME: &str = "font-review.json";

mod edition;
mod illustration;
pub use edition::{
    EDITION_PROOF_FILENAME, EditionPreparation, EditionReview, check_edition, prepare_edition,
    record_edition,
};
pub use illustration::{
    ILLUSTRATION_REVIEW_FILENAME, IllustrationRenderReview, illustration_profile_for_document,
    load_illustration_profile,
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FontReview {
    schema: String,
    reviewer: String,
    profile_digest: String,
    document_sha256: String,
    pdf_sha256: String,
    reviewed_pages: Vec<String>,
    roles: BTreeSet<FontRole>,
    glyphs_verified: bool,
    fallback_observed: bool,
}

impl FontReview {
    fn template(
        book: &BookDocument,
        profile: &FontProfile,
        evidence: &RenderEvidence,
    ) -> Result<Self, PipelineError> {
        Ok(Self {
            schema: "revayat-novel/font-review@1".into(),
            reviewer: String::new(),
            profile_digest: profile.digest(),
            document_sha256: evidence.document.sha256.clone(),
            pdf_sha256: evidence.pdf.sha256.clone(),
            reviewed_pages: evidence
                .pages
                .iter()
                .map(|page| page.sha256.clone())
                .collect(),
            roles: profile.used_roles(book)?,
            glyphs_verified: false,
            fallback_observed: false,
        })
    }
}

pub fn font_profile_for_document(
    work: &Path,
    path: &Path,
) -> Result<Option<FontProfile>, PipelineError> {
    if Package::open(path)?.contains(FONT_PROFILE_PART) {
        return Ok(Some(load_font_profile(work)?));
    }
    Ok(None)
}

pub fn load_font_profile(work: &Path) -> Result<FontProfile, PipelineError> {
    storage::read_json(&work.join(FONT_PROFILE_FILENAME))
}

pub fn verify_font_profile_render(
    book: &BookDocument,
    profile: &FontProfile,
    pdf: &EvidenceFile,
) -> Result<BTreeSet<String>, PipelineError> {
    let allowed = [
        "Vazirmatn-Regular",
        "Vazirmatn-Bold",
        "Vazirmatn-Light",
        "Vazirmatn-Medium",
    ];
    let required = profile.required_pdf_faces(book)?;
    let observed = revayat_ingest::rendered_pdf_font_names(&pdf.path, &pdf.sha256)?;
    let unexpected: Vec<_> = observed
        .iter()
        .filter(|font| !allowed.contains(&font.as_str()))
        .collect();
    let missing: Vec<_> = required
        .into_iter()
        .filter(|face| !observed.contains(*face))
        .collect();
    if !unexpected.is_empty() || !missing.is_empty() {
        return Err(PipelineError::Workflow(format!(
            "rendered PDF has a substituted or missing font profile face (missing {missing:?}, unexpected {unexpected:?})",
        )));
    }
    Ok(observed)
}

fn check_font_review(
    work: &Path,
    book: &BookDocument,
    profile: &FontProfile,
    evidence: &RenderEvidence,
) -> Result<(), PipelineError> {
    check_font_review_at(&work.join(FONT_REVIEW_FILENAME), book, profile, evidence)
}

fn check_font_review_at(
    path: &Path,
    book: &BookDocument,
    profile: &FontProfile,
    evidence: &RenderEvidence,
) -> Result<(), PipelineError> {
    verify_font_profile_render(book, profile, &evidence.pdf)?;
    let review: FontReview = storage::read_json(path)?;
    let expected = FontReview::template(book, profile, evidence)?;
    if review.schema != expected.schema
        || review.reviewer.trim().is_empty()
        || !review.glyphs_verified
        || review.fallback_observed
        || review.profile_digest != expected.profile_digest
        || review.document_sha256 != expected.document_sha256
        || review.pdf_sha256 != expected.pdf_sha256
        || review.roles != expected.roles
        || review.reviewed_pages != expected.reviewed_pages
    {
        return Err(PipelineError::Workflow(
            "font profile requires current human glyph review covering all applied roles and pages"
                .into(),
        ));
    }
    Ok(())
}

fn check_evidence(
    work: &Path,
    book: &BookDocument,
    state: &RunState,
    evidence: &StageEvidence,
    scan: &ScanReview,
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
    if evidence.stage == FinalReviewDelivery {
        let recheck =
            read_bound_stage(state, RecheckAndRepair, &evidence.revision).ok_or_else(|| {
                PipelineError::Workflow("final review requires the verified recheck".into())
            })?;
        if recheck.document != evidence.document || recheck.rendering != evidence.rendering {
            return Err(PipelineError::Workflow(
                "final review requires the same DOCX and render as the verified recheck".into(),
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
        let profile = font_profile_for_document(work, &document.path)?;
        let illustrations = illustration_profile_for_document(work, book, &document.path)?;
        if revayat_ooxml::check_docx_with_profiles(
            &document.path,
            Some(book),
            profile.as_ref(),
            illustrations.as_ref(),
        )?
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
            let rendering = RenderEvidence::read(&rendering.path)?;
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
            rendering.check_rasters()?;
            if let Some(profile) = &profile {
                check_font_review(work, book, profile, &rendering)?;
            }
            if let Some(illustrations) = &illustrations {
                illustration::check_illustration_review(work, illustrations, &rendering)?;
            }
            if !pages::all_pdf_pages_accepted(work, book, state, scan)? {
                return Err(PipelineError::Workflow(
                    "source PDF page review is incomplete or stale".into(),
                ));
            }
        }
    }
    Ok(())
}

fn read_bound_stage(
    state: &RunState,
    stage: TranslationStage,
    revision: &str,
) -> Option<StageEvidence> {
    let path = state.stages.get(&stage)?.artifact_path.as_ref()?;
    let receipt: EvidenceFile = storage::read_json(path).ok()?;
    let bytes = storage::read(&receipt.path).ok()?;
    if !receipt.path.is_absolute() || sha256_bytes(&bytes) != receipt.sha256 {
        return None;
    }
    let evidence: StageEvidence = serde_json::from_slice(&bytes).ok()?;
    (evidence.revision == revision && evidence.stage == stage).then_some(evidence)
}

pub(crate) fn check_signoff(
    work: &Path,
    book: &BookDocument,
    state: &RunState,
    revision: &str,
) -> SignoffState {
    check_signoff_with_scan(work, book, state, revision, &ScanReview::default())
}

pub(crate) fn check_signoff_with_scan(
    work: &Path,
    book: &BookDocument,
    state: &RunState,
    revision: &str,
    scan: &ScanReview,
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
        let verified = read_bound_stage(state, stage, revision)
            .is_some_and(|evidence| check_evidence(work, book, state, &evidence, scan).is_ok());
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
    check_evidence(work, book, &state, &evidence, &ScanReview::default())?;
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
