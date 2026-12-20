use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use revayat_core::{BookDocument, sha256_bytes, sha256_file};
use revayat_ingest::{PdfSourcePage, render_pdf_pages};
use serde::{Deserialize, Serialize};

use crate::{
    PipelineError,
    error::io_error,
    render::{render_qa, wordrender},
    storage,
};

const DPI: f32 = 150.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageRenderEvidence {
    pub source_pdf_sha256: String,
    pub preview_sha256: String,
    pub source_png: PathBuf,
    pub target_pngs: Vec<PathBuf>,
    pub visual_sha256: String,
    pub findings: Vec<String>,
}

fn evidence_dir(work: &Path, page: u32) -> PathBuf {
    work.join("pages")
        .join("renders")
        .join(format!("page-{page:04}"))
}

fn target_path(dir: &Path, index: usize) -> PathBuf {
    dir.join(format!("target-{:04}.png", index + 1))
}

fn digest(source: &Path, targets: &[PathBuf]) -> Result<String, PipelineError> {
    let hashes = std::iter::once(source)
        .chain(targets.iter().map(PathBuf::as_path))
        .map(sha256_file)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(sha256_bytes(&serde_json::to_vec(&(
        "page-render-v1",
        hashes,
    ))?))
}

pub(crate) fn source_path(work: &Path, source: &PdfSourcePage) -> Result<PathBuf, PipelineError> {
    let page = source.page_number;
    if source.relative_pdf != format!("source/page-{page:04}.pdf") {
        return Err(PipelineError::Workflow(format!(
            "invalid source path for page {page}"
        )));
    }
    let path = work.join("pages").join(&source.relative_pdf);
    if !fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_file()) {
        return Err(PipelineError::Workflow(format!(
            "source-missing: page {page}"
        )));
    }
    if sha256_file(&path)? != source.sha256 {
        return Err(PipelineError::Workflow(format!(
            "source-hash-mismatch: page {page}"
        )));
    }
    Ok(path)
}

pub(crate) fn render(
    work: &Path,
    source: &PdfSourcePage,
    target: &BookDocument,
    preview: &Path,
    preview_sha256: String,
    timeout: Duration,
) -> Result<PageRenderEvidence, PipelineError> {
    let reference = source_path(work, source)?;
    let dir = evidence_dir(work, source.page_number);
    storage::create_dir(&dir)?;
    let dir = dir
        .canonicalize()
        .map_err(|error| io_error("resolve evidence directory", &dir, error))?;
    let scratch =
        tempfile::tempdir_in(&dir).map_err(|error| io_error("stage render", &dir, error))?;
    let input = scratch.path().join("source.pdf");
    fs::copy(&reference, &input).map_err(|error| io_error("copy source", &reference, error))?;
    if sha256_file(&input)? != source.sha256 {
        return Err(PipelineError::Stale(reference));
    }
    let source_pages = render_pdf_pages(&input, &scratch.path().join("source"), DPI)?;
    let [source_page] = source_pages.as_slice() else {
        return Err(PipelineError::Workflow(
            "expected one manifested source page".into(),
        ));
    };
    let preview_copy = scratch.path().join("preview.docx");
    fs::copy(preview, &preview_copy).map_err(|error| io_error("copy preview", preview, error))?;
    if sha256_file(&preview_copy)? != preview_sha256 {
        return Err(PipelineError::Stale(preview.into()));
    }
    let rendered = wordrender(&preview_copy, scratch.path(), timeout)?;
    let target_pages = render_pdf_pages(&rendered.pdf, &scratch.path().join("target"), DPI)?;
    let mut findings: Vec<_> = revayat_ooxml::check_docx(&preview_copy, Some(target))?
        .findings
        .into_iter()
        .filter(|finding| finding.severity == revayat_core::Severity::Error)
        .map(|finding| format!("{}: {}", finding.code, finding.detail))
        .collect();
    let source_png = dir.join("source.png");
    storage::write(&source_png, &storage::read(source_page)?)?;
    let mut target_pngs = Vec::new();
    for (index, page) in target_pages.iter().enumerate() {
        findings.extend(
            render_qa(source_page, page, None)?
                .findings
                .into_iter()
                .map(|finding| format!("target sheet {}: {finding}", index + 1)),
        );
        let path = target_path(&dir, index);
        storage::write(&path, &storage::read(page)?)?;
        target_pngs.push(path);
    }
    let evidence = PageRenderEvidence {
        source_pdf_sha256: source.sha256.clone(),
        preview_sha256,
        visual_sha256: digest(&source_png, &target_pngs)?,
        source_png,
        target_pngs,
        findings,
    };
    storage::write_json(&dir.join("report.json"), &evidence)?;
    Ok(evidence)
}

pub(crate) fn require_current(
    work: &Path,
    source: &PdfSourcePage,
    preview_sha256: &str,
    expected_visual: Option<&str>,
) -> Result<(), PipelineError> {
    source_path(work, source)?;
    let dir = evidence_dir(work, source.page_number);
    let dir = dir
        .canonicalize()
        .map_err(|error| io_error("resolve evidence directory", &dir, error))?;
    let path = dir.join("report.json");
    let evidence: PageRenderEvidence = storage::read_json(&path)?;
    let expected_targets = (0..evidence.target_pngs.len()).map(|index| target_path(&dir, index));
    if evidence.source_pdf_sha256 != source.sha256
        || evidence.preview_sha256 != preview_sha256
        || Some(evidence.visual_sha256.as_str()) != expected_visual
        || evidence.source_png != dir.join("source.png")
        || evidence.target_pngs.is_empty()
        || !expected_targets.eq(evidence.target_pngs.iter().cloned())
        || !evidence.findings.is_empty()
        || digest(&evidence.source_png, &evidence.target_pngs)? != evidence.visual_sha256
    {
        return Err(PipelineError::Stale(path));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_identity_changes_with_source_or_any_target_sheet()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("source.png");
        let targets = [target_path(dir.path(), 0), target_path(dir.path(), 1)];
        fs::write(&source, "source render")?;
        fs::write(&targets[0], "target one")?;
        fs::write(&targets[1], "target two")?;
        let expected = digest(&source, &targets)?;
        assert_eq!(expected, digest(&source, &targets)?);
        fs::write(&targets[1], "updated target two")?;
        assert_ne!(expected, digest(&source, &targets)?);
        fs::write(&targets[1], "target two")?;
        fs::write(&source, "updated source render")?;
        assert_ne!(expected, digest(&source, &targets)?);
        Ok(())
    }
}
