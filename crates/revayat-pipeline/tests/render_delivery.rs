use std::{error::Error, fmt::Write, fs, path::Path, time::Duration};

use revayat_core::{
    BookDocument, Chapter, PageState, SignoffState, SourceFormat, TranslationStage,
    published_digest, save_book,
};
use revayat_pipeline::{
    PipelineError,
    chunk::{self, ChunkBudget, Worksheet},
    editorial::{EditorialManifest, EditorialStatus, ReviewClaims, fluency, meaning},
    merge, pages, qa, render,
    stages::{EvidenceFile, RenderEvidence, StageEvidence, check_delivery_document},
};

type TestResult = Result<(), Box<dyn Error>>;

#[path = "render_delivery/edition.rs"]
mod edition;
#[path = "render_delivery/intake.rs"]
mod intake;
#[path = "render_delivery/stage_identity.rs"]
mod stage_identity;

#[path = "render_delivery/pdf_fixture.rs"]
mod pdf_fixture;
#[path = "render_delivery/scan_index.rs"]
mod scan_index;

use pdf_fixture::{make_pdf, make_pdf_pages, make_pdf_streams};

fn reply(dir: &Path, sheet: &Worksheet) -> TestResult {
    let mut answer = sheet.clone();
    for unit in &mut answer.units {
        unit.text = "علی نامه را به خانه برد.".into();
    }
    fs::write(dir.join(answer.reply_filename()), answer.to_markdown())?;
    Ok(())
}

fn reviewed(manifest: EditorialManifest) -> ReviewClaims {
    ReviewClaims {
        request: manifest.request,
        sheets: manifest
            .sheets
            .into_iter()
            .map(|sheet| sheet.request)
            .collect(),
        reviewed: manifest.units.into_iter().map(|unit| unit.id).collect(),
    }
}

fn pdf_work(work: &Path, scanned: bool) -> TestResult {
    let source = work.join(revayat_ingest::PDF_SOURCE_FILENAME);
    make_pdf(&source, scanned)?;
    let book = revayat_ingest::read_pdf(&source, &work.join("assets"))?;
    save_book(work.join("book.json"), &book)?;
    Ok(())
}

#[test]
fn dotted_output_case() -> TestResult {
    let names = [
        ("draft.v2.docx", "draft.v2.pdf"),
        ("draft.v3.docx", "draft.v3.pdf"),
        ("کتاب.نسخه.۲.docx", "کتاب.نسخه.۲.pdf"),
    ];
    for (input, expected) in names {
        assert_eq!(
            render::wordrender_pdf_name(Path::new(input))?,
            Path::new(expected)
        );
    }
    if render::word_backend().is_none() {
        assert!(std::env::var_os("REVAYAT_REQUIRE_RENDERER").is_none());
        return Ok(());
    }
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let output = work.join("output");
    pdf_work(work, false)?;
    let book = revayat_core::load_book(work.join("book.json"))?;
    for (input, expected) in names {
        let docx = work.join(input);
        revayat_ooxml::build_docx(&book, &docx, &Default::default())?;
        let report = render::wordrender(&docx, &output, Duration::from_secs(30))?;
        assert_eq!(report.pdf.file_name(), Some(std::ffi::OsStr::new(expected)));
        assert!(fs::read(&report.pdf)?.starts_with(b"%PDF-"));
    }
    assert!(output.join("draft.v2.pdf").is_file());
    assert!(output.join("draft.v3.pdf").is_file());
    Ok(())
}

#[test]
fn dotted_output_control() -> TestResult {
    assert_eq!(
        render::wordrender_pdf_name(Path::new("plain.docx"))?,
        Path::new("plain.pdf")
    );
    if render::word_backend().is_none() {
        assert!(std::env::var_os("REVAYAT_REQUIRE_RENDERER").is_none());
        return Ok(());
    }
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    pdf_work(work, false)?;
    let book = revayat_core::load_book(work.join("book.json"))?;
    let docx = work.join("plain.docx");
    revayat_ooxml::build_docx(&book, &docx, &Default::default())?;
    let rendered = render::wordrender(&docx, &work.join("output"), Duration::from_secs(30))?;
    assert_eq!(
        rendered.pdf.file_name(),
        Some(std::ffi::OsStr::new("plain.pdf"))
    );
    assert!(fs::read(&rendered.pdf)?.starts_with(b"%PDF-"));
    Ok(())
}

#[test]
fn pdf_page_review_rechecks_source_and_every_raster() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    pdf_work(work, false)?;
    let plan = pages::build(work, ChunkBudget::default())?;
    assert_eq!(plan, pages::build(work, ChunkBudget::default())?);
    let job = &plan.jobs[0];
    assert_eq!(job.page, 1);
    let source = work.join("pages/source/page-0001.pdf");
    let source_bytes = fs::read(&source)?;
    fs::write(&source, b"replaced source")?;
    assert!(
        pages::build(work, ChunkBudget::default())
            .is_err_and(|error| error.to_string().contains("source-hash-mismatch"))
    );
    fs::write(&source, source_bytes)?;
    for sheet in std::iter::once(&job.sheet).chain(&job.additional_sheets) {
        reply(&work.join("pages"), sheet)?;
    }
    pages::merge(work, 1)?;
    let preview = pages::preview(work, 1)?;
    let mut review = pages::VisualReview {
        preview_sha256: preview.sha256,
        visual_sha256: None,
        layout_matches: true,
        text_readable: true,
        direction_correct: true,
        images_preserved: true,
        notes_preserved: true,
    };
    assert!(
        pages::review(work, 1, &review)
            .is_err_and(|error| error.to_string().contains("verified render"))
    );
    assert!(
        pages::render(work, 1, Duration::ZERO)
            .is_err_and(|error| error.to_string().contains("timeout must be positive"))
    );
    assert_eq!(pages::status(work)?.pages[&1], PageState::Failed);
    if !matches!(
        render::word_backend(),
        Some(render::WordBackend::LibreOffice(_))
    ) {
        assert!(
            std::env::var_os("REVAYAT_REQUIRE_RENDERER").is_none(),
            "equipped coverage requires LibreOffice"
        );
        return Ok(());
    }
    let visual = pages::render(work, 1, Duration::from_secs(30))?;
    assert!(visual.findings.is_empty(), "{:?}", visual.findings);
    assert!(visual.source_png.is_file() && visual.target_pngs.len() == 1);
    review.visual_sha256 = Some(visual.visual_sha256);
    assert_eq!(pages::review(work, 1, &review)?, PageState::QaPassed);
    assert_eq!(pages::accept(work, 1)?, PageState::Accepted);
    let target = &visual.target_pngs[0];
    let raster = fs::read(target)?;
    fs::write(target, b"different render")?;
    assert!(pages::accept(work, 1).is_err());
    assert_eq!(pages::status(work)?.pages[&1], PageState::Merged);
    fs::write(target, raster)?;
    assert_eq!(pages::accept(work, 1)?, PageState::Accepted);
    Ok(())
}

#[test]
fn scanned_pdf_cannot_render_without_reviewed_ocr() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    pdf_work(work, true)?;
    let plan = pages::build(work, ChunkBudget::default())?;
    let job = &plan.jobs[0];
    assert!(job.source_pdf.as_ref().is_some_and(|source| source.scanned));
    for sheet in std::iter::once(&job.sheet).chain(&job.additional_sheets) {
        reply(&work.join("pages"), sheet)?;
    }
    pages::merge(work, 1)?;
    let preview = pages::preview(work, 1)?;
    assert!(preview.path.is_file());
    assert!(
        pages::render(work, 1, Duration::from_secs(30)).is_err_and(|error| error
            .to_string()
            .to_ascii_lowercase()
            .contains("ocr_review"))
    );
    assert!(!work.join("pages/renders/page-0001/report.json").exists());

    let reviewed = work.join("reviewed");
    fs::create_dir(&reviewed)?;
    pdf_work(&reviewed, true)?;
    let book = revayat_core::load_book(reviewed.join("book.json"))?;
    let sidecar = serde_json::to_vec(&serde_json::json!({
        "schema": "revayat-novel/ocr-sidecar@1",
        "recognition": "tesseract-tsv",
        "source_sha256": book.source_sha256,
        "language": "eng",
        "raster_dpi": 72.0,
        "pages": [{"page_number": 1, "width_px": 468, "height_px": 648, "tokens": []}],
    }))?;
    let sidecar_path = reviewed.join("ocr_sidecar.json");
    fs::write(&sidecar_path, &sidecar)?;
    let review_path = reviewed.join("ocr_review.json");
    fs::write(
        &review_path,
        serde_json::to_vec(&serde_json::json!({
            "source_sha256": book.source_sha256,
            "ocr_sidecar_sha256": revayat_core::sha256_bytes(&sidecar),
            "pages": [{"page_number": 1, "content": {"role": "plate"}}],
        }))?,
    )?;
    let plan = pages::build(&reviewed, ChunkBudget::default())?;
    let job = &plan.jobs[0];
    assert_eq!(
        job.ocr_review_sha256,
        Some(revayat_core::sha256_file(&review_path)?)
    );
    for sheet in std::iter::once(&job.sheet).chain(&job.additional_sheets) {
        reply(&reviewed.join("pages"), sheet)?;
    }
    pages::merge(&reviewed, 1)?;
    pages::preview(&reviewed, 1)?;
    assert!(
        pages::render(&reviewed, 1, Duration::ZERO)
            .is_err_and(|error| error.to_string().contains("timeout must be positive"))
    );
    fs::write(&sidecar_path, b"changed input")?;
    assert!(
        pages::render(&reviewed, 1, Duration::ZERO)
            .is_err_and(|error| error.to_string().contains("stale scanned page"))
    );
    Ok(())
}

fn prepared_render_review(
    work: &Path,
    streams: &[&str],
) -> Result<(RenderEvidence, StageEvidence, Vec<std::path::PathBuf>), Box<dyn Error>> {
    prepared_render_review_with_chapter(
        work,
        streams,
        Chapter {
            id: "chapter".into(),
            index: 1,
            title: "The first letter".into(),
            ..Chapter::default()
        },
    )
}

fn prepared_render_review_with_chapter(
    work: &Path,
    streams: &[&str],
    chapter: Chapter,
) -> Result<(RenderEvidence, StageEvidence, Vec<std::path::PathBuf>), Box<dyn Error>> {
    let mut book = BookDocument::new(
        SourceFormat::Text,
        revayat_core::sha256_bytes(b"Synthetic source"),
        "A letter",
        "en",
    );
    book.chapters.push(chapter);
    let book_path = work.join("book.json");
    save_book(&book_path, &book)?;
    let chunks = work.join("chunks");
    let initial = chunk::build_worksheets(&book, &chunks, ChunkBudget::default())?;
    for sheet in &initial.sheets {
        reply(&chunks, sheet)?;
    }
    merge::merge_work_dir(work)?;
    let book = revayat_core::load_book(&book_path)?;
    assert_eq!(
        meaning::record(work, reviewed(meaning::sheets(work)?), Vec::new())?,
        EditorialStatus::Accepted
    );
    assert_eq!(
        fluency::record(work, reviewed(fluency::sheets(work, &[])?), Vec::new())?,
        EditorialStatus::Accepted
    );
    let docx = work.join("candidate.docx");
    revayat_ooxml::build_docx(&book, &docx, &Default::default())?;
    let sample = work.join("test-render.pdf");
    make_pdf_streams(&sample, streams)?;
    let pngs = revayat_ingest::render_pdf_pages(&sample, &work.join("target"), 72.0)?;
    let evidence = RenderEvidence::capture(
        EvidenceFile::capture(&docx)?,
        EvidenceFile::capture(&sample)?,
        &pngs,
        72.0,
    )?;
    let render_path = work.join("render.json");
    evidence.write(&render_path)?;
    let mut stage = StageEvidence {
        stage: TranslationStage::InitialTranslation,
        revision: published_digest(&book)?,
        document: Some(evidence.document.clone()),
        rendering: Some(EvidenceFile::capture(&render_path)?),
        reviewed_pages: evidence
            .pages
            .iter()
            .map(|page| page.sha256.clone())
            .collect(),
    };
    for next in TranslationStage::ALL.into_iter().take(4) {
        stage.stage = next;
        pages::record_stage(work, next, &write_stage(work, &stage)?, 0)?;
    }
    stage.stage = TranslationStage::RecheckAndRepair;
    Ok((evidence, stage, pngs))
}

fn write_stage(work: &Path, stage: &StageEvidence) -> Result<std::path::PathBuf, Box<dyn Error>> {
    let path = work.join(format!("{:?}.json", stage.stage));
    fs::write(&path, serde_json::to_vec(stage)?)?;
    Ok(path)
}

fn assign_render(work: &Path, stage: &mut StageEvidence, rendering: &RenderEvidence) -> TestResult {
    let render_path = work.join("render.json");
    rendering.write(&render_path)?;
    stage.rendering = Some(EvidenceFile::capture(&render_path)?);
    stage.reviewed_pages = rendering
        .pages
        .iter()
        .map(|page| page.sha256.clone())
        .collect();
    Ok(())
}

#[test]
fn page_raster_proof_case() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let (evidence, mut stage, pngs) = prepared_render_review(
        work,
        &["0 0 0 rg 20 20 25 25 re f", "0 0 0 rg 150 150 35 35 re f"],
    )?;
    assert_ne!(evidence.pages[0].sha256, evidence.pages[1].sha256);
    for scenario in [
        "repeated path",
        "reordered paths",
        "truncated PNG",
        "wrong pixels",
    ] {
        let mut changed = evidence.clone();
        let path = &pngs[0];
        let original = fs::read(path)?;
        match scenario {
            "repeated path" => changed.pages[1] = changed.pages[0].clone(),
            "reordered paths" => changed.pages.swap(0, 1),
            "truncated PNG" => {
                fs::write(path, &original[..original.len() / 2])?;
                changed.pages[0].sha256 = revayat_core::sha256_file(path)?;
            }
            "wrong pixels" => {
                fs::copy(&pngs[1], path)?;
                changed.pages[0].sha256 = revayat_core::sha256_file(path)?;
            }
            _ => return Err("unknown raster fixture".into()),
        }
        assign_render(work, &mut stage, &changed)?;
        let result = pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0);
        fs::write(path, &original)?;
        assert!(result.is_err(), "accepted {scenario}");
        assert!(
            !revayat_core::RunState::load(work)?
                .stages
                .contains_key(&stage.stage)
        );
    }
    Ok(())
}

#[test]
fn page_raster_proof_control() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let (evidence, mut stage, pngs) = prepared_render_review(work, &["", ""])?;
    assert_ne!(pngs[0], pngs[1]);
    assert_eq!(evidence.pages[0].sha256, evidence.pages[1].sha256);
    let legacy = work.join("legacy-render.json");
    fs::write(
        &legacy,
        serde_json::to_vec(&serde_json::json!({
            "document": &evidence.document,
            "pdf": &evidence.pdf,
            "pages": pngs.iter().map(|path| EvidenceFile::capture(path)).collect::<Result<Vec<_>, _>>()?,
        }))?,
    )?;
    stage.rendering = Some(EvidenceFile::capture(&legacy)?);
    assert!(
        pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0).is_err_and(
            |error| error
                .to_string()
                .contains("requires a fresh render and review")
        )
    );
    assign_render(work, &mut stage, &evidence)?;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    Ok(())
}

#[test]
fn delivery_checks_sample_pdf_census_and_pins_the_reviewed_artifacts() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let (mut evidence, mut stage, pngs) =
        prepared_render_review(work, &["BT /F1 16 Tf 72 550 Td (A letter.) Tj ET"])?;
    let render_path = work.join("render.json");
    let docx = evidence.document.path.clone();
    let mut extra = evidence.pages[0].clone();
    extra.number = 2;
    extra.path.set_file_name("page-0002.png");
    fs::copy(&pngs[0], work.join(&extra.path))?;
    evidence.pages.push(extra);
    evidence.write(&render_path)?;
    stage.rendering = Some(EvidenceFile::capture(&render_path)?);
    stage.reviewed_pages.push(stage.reviewed_pages[0].clone());
    assert!(
        pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)
            .is_err_and(|error| error.to_string().contains("counts differ"))
    );

    evidence.pages.pop();
    stage.reviewed_pages.pop();
    let actual_page = evidence.pages[0].clone();
    let original = fs::read(&pngs[0])?;
    fs::write(&pngs[0], b"\x89PNG\r\n\x1a\n")?;
    evidence.pages[0].sha256 = revayat_core::sha256_file(&pngs[0])?;
    stage.reviewed_pages[0].clone_from(&evidence.pages[0].sha256);
    evidence.write(&render_path)?;
    stage.rendering = Some(EvidenceFile::capture(&render_path)?);
    assert!(
        pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)
            .is_err_and(|error| error.to_string().contains("invalid PNG"))
    );
    fs::write(&pngs[0], original)?;
    stage.reviewed_pages[0].clone_from(&actual_page.sha256);
    evidence.pages[0] = actual_page;
    evidence.write(&render_path)?;
    stage.rendering = Some(EvidenceFile::capture(&render_path)?);
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    stage.stage = TranslationStage::FinalReviewDelivery;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    assert!(qa::qa_work_dir(work)?.ok());
    check_delivery_document(work, &docx)?;
    let copy = work.join("unreviewed.docx");
    fs::copy(&docx, &copy)?;
    assert!(matches!(
        check_delivery_document(work, &copy),
        Err(PipelineError::Stale(_))
    ));
    fs::write(&pngs[0], b"changed reference image")?;
    assert_eq!(
        qa::qa_work_dir(work)?.signoff,
        Some(SignoffState::Rejected(TranslationStage::RecheckAndRepair))
    );
    assert!(check_delivery_document(work, &docx).is_err());
    Ok(())
}
