use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

use revayat_core::{
    BOOK_FILENAME, BookDocument, PublishedKind,
    provenance::{PublishedText, visit_published_text},
    published_digest, strip_bidi_controls,
};
use revayat_ingest::{PdfDestination, PdfNavigation};
use serde::{Deserialize, Serialize};

use super::{
    EvidenceFile, FontReview, IllustrationRenderReview, RenderEvidence, check_delivery_document,
    check_font_review_at, font_profile_for_document, illustration::check_illustration_review_at,
    illustration_profile_for_document, verify_font_profile_render,
};
use crate::{PipelineError, error::io_error, storage};

pub const EDITION_PROOF_FILENAME: &str = "edition-proof.json";
const SCHEMA: &str = "revayat-novel/edition-proof@1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EditionArtifact {
    file: EvidenceFile,
    modified: Duration,
}

impl EditionArtifact {
    fn capture(path: &Path) -> Result<Self, PipelineError> {
        let file = EvidenceFile::capture(path)?;
        let modified = fs::metadata(&file.path)
            .and_then(|metadata| metadata.modified())
            .map_err(|error| io_error("inspect edition artifact", path, error))?
            .duration_since(UNIX_EPOCH)
            .map_err(|_| {
                PipelineError::Workflow("invalid edition artifact modification time".into())
            })?;
        Ok(Self { file, modified })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EditionPage {
    number: usize,
    sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditionReview {
    schema: String,
    revision: String,
    source_sha256: String,
    document: EditionArtifact,
    pdf: EditionArtifact,
    rendering: EvidenceFile,
    navigation: PdfNavigation,
    pages: Vec<EditionPage>,
    font_review: Option<EvidenceFile>,
    artwork_review: Option<EvidenceFile>,
    reviewer: String,
    checked_navigation: bool,
    checked_pages: bool,
    checked_lineage: bool,
}

#[derive(Serialize)]
pub struct EditionPreparation {
    pub review: EditionReview,
    font_review: Option<FontReview>,
    artwork_review: Option<IllustrationRenderReview>,
}

/// Prepare the optional reading PDF's evidence for independent review.
pub fn prepare_edition(
    work: &Path,
    docx: &Path,
    pdf: &Path,
    out: &Path,
    dpi: f32,
) -> Result<EditionPreparation, PipelineError> {
    check_delivery_document(work, docx)?;
    let book = revayat_core::load_book(work.join(BOOK_FILENAME))?;
    let document = EditionArtifact::capture(docx)?;
    let pdf = EditionArtifact::capture(pdf)?;
    let navigation = revayat_ingest::read_pdf_navigation(&pdf.file.path, &pdf.file.sha256)?;
    check_authored_navigation(&book, &document.file.path, &navigation)?;
    let out = raster_directory(out, &pdf.file)?;
    let font = font_profile_for_document(work, docx)?;
    if let Some(profile) = &font {
        verify_font_profile_render(&book, profile, &pdf.file)?;
    }
    let illustrations = illustration_profile_for_document(work, &book, docx)?;
    let paths = revayat_ingest::render_pdf_pages(&pdf.file.path, &out, dpi)?;
    let rendered = RenderEvidence::capture(document.file.clone(), pdf.file.clone(), &paths, dpi)?;
    if rendered.pages.len() != navigation.page_count {
        return Err(PipelineError::Workflow(
            "reading PDF page census differs from rendered pages".into(),
        ));
    }
    let evidence_path = out.join("edition-render-evidence.json");
    revayat_ingest::publish_input(&evidence_path, &serde_json::to_vec_pretty(&rendered)?)?;
    let font_review = font
        .as_ref()
        .map(|profile| FontReview::template(&book, profile, &rendered))
        .transpose()?;
    let artwork_review = illustrations
        .as_ref()
        .map(|profile| IllustrationRenderReview::template(profile, &rendered));
    let review = EditionReview {
        schema: SCHEMA.into(),
        revision: published_digest(&book)?,
        source_sha256: book.source_sha256,
        document,
        pdf,
        rendering: EvidenceFile::capture(&evidence_path)?,
        navigation,
        pages: page_map(&rendered),
        font_review: None,
        artwork_review: None,
        reviewer: String::new(),
        checked_navigation: false,
        checked_pages: false,
        checked_lineage: false,
    };
    review.check_artifacts(&review.document.file.path, &review.pdf.file.path)?;
    Ok(EditionPreparation {
        review,
        font_review,
        artwork_review,
    })
}

fn raster_directory(out: &Path, pdf: &EvidenceFile) -> Result<PathBuf, PipelineError> {
    let absolute = std::path::absolute(out)
        .map_err(|error| io_error("resolve edition raster directory", out, error))?;
    let resolved = absolute
        .canonicalize()
        .or_else(|error| {
            let (Some(parent), Some(name)) = (absolute.parent(), absolute.file_name()) else {
                return Err(error);
            };
            if error.kind() != std::io::ErrorKind::NotFound {
                return Err(error);
            }
            Ok(parent.canonicalize()?.join(name))
        })
        .map_err(|error| io_error("resolve edition raster directory", out, error))?;
    let root = super::render_root(pdf)?;
    if resolved == root || !resolved.starts_with(root) {
        return Err(PipelineError::Workflow(
            "edition rasters need a separate directory inside the PDF directory".into(),
        ));
    }
    Ok(resolved)
}

/// Record an independent reading PDF review. Word-only sign-off is a separate receipt.
pub fn record_edition(work: &Path, review_path: &Path) -> Result<PathBuf, PipelineError> {
    let review: EditionReview = storage::read_json(review_path)?;
    review.check(work, &review.document.file.path, &review.pdf.file.path)?;
    let output = work.join(EDITION_PROOF_FILENAME);
    storage::write_json(&output, &review)?;
    Ok(output)
}

/// Reopen the reading PDF receipt against the current Word edition and requested PDF.
pub fn check_edition(work: &Path, docx: &Path, pdf: &Path) -> Result<EditionReview, PipelineError> {
    let review: EditionReview = storage::read_json(&work.join(EDITION_PROOF_FILENAME))?;
    review.check(work, docx, pdf)?;
    Ok(review)
}

impl EditionReview {
    fn check_artifacts(&self, docx: &Path, pdf: &Path) -> Result<(), PipelineError> {
        if EditionArtifact::capture(docx)? != self.document {
            return Err(PipelineError::Stale(docx.to_owned()));
        }
        if EditionArtifact::capture(pdf)? != self.pdf {
            return Err(PipelineError::Stale(pdf.to_owned()));
        }
        Ok(())
    }

    fn check(&self, work: &Path, docx: &Path, pdf: &Path) -> Result<(), PipelineError> {
        if self.schema != SCHEMA
            || self.reviewer.trim().is_empty()
            || self.reviewer.len() > 4096
            || self.reviewer.chars().any(char::is_control)
            || !self.checked_navigation
            || !self.checked_pages
            || !self.checked_lineage
        {
            return Err(PipelineError::Workflow(
                "reading PDF requires approved lineage, pages, and navigation".into(),
            ));
        }
        self.check_artifacts(docx, pdf)?;
        check_delivery_document(work, docx)?;
        let book = revayat_core::load_book(work.join(BOOK_FILENAME))?;
        if self.revision != published_digest(&book)? || self.source_sha256 != book.source_sha256 {
            return Err(PipelineError::Workflow(
                "reading PDF approval is for a different book revision or source".into(),
            ));
        }
        self.rendering.check()?;
        let rendered = RenderEvidence::read(&self.rendering.path)?;
        if rendered.document != self.document.file
            || rendered.pdf != self.pdf.file
            || page_map(&rendered) != self.pages
        {
            return Err(PipelineError::Workflow(
                "reading PDF rasters or lineage differ from the approved edition".into(),
            ));
        }
        rendered.check_rasters()?;
        let navigation =
            revayat_ingest::read_pdf_navigation(&self.pdf.file.path, &self.pdf.file.sha256)?;
        if navigation != self.navigation || navigation.page_count != self.pages.len() {
            return Err(PipelineError::Workflow(
                "reading PDF bookmarks, link destinations, or page order changed".into(),
            ));
        }
        check_authored_navigation(&book, &self.document.file.path, &navigation)?;
        if let Some(profile) = font_profile_for_document(work, docx)? {
            let review = self.font_review.as_ref().ok_or_else(|| {
                PipelineError::Workflow("reading PDF requires its own glyph review".into())
            })?;
            review.check()?;
            check_font_review_at(&review.path, &book, &profile, &rendered)?;
            review.check()?;
        } else if self.font_review.is_some() {
            return Err(PipelineError::Workflow(
                "reading PDF glyph review has no applied font profile".into(),
            ));
        }
        if let Some(profile) = illustration_profile_for_document(work, &book, docx)? {
            let review = self.artwork_review.as_ref().ok_or_else(|| {
                PipelineError::Workflow("reading PDF requires its own artwork review".into())
            })?;
            review.check()?;
            check_illustration_review_at(&review.path, &profile, &rendered)?;
            review.check()?;
        } else if self.artwork_review.is_some() {
            return Err(PipelineError::Workflow(
                "reading PDF artwork review has no applied illustration profile".into(),
            ));
        }
        self.rendering.check()?;
        self.check_artifacts(docx, pdf)
    }
}

fn page_map(rendering: &RenderEvidence) -> Vec<EditionPage> {
    rendering
        .pages
        .iter()
        .map(|page| EditionPage {
            number: page.number,
            sha256: page.sha256.clone(),
        })
        .collect()
}

fn check_authored_navigation(
    book: &BookDocument,
    docx: &Path,
    actual: &PdfNavigation,
) -> Result<(), PipelineError> {
    let text_key = |text: &str| {
        strip_bidi_controls(text)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut headings = Vec::new();
    let mut urls = BTreeSet::new();
    let mut local_links = revayat_ooxml::navigation_only_toc_links(docx, book)?;
    visit_published_text(book, |_, kind, text, _, _| {
        if let PublishedText::Runs(runs) = text {
            if kind == PublishedKind::Heading {
                let title: String = runs.iter().map(|run| run.text.as_str()).collect();
                headings.push(text_key(&title));
            }
            let mut last = None;
            for run in runs {
                let current = run.hyperlink.as_deref();
                if let Some(url) = current
                    && current != last
                {
                    if url.starts_with('#') {
                        local_links += 1;
                    } else {
                        urls.insert(url.to_owned());
                    }
                }
                last = current;
            }
        }
    });
    let mut bookmarks = actual
        .bookmarks
        .iter()
        .map(|bookmark| text_key(&bookmark.title));
    if headings
        .iter()
        .any(|heading| !bookmarks.any(|bookmark| &bookmark == heading))
    {
        return Err(PipelineError::Workflow(
            "reading PDF is missing an authored heading bookmark in order".into(),
        ));
    }
    let observed: BTreeSet<_> = actual
        .links
        .iter()
        .filter_map(|link| {
            if let PdfDestination::Uri { uri } = &link.destination {
                Some(uri.as_str())
            } else {
                None
            }
        })
        .collect();
    if urls.iter().any(|url| !observed.contains(url.as_str())) {
        return Err(PipelineError::Workflow(
            "reading PDF is missing an authored external link destination".into(),
        ));
    }
    if actual
        .links
        .iter()
        .filter(|link| matches!(link.destination, PdfDestination::Page { .. }))
        .count()
        < local_links
    {
        return Err(PipelineError::Workflow(
            "reading PDF is missing authored internal link or table of contents annotations".into(),
        ));
    }
    Ok(())
}
