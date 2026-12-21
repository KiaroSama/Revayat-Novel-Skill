use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use revayat_core::{BookDocument, sha256_bytes, sha256_file};
use revayat_ingest::{
    PDF_SOURCE_FILENAME, PdfSourcePage, publish_input, render_pdf_pages, split_source_pages,
};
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

pub(crate) fn restore_missing<'a>(
    work: &Path,
    digest: &str,
    sources: impl Iterator<Item = &'a PdfSourcePage>,
) -> Result<(), PipelineError> {
    let sources: Vec<_> = sources.collect();
    let mut missing = Vec::new();
    for source in &sources {
        let path = work.join("pages").join(&source.relative_pdf);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing.push((*source, path))
            }
            _ => {
                source_path(work, source)?;
            }
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let pages = work.join("pages");
    for dir in [&pages, &pages.join("source")] {
        match fs::symlink_metadata(dir) {
            Ok(metadata) if metadata.file_type().is_dir() => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            _ => {
                return Err(PipelineError::Workflow(
                    "source restoration requires real page directories".into(),
                ));
            }
        }
    }
    let scratch = tempfile::tempdir_in(work)
        .map_err(|error| io_error("stage source restoration", work, error))?;
    let restored = split_source_pages(&work.join(PDF_SOURCE_FILENAME), digest, scratch.path())?;
    if restored.iter().ne(sources) {
        return Err(PipelineError::Workflow(
            "restored pages do not match the retained source census".into(),
        ));
    }
    for (source, path) in missing {
        let filename = path
            .file_name()
            .ok_or_else(|| PipelineError::Stale(path.clone()))?;
        let bytes = storage::read(&scratch.path().join(filename))?;
        if sha256_bytes(&bytes) != source.sha256 {
            return Err(PipelineError::Stale(path));
        }
        publish_input(&path, &bytes)?;
    }
    Ok(())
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

    #[test]
    fn current_report_cannot_redirect_to_other_rasters_or_hide_findings()
    -> Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir()?;
        let work = tmp.path();
        let source_dir = work.join("pages/source");
        fs::create_dir_all(&source_dir)?;
        let source_pdf = source_dir.join("page-0001.pdf");
        fs::write(&source_pdf, b"bound source bytes")?;
        let mut source = PdfSourcePage {
            page_number: 1,
            relative_pdf: "source/page-0001.pdf".into(),
            sha256: sha256_file(&source_pdf)?,
            geometry: revayat_core::PageGeometry::default(),
            scanned: false,
        };
        let dir = evidence_dir(work, 1);
        fs::create_dir_all(&dir)?;
        let dir = dir.canonicalize()?;
        let source_png = dir.join("source.png");
        let target_pngs = vec![target_path(&dir, 0), target_path(&dir, 1)];
        for image in std::iter::once(&source_png).chain(&target_pngs) {
            image::RgbImage::from_pixel(3, 3, image::Rgb([10, 20, 30])).save(image)?;
        }
        let mut report = PageRenderEvidence {
            source_pdf_sha256: source.sha256.clone(),
            preview_sha256: sha256_bytes(b"bound preview bytes"),
            visual_sha256: digest(&source_png, &target_pngs)?,
            source_png,
            target_pngs,
            findings: vec![],
        };
        let report_path = dir.join("report.json");
        storage::write_json(&report_path, &report)?;
        let verify = |source: &PdfSourcePage| {
            require_current(
                work,
                source,
                &report.preview_sha256,
                Some(&report.visual_sha256),
            )
        };
        verify(&source)?;
        source.relative_pdf = "source/alternate.pdf".into();
        assert!(
            verify(&source).is_err_and(|error| error.to_string().contains("invalid source path"))
        );
        source.relative_pdf = "source/page-0001.pdf".into();
        report.findings.push("unexpected-blank-page".into());
        storage::write_json(&report_path, &report)?;
        assert!(matches!(
            require_current(
                work,
                &source,
                &report.preview_sha256,
                Some(&report.visual_sha256)
            ),
            Err(PipelineError::Stale(_))
        ));
        report.findings.clear();
        report.target_pngs.swap(0, 1);
        report.visual_sha256 = digest(&report.source_png, &report.target_pngs)?;
        storage::write_json(&report_path, &report)?;
        assert!(matches!(
            require_current(
                work,
                &source,
                &report.preview_sha256,
                Some(&report.visual_sha256)
            ),
            Err(PipelineError::Stale(_))
        ));
        Ok(())
    }
}
