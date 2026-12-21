use super::*;

fn mixed_pdf_work(work: &Path) -> TestResult {
    let source = work.join(revayat_ingest::PDF_SOURCE_FILENAME);
    make_pdf_pages(&source, &[true, false])?;
    let book = revayat_ingest::read_pdf(&source, &work.join("assets"))?;
    save_book(work.join("book.json"), &book)?;
    Ok(())
}

#[test]
fn ocr_census_case() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = tmp.path();
    mixed_pdf_work(work)?;
    let budget = ChunkBudget::default();
    pages::build(work, budget)?;
    let manifest = work.join("pages/manifest.json");
    let first = work.join("pages/source/page-0001.pdf");
    let second = work.join("pages/source/page-0002.pdf");
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    let mut missing = original.clone();
    missing["jobs"][0]["source_pdf"]
        .as_object_mut()
        .ok_or("source PDF receipt missing")?
        .remove("scanned");
    let mut flipped = original.clone();
    flipped["jobs"][0]["source_pdf"]["scanned"] = false.into();
    let mut swapped = original.clone();
    for (left, right) in [(0, 1), (1, 0)] {
        for field in ["sha256", "scanned", "geometry"] {
            swapped["jobs"][left]["source_pdf"][field] =
                original["jobs"][right]["source_pdf"][field].clone();
        }
    }
    let mut refused = Vec::new();
    for (name, changed) in [
        ("missing scan role", missing),
        ("flipped scan role", flipped),
    ] {
        fs::write(&manifest, serde_json::to_vec(&changed)?)?;
        refused.push((name, pages::build(work, budget).is_err()));
    }
    let first_bytes = fs::read(&first)?;
    fs::write(&first, fs::read(&second)?)?;
    fs::write(&second, first_bytes)?;
    fs::write(&manifest, serde_json::to_vec(&swapped)?)?;
    refused.push(("swapped pages", pages::build(work, budget).is_err()));
    assert!(refused.iter().all(|(_, result)| *result), "{refused:?}");
    Ok(())
}

#[test]
fn ocr_census_control() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = tmp.path();
    mixed_pdf_work(work)?;
    let budget = ChunkBudget::default();
    let plan = pages::build(work, budget)?;
    let pages: Vec<_> = plan
        .jobs
        .iter()
        .filter_map(|job| job.source_pdf.as_ref())
        .map(|source| (source.page_number, source.scanned))
        .collect();
    assert_eq!(pages, [(1, true), (2, false)]);
    assert_eq!(pages::build(work, budget)?, plan);
    Ok(())
}

fn prepare_ocr(work: &Path, content: serde_json::Value, adopt: bool) -> TestResult {
    let source = work.join(revayat_ingest::PDF_SOURCE_FILENAME);
    make_pdf(&source, true)?;
    let digest = revayat_core::sha256_file(&source)?;
    let sidecar = serde_json::to_vec(&serde_json::json!({
        "schema": "revayat-novel/ocr-sidecar@1",
        "recognition": "tesseract-tsv",
        "source_sha256": digest,
        "language": "eng",
        "raster_dpi": 72.0,
        "pages": [{"page_number": 1, "width_px": 1, "height_px": 1, "tokens": []}],
    }))?;
    let scratch = tempfile::tempdir_in(work)?;
    let sidecar_path = scratch.path().join("sidecar.json");
    fs::write(&sidecar_path, &sidecar)?;
    let review = serde_json::to_vec(&serde_json::json!({
        "source_sha256": digest,
        "ocr_sidecar_sha256": revayat_core::sha256_bytes(&sidecar),
        "pages": [{"page_number": 1, "content": content}],
    }))?;
    let review_path = scratch.path().join("review.json");
    fs::write(&review_path, &review)?;
    let book = if adopt {
        revayat_ingest::read_pdf_with_reviewed_ocr(&source, work, &sidecar_path, &review_path)?
    } else {
        fs::write(work.join("ocr_sidecar.json"), sidecar)?;
        fs::write(work.join("ocr_review.json"), review)?;
        revayat_ingest::read_pdf(&source, &work.join("assets"))?
    };
    save_book(work.join("book.json"), &book)?;
    Ok(())
}

#[test]
fn ocr_adoption_case() -> TestResult {
    let mut outcomes = Vec::new();
    for (content, modified) in [
        (
            serde_json::json!({"role":"prose_only","paragraphs":["An approved transcript."]}),
            serde_json::json!({"role":"prose_only","paragraphs":["A replacement transcript."]}),
        ),
        (
            serde_json::json!({"role":"mixed","items":[{"paragraph":"An approved transcript."},{"figure":[0,0,1,1]}]}),
            serde_json::json!({"role":"mixed","items":[{"paragraph":"An approved transcript."},{"figure":[1,0,1,1]}]}),
        ),
    ] {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = tmp.path();
        prepare_ocr(work, content, true)?;
        let review = work.join("ocr_review.json");
        let mut previous: serde_json::Value = serde_json::from_slice(&fs::read(&review)?)?;
        previous["pages"][0]["content"] = modified;
        fs::write(&review, serde_json::to_vec(&previous)?)?;
        let book = fs::read(work.join("book.json"))?;
        outcomes.push(pages::build(work, ChunkBudget::default()).is_err());
        assert_eq!(fs::read(work.join("book.json"))?, book);
    }
    assert_eq!(outcomes, [true, true]);
    Ok(())
}

#[test]
fn ocr_adoption_control() -> TestResult {
    for (content, adopt) in [
        (serde_json::json!({"role":"plate"}), false),
        (
            serde_json::json!({"role":"prose_only","paragraphs":["The approved transcript."]}),
            true,
        ),
    ] {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = tmp.path();
        prepare_ocr(work, content, adopt)?;
        let plan = pages::build(work, ChunkBudget::default())?;
        assert!(plan.jobs[0].ocr_review_sha256.is_some());
    }
    Ok(())
}

#[test]
fn source_restoration_case() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = tmp.path();
    mixed_pdf_work(work)?;
    let budget = ChunkBudget::default();
    let plan = pages::build(work, budget)?;
    let manifest = work.join("pages/manifest.json");
    let original_manifest = fs::read(&manifest)?;
    let sources = ["pages/source/page-0001.pdf", "pages/source/page-0002.pdf"];
    let expected = [
        fs::read(work.join(sources[0]))?,
        fs::read(work.join(sources[1]))?,
    ];
    for source in sources {
        fs::remove_file(work.join(source))?;
        assert_eq!(pages::build(work, budget)?, plan);
        for (name, bytes) in sources.iter().zip(&expected) {
            assert_eq!(fs::read(work.join(name))?, *bytes);
        }
        assert_eq!(fs::read(&manifest)?, original_manifest);
    }
    Ok(())
}

#[test]
fn source_restoration_control() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = tmp.path();
    mixed_pdf_work(work)?;
    let budget = ChunkBudget::default();
    pages::build(work, budget)?;
    let altered = work.join("pages/source/page-0001.pdf");
    let absent = work.join("pages/source/page-0002.pdf");
    fs::write(&altered, b"changed page")?;
    fs::remove_file(&absent)?;
    assert!(
        pages::build(work, budget)
            .is_err_and(|error| error.to_string().contains("source-hash-mismatch"))
    );
    assert_eq!(fs::read(&altered)?, b"changed page");
    assert!(!absent.exists());
    let source = work.join(revayat_ingest::PDF_SOURCE_FILENAME);
    make_pdf(&source, false)?;
    assert!(
        pages::build(work, budget)
            .is_err_and(|error| error.to_string().contains("source-hash-mismatch"))
    );
    assert_eq!(fs::read(&altered)?, b"changed page");
    assert!(!absent.exists());
    Ok(())
}

#[test]
fn mineru_plate_review_cannot_authorize_extracted_scan_prose() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = tmp.path();
    prepare_ocr(work, serde_json::json!({"role":"plate"}), false)?;
    let source = work.join(revayat_ingest::PDF_SOURCE_FILENAME);
    let items = work.join("external.json");
    let map = work.join("map.json");
    fs::write(
        &items,
        br#"[{"type":"text","text":"Unapproved scan transcript.","page_idx":0}]"#,
    )?;
    fs::write(
        &map,
        serde_json::to_vec(&serde_json::json!({
            "schema":"revayat-novel/mineru-page-map@1",
            "source_sha256":revayat_core::sha256_file(&source)?,
            "mineru_sha256":revayat_core::sha256_file(&items)?,
            "pages":[{"page_idx":0,"page_number":1}],
        }))?,
    )?;
    let book = revayat_ingest::import_mineru_with_source(&items, &source, &map, work)?;
    save_book(work.join("book.json"), &book)?;
    let plan = pages::build(work, ChunkBudget::default())?;
    assert!(
        plan.jobs[0]
            .source_pdf
            .as_ref()
            .is_some_and(|source| source.scanned)
    );
    for sheet in std::iter::once(&plan.jobs[0].sheet).chain(&plan.jobs[0].additional_sheets) {
        reply(&work.join("pages"), sheet)?;
    }
    pages::merge(work, 1)?;
    pages::preview(work, 1)?;
    assert!(
        pages::render(work, 1, Duration::ZERO)
            .is_err_and(|error| error.to_string().contains("MinerU scan prose"))
    );
    assert!(!work.join("pages/renders/page-0001/report.json").exists());
    Ok(())
}

fn derivative_stage(work: &Path, mixed: bool) -> TestResult {
    let decision = if mixed {
        serde_json::json!({"role":"mixed","items":[{"paragraph":"A short captioned scene."},{"figure":[0,0,1,1]}]})
    } else {
        serde_json::json!({"role":"plate"})
    };
    prepare_ocr(work, decision, mixed)?;
    let book_path = work.join("book.json");
    let source = revayat_core::load_book(&book_path)?;
    assert_eq!(source.assets.len(), 1);
    assert!(!source.assets[0].original_bytes_preserved);
    assert!(
        qa::qa_check(&source)
            .report
            .findings
            .iter()
            .any(|finding| finding.code == "asset-not-preserved")
    );
    let chunks = work.join("chunks");
    for sheet in &chunk::build_worksheets(&source, &chunks, ChunkBudget::default())?.sheets {
        reply(&chunks, sheet)?;
    }
    merge::merge_work_dir(work)?;
    let translated = revayat_core::load_book(&book_path)?;
    let evidence = StageEvidence {
        stage: TranslationStage::InitialTranslation,
        revision: published_digest(&translated)?,
        document: None,
        rendering: None,
        reviewed_pages: vec![],
    };
    fs::write(work.join("stage.json"), serde_json::to_vec(&evidence)?)?;
    Ok(())
}

#[test]
fn derived_assets_case() -> TestResult {
    for mixed in [false, true] {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = tmp.path();
        derivative_stage(work, mixed)?;
        let qa = qa::qa_work_dir(work)?;
        assert!(
            !qa.report
                .findings
                .iter()
                .any(|finding| finding.code == "asset-not-preserved"),
            "{mixed}: {:?}",
            qa.report
        );
        pages::record_stage(
            work,
            TranslationStage::InitialTranslation,
            &work.join("stage.json"),
            0,
        )?;
    }
    Ok(())
}

#[test]
fn derived_assets_control() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = tmp.path();
    derivative_stage(work, true)?;
    let source = work.join(revayat_ingest::PDF_SOURCE_FILENAME);
    let book = revayat_core::load_book(work.join("book.json"))?;
    let asset = work.join("assets").join(&book.assets[0].rel_path);
    let review = work.join("ocr_review.json");
    let original_review = fs::read(&review)?;
    let mut changed_crop: serde_json::Value = serde_json::from_slice(&original_review)?;
    changed_crop["pages"][0]["content"]["items"][1]["figure"] = serde_json::json!([1, 0, 1, 1]);
    let mut foreign: serde_json::Value = serde_json::from_slice(&original_review)?;
    foreign["source_sha256"] = "another source".into();
    let stage = work.join("stage.json");
    for (path, changed) in [
        (&review, serde_json::to_vec(&changed_crop)?),
        (&review, serde_json::to_vec(&foreign)?),
        (&asset, b"changed crop bytes".to_vec()),
    ] {
        let original = fs::read(path)?;
        fs::write(path, changed)?;
        assert!(
            pages::record_stage(work, TranslationStage::InitialTranslation, &stage, 0).is_err()
        );
        fs::write(path, original)?;
    }
    fs::remove_file(&source)?;
    assert!(pages::record_stage(work, TranslationStage::InitialTranslation, &stage, 0).is_err());
    Ok(())
}
