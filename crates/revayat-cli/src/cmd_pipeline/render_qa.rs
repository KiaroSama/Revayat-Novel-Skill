use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use revayat_core::BookLock;
use revayat_pipeline::{
    render::{
        check_reference_pdf_destination, render_qa, wordrender_pdf_name, wordrender_with_reference,
    },
    stages::{EvidenceFile, IllustrationRenderReview, RenderEvidence},
};
use serde_json::Value;
use tempfile::TempPath;

use super::{RenderQaArgs, validation};

const EVIDENCE: &str = "render-evidence.json";
const PAGE_DIRS: [&str; 3] = ["target_pages", "source_pages", "diff_pages"];

pub fn run_render_qa(args: RenderQaArgs) -> Result<u8> {
    if let Some(docx) = &args.docx {
        return run_document_qa(&args, docx);
    }

    let source = args
        .source
        .context("provide either <docx> --out <dir> or --source <png> --target <png>")?;
    let target = args
        .target
        .context("--target <png> is required in PNG comparison mode")?;
    let report = render_qa(&source, &target, args.diff.as_deref())?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else if report.findings.is_empty() {
        println!(
            "Blank-page and aspect checks passed. Mean difference is {:.4}. Inspect the layout and fonts in the rendered pages.",
            report.mean_difference
        );
    } else {
        println!("render-qa findings: {}", report.findings.join(", "));
    }
    Ok(if report.findings.is_empty() { 0 } else { 1 })
}

fn run_document_qa(args: &RenderQaArgs, docx: &Path) -> Result<u8> {
    let out = args
        .out
        .as_deref()
        .context("--out <dir> is required when running render-qa on a DOCX")?;
    if args.timeout == 0 {
        bail!("timeout must be greater than zero");
    }
    let document = EvidenceFile::capture(docx)?;
    let pdf_name = wordrender_pdf_name(&document.path)?;
    let reference = args
        .source
        .as_deref()
        .map(EvidenceFile::capture)
        .transpose()?;
    let reference_path = reference.as_ref().map(|file| file.path.as_path());
    preflight(out, &pdf_name, reference_path)?;
    let profiles = validation::render_profiles(args.work.as_deref(), &document.path)?;
    fs::create_dir_all(out)?;
    let out = out.canonicalize()?;
    let _lock = BookLock::acquire(out.join(EVIDENCE))?;
    preflight(&out, &pdf_name, reference_path)?;
    let scratch = tempfile::Builder::new()
        .prefix("render-attempt-")
        .tempdir_in(&out)?;

    let result = document_qa_attempt(
        args,
        document,
        reference,
        profiles,
        &out,
        &pdf_name,
        scratch.path(),
    );
    let (mut summary, accepted) = match result {
        Ok(result) => result,
        Err(error) if scratch.path().join(&pdf_name).is_file() => {
            return Err(error.context(format!(
                "render diagnostics saved in {}",
                scratch.keep().display()
            )));
        }
        Err(error) => return Err(error),
    };
    if !accepted {
        summary["diagnostics"] = serde_json::to_value(scratch.keep())?;
    }
    println!("{}", serde_json::to_string_pretty(&summary)?);
    Ok(u8::from(!accepted))
}

fn document_qa_attempt(
    args: &RenderQaArgs,
    document: EvidenceFile,
    reference: Option<EvidenceFile>,
    profiles: Option<validation::RenderProfiles>,
    out: &Path,
    pdf_name: &Path,
    scratch: &Path,
) -> Result<(Value, bool)> {
    let reference_path = reference.as_ref().map(|file| file.path.as_path());
    let rendered = wordrender_with_reference(
        &document.path,
        scratch,
        Duration::from_secs(args.timeout),
        reference_path,
    )?;
    let pdf = EvidenceFile::capture(&rendered.pdf)?;
    let [target_dir, source_dir, diff_dir] = PAGE_DIRS.map(|name| scratch.join(name));
    let target_pngs = revayat_ingest::render_pdf_pages(&rendered.pdf, &target_dir, args.dpi)?;
    let mut evidence = RenderEvidence::capture(document, pdf, &target_pngs, args.dpi)?;
    let font_review = validation::font_review_template(
        profiles
            .as_ref()
            .and_then(|context| context.font.as_ref().map(|font| (&context.book, font))),
        &evidence,
    )?;
    let illustration_review = profiles
        .as_ref()
        .and_then(|context| context.illustrations.as_ref())
        .map(|profile| IllustrationRenderReview::template(profile, &evidence));
    let mut summary;
    let mut accepted = true;
    if let Some(reference_path) = reference_path {
        let source_pngs = revayat_ingest::render_pdf_pages(reference_path, &source_dir, args.dpi)?;
        fs::create_dir_all(&diff_dir)?;
        let mut comparisons = Vec::new();
        accepted = source_pngs.len() == target_pngs.len();
        for (i, (source, target)) in source_pngs.iter().zip(&target_pngs).enumerate() {
            let name = format!("page_{:04}_diff.png", i + 1);
            let report = render_qa(source, target, Some(&diff_dir.join(name)))?;
            accepted &= report.findings.is_empty();
            comparisons.push(report);
        }
        if accepted {
            for comparison in &mut comparisons {
                if let Some(path) = &mut comparison.diff_path {
                    *path = published_path(path, scratch, out)?;
                }
            }
        }
        summary = serde_json::json!({
            "source_pages": source_pngs.len(),
            "target_pages": target_pngs.len(),
            "comparisons": comparisons,
        });
    } else {
        summary = serde_json::json!({
            "pdf": out.join(pdf_name),
            "target_pages": target_pngs.iter().map(|path| published_path(path, scratch, out)).collect::<Result<Vec<_>>>()?,
        });
    }

    if evidence.pages.is_empty()
        || evidence.document
            != EvidenceFile::capture(args.docx.as_deref().context("missing DOCX")?)?
    {
        bail!("rendered document changed or produced no review pages");
    }
    if let Some((source, reference)) = args.source.as_deref().zip(reference.as_ref())
        && reference != &EvidenceFile::capture(source)?
    {
        bail!("reference PDF changed during render comparison");
    }
    if !accepted {
        summary["render_evidence"] = Value::Null;
        return Ok((summary, false));
    }

    preflight(out, pdf_name, reference_path)?;
    for name in PAGE_DIRS {
        let staged_dir = scratch.join(name);
        if staged_dir.is_dir() {
            let directory = out.join(name);
            fs::create_dir(&directory)?;
            for entry in fs::read_dir(staged_dir)? {
                let entry = entry?;
                publish_file(&entry.path(), &directory.join(entry.file_name()))?;
            }
        }
    }
    publish_file(&rendered.pdf, &out.join(pdf_name))?;
    evidence.pdf.path = out.join(pdf_name);
    evidence.write(&scratch.join(EVIDENCE))?;
    publish_file(&scratch.join(EVIDENCE), &out.join(EVIDENCE))?;
    summary["render_evidence"] = serde_json::to_value(out.join(EVIDENCE))?;
    if let Some(review) = font_review {
        summary["font_review"] = review;
    }
    if let Some(review) = illustration_review {
        summary["illustration_review"] = serde_json::to_value(review)?;
    }
    Ok((summary, true))
}

fn preflight(out: &Path, pdf_name: &Path, reference: Option<&Path>) -> Result<()> {
    let pdf = out.join(pdf_name);
    if let Some(reference) = reference {
        check_reference_pdf_destination(&pdf, reference)?;
    }
    for path in [pdf, out.join(EVIDENCE)]
        .into_iter()
        .chain(PAGE_DIRS.map(|name| out.join(name)))
    {
        match fs::symlink_metadata(&path) {
            Ok(_) => bail!(
                "output directory already contains render output at {}. Choose a fresh output directory",
                path.display()
            ),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error)
                    .with_context(|| format!("inspect render destination {}", path.display()));
            }
        }
    }
    Ok(())
}

fn published_path(staged: &Path, scratch: &Path, out: &Path) -> Result<PathBuf> {
    Ok(out.join(staged.strip_prefix(scratch)?))
}

fn publish_file(source: &Path, output: &Path) -> Result<()> {
    TempPath::try_from_path(source)?.persist_noclobber(output)?;
    Ok(())
}
