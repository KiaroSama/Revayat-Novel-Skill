use super::*;

#[test]
fn stage_identity_unprofiled_build_ignores_an_unused_sidecar() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let (evidence, mut stage, _) = prepared_render_review(work, &[""])?;
    fs::write(work.join("font-profile.json"), "unused draft profile")?;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    stage.stage = TranslationStage::FinalReviewDelivery;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    check_delivery_document(work, &evidence.document.path).map_err(Into::into)
}

#[test]
fn stage_identity_final_requires_the_same_recheck_document_and_render() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let (first, mut stage, _) = prepared_render_review(work, &[""])?;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    stage.stage = TranslationStage::FinalReviewDelivery;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    check_delivery_document(work, &first.document.path)?;

    let second_docx = work.join("second.docx");
    let book = revayat_core::load_book(work.join("book.json"))?;
    revayat_ooxml::build_docx(&book, &second_docx, &Default::default())?;
    let second_pdf = work.join("second.pdf");
    make_pdf(&second_pdf, false)?;
    let second_pages = revayat_ingest::render_pdf_pages(&second_pdf, &work.join("second"), 72.0)?;
    for document in [first.document.clone(), EvidenceFile::capture(&second_docx)?] {
        let second = RenderEvidence::capture(
            document.clone(),
            EvidenceFile::capture(&second_pdf)?,
            &second_pages,
            72.0,
        )?;
        let second_render = work.join("second-render.json");
        second.write(&second_render)?;
        let mut final_evidence = stage.clone();
        final_evidence.document = Some(document);
        final_evidence.rendering = Some(EvidenceFile::capture(&second_render)?);
        final_evidence.reviewed_pages = second
            .pages
            .iter()
            .map(|page| page.sha256.clone())
            .collect();
        let submission = work.join("second-final.json");
        fs::write(&submission, serde_json::to_vec(&final_evidence)?)?;

        assert!(
            pages::record_stage(work, final_evidence.stage, &submission, 0)
                .is_err_and(|error| error.to_string().contains("same DOCX and render"))
        );
        check_delivery_document(work, &first.document.path)?;

        let recorded = revayat_core::RunState::load(work)?;
        let mut stale = recorded.clone();
        let receipt = work.join("injected-receipt.json");
        fs::write(
            &receipt,
            serde_json::to_vec(&EvidenceFile::capture(&submission)?)?,
        )?;
        stale.record(
            final_evidence.stage,
            revayat_core::StageStatus::Verified,
            Some(receipt),
            &final_evidence.revision,
            0,
        )?;
        stale.save(work)?;
        assert_eq!(
            qa::qa_work_dir(work)?.signoff,
            Some(SignoffState::Rejected(final_evidence.stage))
        );
        recorded.save(work)?;
    }
    Ok(())
}
