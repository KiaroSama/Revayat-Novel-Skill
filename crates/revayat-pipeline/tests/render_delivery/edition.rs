use serde_json::{Value, json};

use revayat_pipeline::stages::{check_edition, prepare_edition, record_edition};

use super::*;

fn pdf_fixture(path: &Path, title: Option<&str>, top: u32) -> TestResult {
    edition_pdf_fixture(path, title, &format!("/Dest [4 0 R /XYZ 0 {top} null]"))
}

fn edition_pdf_fixture(path: &Path, title: Option<&str>, destination: &str) -> TestResult {
    let stream = |value: &str| format!("<< /Length {} >>\nstream\n{value}\nendstream", value.len());
    let outline = if title.is_some() {
        "/Outlines 8 0 R"
    } else {
        ""
    };
    let encoded =
        title
            .unwrap_or_default()
            .encode_utf16()
            .fold(String::from("feff"), |mut result, code| {
                let _ = write!(result, "{code:04x}");
                result
            });
    let objects = [
        format!("<< /Type /Catalog /Pages 2 0 R {outline} >>"),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 96 96] /Resources << /Font << /F1 10 0 R >> >> /Contents 5 0 R /Annots [7 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 96 96] /Resources <<>> /Contents 6 0 R >>".into(),
        stream("BT /F1 10 Tf 2 5 Td (Read letter) Tj ET"),
        stream("0 0 0 rg 40 40 25 25 re f"),
        if destination.is_empty() { "<< /Type /Annot /Subtype /Text /Rect [2 2 46 18] >>".into() } else { format!("<< /Type /Annot /Subtype /Link /Rect [2 2 46 18] {destination} >>") },
        "<< /Type /Outlines /First 9 0 R /Last 9 0 R /Count 1 >>".into(),
        format!("<< /Title <{encoded}> /Parent 8 0 R /Dest [4 0 R /XYZ 0 32 null] >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ];
    let mut pdf = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        writeln!(pdf, "{} 0 obj\n{object}\nendobj", index + 1)?;
    }
    let xref = pdf.len();
    let count = objects.len() + 1;
    writeln!(pdf, "xref\n0 {count}\n0000000000 65535 f ")?;
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ")?;
    }
    writeln!(
        pdf,
        "trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )?;
    fs::write(path, pdf)?;
    Ok(())
}

fn approved_word(
    work: &Path,
    visible_heading: bool,
) -> Result<(std::path::PathBuf, String), Box<dyn Error>> {
    let mut chapter = Chapter {
        id: "chapter".into(),
        index: 1,
        title: "Chapter 1".into(),
        ..Chapter::default()
    };
    if visible_heading {
        chapter.title = "The first letter".into();
        chapter.blocks.push(revayat_core::Block::Heading {
            page_break_before: None,
            id: "heading".into(),
            level: 1,
            runs: vec![revayat_core::TextRun {
                text: chapter.title.clone(),
                ..Default::default()
            }],
        });
    }
    let (evidence, mut stage, _) = prepared_render_review_with_chapter(work, &[""], chapter)?;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    stage.stage = TranslationStage::FinalReviewDelivery;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    let book = revayat_core::load_book(work.join("book.json"))?;
    let chapter = book.chapters.first().ok_or("missing synthetic chapter")?;
    if visible_heading {
        let heading = chapter.blocks.first().ok_or("missing visible heading")?;
        let heading: String = heading.runs().iter().map(|run| run.text.as_str()).collect();
        assert_eq!(chapter.title, heading);
    }
    Ok((evidence.document.path, chapter.title.clone()))
}

fn approved_claims(mut review: Value) -> Value {
    review["reviewer"] = json!("Synthetic reviewer");
    review["checked_navigation"] = json!(true);
    review["checked_pages"] = json!(true);
    review["checked_lineage"] = json!(true);
    review
}

#[test]
fn edition_proof_word_only_and_matching_pair() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let (docx, _) = approved_word(work, false)?;
    let pdf = work.join("reader.pdf");
    pdf_fixture(&pdf, None, 32)?;
    check_delivery_document(work, &docx)?;
    assert!(matches!(
        check_edition(work, &docx, &pdf),
        Err(PipelineError::Missing(_))
    ));

    let review = serde_json::to_value(
        prepare_edition(work, &docx, &pdf, &work.join("reader"), 72.0)?.review,
    )?;
    let submission = work.join("edition-submission.json");
    fs::write(&submission, serde_json::to_vec(&review)?)?;
    assert!(record_edition(work, &submission).is_err());
    fs::write(&submission, serde_json::to_vec(&approved_claims(review))?)?;
    let receipt = record_edition(work, &submission)?;
    assert!(receipt.is_file());
    check_edition(work, &docx, &pdf)?;

    pdf_fixture(&pdf, None, 60)?;
    assert!(matches!(
        check_edition(work, &docx, &pdf),
        Err(PipelineError::Stale(_))
    ));
    check_delivery_document(work, &docx)?;
    Ok(())
}

#[test]
fn edition_proof_checks_bookmarks_page_order_and_rebuilt_lineage() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let (docx, heading) = approved_word(work, true)?;
    let pdf = work.join("reader.pdf");
    let out = work.join("reader");
    pdf_fixture(&pdf, None, 32)?;
    assert!(
        prepare_edition(work, &docx, &pdf, &out, 72.0).is_err_and(|error| error
            .to_string()
            .contains("missing an authored heading bookmark"))
    );
    assert!(!out.exists());
    pdf_fixture(&pdf, Some(&heading), 32)?;
    let blank = serde_json::to_value(prepare_edition(work, &docx, &pdf, &out, 72.0)?.review)?;
    let review = approved_claims(blank);
    let submission = work.join("edition-submission.json");
    let mut reordered = review.clone();
    reordered["pages"]
        .as_array_mut()
        .ok_or("missing physical page map")?
        .swap(0, 1);
    fs::write(&submission, serde_json::to_vec(&reordered)?)?;
    assert!(
        record_edition(work, &submission)
            .is_err_and(|error| error.to_string().contains("rasters or lineage"))
    );
    let mut moved = review.clone();
    moved["navigation"]["links"][0]["destination"]["coordinates"][1] = json!(60);
    fs::write(&submission, serde_json::to_vec(&moved)?)?;
    assert!(
        record_edition(work, &submission)
            .is_err_and(|error| error.to_string().contains("link destinations"))
    );
    fs::write(&submission, serde_json::to_vec(&review)?)?;
    record_edition(work, &submission)?;
    check_edition(work, &docx, &pdf)?;

    let package = fs::OpenOptions::new().write(true).open(&docx)?;
    let previous = package.metadata()?.modified()?;
    package.set_modified(previous + Duration::from_secs(5))?;
    check_delivery_document(work, &docx)?;
    assert!(matches!(
        check_edition(work, &docx, &pdf),
        Err(PipelineError::Stale(_))
    ));
    Ok(())
}

#[test]
fn edition_proof_authored_navigation_requires_local_contents_link() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let chapter = Chapter {
        id: "chapter".into(),
        index: 1,
        title: "First letter".into(),
        provenance: Some(revayat_core::ChapterProvenance {
            source_sha256: revayat_core::sha256_bytes(b"source chapter"),
            authored_navigation_title: true,
            ..Default::default()
        }),
        blocks: vec![revayat_core::Block::Paragraph {
            page_break_before: None,
            id: "body".into(),
            runs: vec![revayat_core::TextRun {
                text: "A letter arrived.".into(),
                ..Default::default()
            }],
            style: None,
            align: None,
            rtl: false,
        }],
    };
    let (evidence, mut stage, _) = prepared_render_review_with_chapter(work, &[""], chapter)?;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    stage.stage = TranslationStage::FinalReviewDelivery;
    pages::record_stage(work, stage.stage, &write_stage(work, &stage)?, 0)?;
    let docx = evidence.document.path;
    let pdf = work.join("reader.pdf");
    let out = work.join("reader");
    for action in ["", "/A << /S /URI /URI (https://example.org/reference) >>"] {
        edition_pdf_fixture(&pdf, None, action)?;
        assert!(
            prepare_edition(work, &docx, &pdf, &out, 72.0)
                .is_err_and(|error| error.to_string().contains("table of contents annotations"))
        );
        assert!(!out.exists());
    }
    pdf_fixture(&pdf, None, 32)?;
    let review = approved_claims(serde_json::to_value(
        prepare_edition(work, &docx, &pdf, &out, 72.0)?.review,
    )?);
    let submission = work.join("edition-submission.json");
    fs::write(&submission, serde_json::to_vec(&review)?)?;
    record_edition(work, &submission)?;
    check_edition(work, &docx, &pdf)?;
    Ok(())
}
