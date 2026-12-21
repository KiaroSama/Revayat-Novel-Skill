use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::Read,
    path::Path,
};

use revayat_core::BookDocument;
use revayat_ooxml::{ILLUSTRATION_PROFILE_PART, IllustrationProfile, OoxmlError, Package};
use serde::{Deserialize, Serialize};

use super::RenderEvidence;
use crate::{PipelineError, error::io_error};

pub const ILLUSTRATION_REVIEW_FILENAME: &str = "illustration-render-review.json";
const REVIEW_SCHEMA: &str = "revayat-novel/illustration-render-review@1";

pub fn load_illustration_profile(
    work: &Path,
    book: &BookDocument,
) -> Result<IllustrationProfile, PipelineError> {
    Ok(IllustrationProfile::load(work, book, |bytes| {
        serde_json::from_slice(bytes).map_err(|error| {
            OoxmlError::Image(format!("invalid illustration profile JSON: {error}"))
        })
    })?)
}

pub fn illustration_profile_for_document(
    work: &Path,
    book: &BookDocument,
    docx: &Path,
) -> Result<Option<IllustrationProfile>, PipelineError> {
    Package::open(docx)?
        .contains(ILLUSTRATION_PROFILE_PART)
        .then(|| load_illustration_profile(work, book))
        .transpose()
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IllustrationRenderReview {
    schema: String,
    reviewer: String,
    profile_digest: String,
    document_sha256: String,
    pdf_sha256: String,
    reviewed_pages: Vec<String>,
    placements: BTreeSet<String>,
    lettering_verified: bool,
    surrounding_art_verified: bool,
    no_clipping_or_seams: bool,
    geometry_verified: bool,
    descriptions_verified: bool,
}

impl IllustrationRenderReview {
    pub fn template(profile: &IllustrationProfile, evidence: &RenderEvidence) -> Self {
        Self {
            schema: REVIEW_SCHEMA.into(),
            reviewer: String::new(),
            profile_digest: profile.digest().into(),
            document_sha256: evidence.document.sha256.clone(),
            pdf_sha256: evidence.pdf.sha256.clone(),
            reviewed_pages: evidence
                .pages
                .iter()
                .map(|page| page.sha256.clone())
                .collect(),
            placements: profile
                .placement_ids()
                .into_iter()
                .map(str::to_owned)
                .collect(),
            lettering_verified: false,
            surrounding_art_verified: false,
            no_clipping_or_seams: false,
            geometry_verified: false,
            descriptions_verified: false,
        }
    }

    fn verify(
        &self,
        profile: &IllustrationProfile,
        evidence: &RenderEvidence,
    ) -> Result<(), PipelineError> {
        let expected = Self::template(profile, evidence);
        if self.schema != REVIEW_SCHEMA
            || self.reviewer.trim().is_empty()
            || self.reviewer.len() > 4096
            || self.reviewer.chars().any(char::is_control)
            || self.profile_digest != expected.profile_digest
            || self.document_sha256 != expected.document_sha256
            || self.pdf_sha256 != expected.pdf_sha256
            || self.reviewed_pages != expected.reviewed_pages
            || self.placements != expected.placements
            || !self.lettering_verified
            || !self.surrounding_art_verified
            || !self.no_clipping_or_seams
            || !self.geometry_verified
            || !self.descriptions_verified
        {
            return Err(PipelineError::Workflow("localized illustration requires current human lettering and render review for every approved placement".into()));
        }
        Ok(())
    }
}

pub(super) fn check_illustration_review(
    work: &Path,
    profile: &IllustrationProfile,
    evidence: &RenderEvidence,
) -> Result<(), PipelineError> {
    check_illustration_review_at(&work.join(ILLUSTRATION_REVIEW_FILENAME), profile, evidence)
}

pub(super) fn check_illustration_review_at(
    path: &Path,
    profile: &IllustrationProfile,
    evidence: &RenderEvidence,
) -> Result<(), PipelineError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| io_error("read illustration render review", path, error))?;
    if !metadata.is_file() {
        return Err(PipelineError::Workflow(
            "illustration render review must be a regular file".into(),
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(1024 * 1024 + 1).read_to_end(&mut bytes))
        .map_err(|error| io_error("read illustration render review", path, error))?;
    if bytes.len() > 1024 * 1024 {
        return Err(PipelineError::Workflow(
            "illustration render review exceeds the byte limit".into(),
        ));
    }
    let review: IllustrationRenderReview = serde_json::from_slice(&bytes)?;
    review.verify(profile, evidence)
}

#[cfg(test)]
#[path = "illustration_tests.rs"]
mod tests;
