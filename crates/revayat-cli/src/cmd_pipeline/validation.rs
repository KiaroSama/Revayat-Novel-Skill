use std::{
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use revayat_core::{
    BOOK_FILENAME, BookDocument, QA_REPORT_FILENAME, RUN_STATE_FILENAME, lock_path,
};
use revayat_ingest::{MINERU_SOURCE_FILENAME, OCR_ADOPTION_FILENAME, PDF_SOURCE_FILENAME};
use revayat_ooxml::{
    FONT_PROFILE_FILENAME, FONT_PROFILE_PART, FontProfile, ILLUSTRATION_PROFILE_FILENAME,
    ILLUSTRATION_PROFILE_PART, ILLUSTRATIONS_DIR, IllustrationProfile, OoxmlError, Package,
};
use revayat_pipeline::{
    chunk::{CHUNKS_DIR, resolve_chunk_dir},
    editorial::INTAKE_SOURCE_FILENAME,
    stages::{
        EDITION_PROOF_FILENAME, FONT_REVIEW_FILENAME, ILLUSTRATION_REVIEW_FILENAME, RenderEvidence,
        load_illustration_profile, verify_font_profile_render,
    },
};
use same_file::Handle;

pub(super) fn requested_font_profile(work: &Path, requested: bool) -> Result<Option<FontProfile>> {
    requested
        .then(|| {
            let path = work.join(FONT_PROFILE_FILENAME);
            let bytes =
                fs::read(&path).with_context(|| format!("read font profile {}", path.display()))?;
            Ok(serde_json::from_slice(&bytes)?)
        })
        .transpose()
}

pub(super) struct RenderProfiles {
    pub book: BookDocument,
    pub font: Option<FontProfile>,
    pub illustrations: Option<IllustrationProfile>,
}

pub(super) fn render_profiles(work: Option<&Path>, docx: &Path) -> Result<Option<RenderProfiles>> {
    let package = Package::open(docx)?;
    let font = package.contains(FONT_PROFILE_PART);
    let illustrations = package.contains(ILLUSTRATION_PROFILE_PART);
    if !font && !illustrations {
        return Ok(None);
    }
    let work = work.context("a profiled edition requires render-qa --work")?;
    let book = revayat_core::load_book(work.join(BOOK_FILENAME))?;
    let font = requested_font_profile(work, font)?;
    let illustrations = illustrations
        .then(|| load_illustration_profile(work, &book))
        .transpose()?;
    let report = revayat_ooxml::check_docx_with_profiles(
        docx,
        Some(&book),
        font.as_ref(),
        illustrations.as_ref(),
    )?;
    if !report.summary(None).ok {
        bail!("profiled DOCX failed package checks");
    }
    Ok(Some(RenderProfiles {
        book,
        font,
        illustrations,
    }))
}

pub(super) fn font_review_template(
    context: Option<(&BookDocument, &FontProfile)>,
    evidence: &RenderEvidence,
) -> Result<Option<serde_json::Value>> {
    context
        .map(|(book, profile)| {
            verify_font_profile_render(book, profile, &evidence.pdf)?;
            Ok(serde_json::json!({
                "schema": "revayat-novel/font-review@1",
                "reviewer": "",
                "profile_digest": profile.digest(),
                "document_sha256": evidence.document.sha256,
                "pdf_sha256": evidence.pdf.sha256,
                "reviewed_pages": evidence.pages.iter().map(|p| &p.sha256).collect::<Vec<_>>(),
                "roles": profile.used_roles(book)?,
                "glyphs_verified": false,
                "fallback_observed": false,
            }))
        })
        .transpose()
}

pub(super) fn check_build_output(
    work: &Path,
    book: &BookDocument,
    output: &Path,
) -> Result<(), OoxmlError> {
    let absolute = std::path::absolute(output)?;
    let (Some(parent), Some(name)) = (absolute.parent(), absolute.file_name()) else {
        return Err(OoxmlError::Unsupported(
            "build output needs a filename".into(),
        ));
    };
    let slot = resolve(parent)?.join(name);
    let resolved = resolve(&absolute)?;
    let outputs = [&slot, &resolved];
    let identity = regular_file_identity(&resolved)?;
    let refusal = || {
        OoxmlError::Unsupported(format!(
            "build output is a protected work path: {}",
            output.display()
        ))
    };
    let protected_dirs = [
        "assets",
        CHUNKS_DIR,
        "pages",
        "previews",
        "meaning",
        "fluency",
        "logs",
        ILLUSTRATIONS_DIR,
    ]
    .map(|name| work.join(name));
    let chunk_directory = work
        .join("chunk-location.json")
        .try_exists()?
        .then(|| {
            resolve_chunk_dir(work, None).map_err(|error| {
                OoxmlError::Unsupported(format!(
                    "cannot resolve protected chunk directory: {error}"
                ))
            })
        })
        .transpose()?;
    for local in protected_dirs.into_iter().chain(chunk_directory) {
        let actual = resolve(&local)?;
        if outputs
            .iter()
            .any(|out| path_matches(out, &local, true) || path_matches(out, &actual, true))
        {
            return Err(refusal());
        }
        if let Some(identity) = &identity
            && contains_identity(&actual, identity)?
        {
            return Err(refusal());
        }
    }
    let workflow_files = [
        BOOK_FILENAME,
        RUN_STATE_FILENAME,
        QA_REPORT_FILENAME,
        PDF_SOURCE_FILENAME,
        MINERU_SOURCE_FILENAME,
        OCR_ADOPTION_FILENAME,
        "source.html",
        "source.html.json",
        "ocr_sidecar.json",
        "ocr_review.json",
        "mineru-page-map.json",
        "mineru-intermediate.json",
        "speech-review.json",
        "chunk-location.json",
        "batch-source.json",
        "batch-reunion-pending.json",
        "batch-reunited.json",
        "editorial-edit-pending.json",
        EDITION_PROOF_FILENAME,
        INTAKE_SOURCE_FILENAME,
        FONT_PROFILE_FILENAME,
        FONT_REVIEW_FILENAME,
        ILLUSTRATION_PROFILE_FILENAME,
        ILLUSTRATION_REVIEW_FILENAME,
    ];
    for protected in workflow_files
        .into_iter()
        .map(|name| work.join(name))
        .chain(
            [
                BOOK_FILENAME,
                RUN_STATE_FILENAME,
                "chunk-location.json",
                "pages-workflow",
            ]
            .map(|name| lock_path(&work.join(name))),
        )
        .chain(
            book.assets
                .iter()
                .map(|asset| work.join("assets").join(&asset.rel_path)),
        )
    {
        let actual = resolve(&protected)?;
        if outputs
            .iter()
            .any(|out| path_matches(out, &protected, false) || path_matches(out, &actual, false))
        {
            return Err(refusal());
        }
        if let Some(identity) = &identity
            && regular_file_identity(&actual)?.as_ref() == Some(identity)
        {
            return Err(refusal());
        }
    }
    for out in outputs {
        if out.starts_with(work)
            && out.try_exists()?
            && !Package::open(out).is_ok_and(|package| package.contains("word/document.xml"))
        {
            return Err(refusal());
        }
    }
    Ok(())
}

fn regular_file_identity(path: &Path) -> Result<Option<Handle>, OoxmlError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(Some(Handle::from_path(path)?)),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn contains_identity(root: &Path, identity: &Handle) -> Result<bool, OoxmlError> {
    let mut directories = vec![root.to_owned()];
    while let Some(directory) = directories.pop() {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                directories.push(entry.path());
            } else if regular_file_identity(&entry.path())?.as_ref() == Some(identity) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn path_matches(path: &Path, reserved: &Path, subtree: bool) -> bool {
    if !cfg!(windows) {
        return if subtree {
            path.starts_with(reserved)
        } else {
            path == reserved
        };
    }
    let mut parts = path.components();
    reserved.components().all(|expected| {
        parts.next().is_some_and(|actual| {
            actual
                .as_os_str()
                .eq_ignore_ascii_case(expected.as_os_str())
        })
    }) && (subtree || parts.next().is_none())
}

fn resolve(path: &Path) -> Result<PathBuf, OoxmlError> {
    for existing in path.ancestors() {
        match existing.canonicalize() {
            Ok(mut real) => {
                let suffix = path.strip_prefix(existing).map_err(|error| {
                    OoxmlError::Unsupported(format!("cannot resolve build path: {error}"))
                })?;
                for component in suffix.components() {
                    match component {
                        Component::Normal(name) => real.push(name),
                        Component::ParentDir => {
                            real.pop();
                        }
                        _ => {}
                    }
                }
                return Ok(real);
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(OoxmlError::Unsupported(format!(
        "cannot resolve build path {}",
        path.display()
    )))
}
