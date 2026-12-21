use std::fmt::Write as _;

use revayat_core::{
    PublishedKind, RunState, StageStatus, TranslationStage, published_digest, sha256_file,
};
use revayat_pipeline::{
    pages::PageRenderEvidence,
    stages::{EvidenceFile, RenderEvidence, StageEvidence},
};

use super::*;

const IDENTIFIER: &str = "12345";
const FIRST_TRANSLATION: &str = "گربه روی زمین نشست.";
const FINAL_TRANSLATION: &str = "گربه نشست.";
const FIGURE: [usize; 4] = [90, 294, 116, 86];
const DELIVERY: &[&str] = &[
    "doc-qa",
    "check",
    "delivery.docx",
    "--work",
    "work",
    "--json",
];

fn require_equipped() {
    assert_eq!(std::env::var("REVAYAT_EQUIPPED").as_deref(), Ok("1"));
}

fn fixture_scan(path: &Path) -> TestResult {
    const WIDTH: usize = 600;
    const HEIGHT: usize = 800;
    const SCALE: usize = 7;
    let mut pixels = vec![255_u8; WIDTH * HEIGHT];
    let glyph = |letter| match letter {
        b'A' => [14, 17, 17, 31, 17, 17, 17],
        b'C' => [14, 17, 16, 16, 16, 17, 14],
        b'S' => [15, 16, 16, 14, 1, 1, 30],
        b'T' => [31, 4, 4, 4, 4, 4, 4],
        b'1' => [4, 12, 4, 4, 4, 4, 14],
        b'2' => [14, 17, 1, 2, 4, 8, 31],
        b'3' => [30, 1, 1, 14, 1, 1, 30],
        b'4' => [2, 6, 10, 18, 31, 2, 2],
        b'5' => [31, 16, 16, 30, 1, 1, 30],
        b'.' => [0, 0, 0, 0, 0, 6, 6],
        b' ' => [0; 7],
        _ => unreachable!("unsupported fixture glyph"),
    };
    for (top, text) in [(105, "A CAT SAT."), (185, IDENTIFIER)] {
        for (letter, byte) in text.bytes().enumerate() {
            for (row, bits) in glyph(byte).into_iter().enumerate() {
                for column in (0..5).filter(|column| bits & (16 >> column) != 0) {
                    let left = 75 + (letter * 6 + column) * SCALE;
                    for y in top + row * SCALE..top + (row + 1) * SCALE {
                        pixels[y * WIDTH + left..y * WIDTH + left + SCALE].fill(0);
                    }
                }
            }
        }
    }
    let [x, y, width, height] = FIGURE;
    for row in y..y + height {
        pixels[row * WIDTH + x..row * WIDTH + x + width].fill(80);
    }

    let mut image = String::with_capacity(pixels.len() * 2 + 1);
    for pixel in pixels {
        write!(image, "{pixel:02X}")?;
    }
    image.push('>');
    let drawn = "q 432 0 0 576 0 0 cm /Scan Do Q";
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (index, object) in [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 432 576] /Resources << /XObject << /Scan 4 0 R >> >> /Contents 5 0 R >>".to_owned(),
        format!("<< /Type /XObject /Subtype /Image /Width {WIDTH} /Height {HEIGHT} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length {} >>\nstream\n{image}\nendstream", image.len()),
        format!("<< /Length {} >>\nstream\n{drawn}\nendstream", drawn.len()),
    ].into_iter().enumerate() {
        offsets.push(pdf.len());
        writeln!(pdf, "{} 0 obj\n{object}\nendobj", index + 1)?;
    }
    let xref = pdf.len();
    pdf.push_str("xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ")?;
    }
    writeln!(
        pdf,
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )?;
    fs::write(path, pdf)?;
    Ok(())
}

fn review_intake(w: &Workspace) -> TestResult {
    fixture_scan(&w.path("scan.pdf"))?;
    let source = sha256_file(w.path("scan.pdf"))?;
    let summary = revayat_ingest::inspect_pdf(&w.path("scan.pdf"))?;
    assert_eq!(summary.scanned_pages, [1]);
    let report: Value = w.ok(&[
        "ocr-sidecar",
        "scan.pdf",
        "--lang",
        "eng",
        "--out",
        "ocr",
        "--json",
    ])?;
    assert_eq!(report["pages"], 1);
    let sidecar_path = w.path("ocr/ocr_sidecar.json");
    let sidecar: Value = serde_json::from_slice(&fs::read(&sidecar_path)?)?;
    let page: revayat_ingest::OcrPage = serde_json::from_value(sidecar["pages"][0].clone())?;
    assert_eq!(page.page_number, 1);
    assert_eq!([page.width_px, page.height_px], [600, 800]);
    assert!(
        page.tokens
            .iter()
            .any(|token| token.text.eq_ignore_ascii_case("cat")),
        "{:?}",
        page.tokens
    );
    assert_eq!(sidecar["source_sha256"], source);
    assert_eq!(sidecar["layout"][0]["raster_basis"], "native_pdf_image");
    w.write(
        "ocr-review.json",
        &json!({
            "source_sha256": source,
            "ocr_sidecar_sha256": sha256_file(&sidecar_path)?,
            "pages": [{"page_number": 1, "content": {"role": "mixed", "items": [
                {"paragraph": "A CAT SAT."},
                {"paragraph": IDENTIFIER},
                {"figure": FIGURE}
            ]}}]
        }),
    )?;
    let extracted: Value = w.ok(&[
        "extract",
        "scan.pdf",
        "--source-lang",
        "en",
        "--ocr-sidecar",
        "ocr/ocr_sidecar.json",
        "--ocr-review",
        "ocr-review.json",
        "--out",
        "work",
        "--json",
    ])?;
    assert_eq!(extracted["source_format"], "pdf");
    assert_eq!(sha256_file(w.path("work/source.pdf"))?, source);
    let book = load_book(w.path("work/book.json"))?;
    assert_eq!(book.assets.len(), 1);
    assert!(!book.assets[0].original_bytes_preserved);
    assert_eq!(
        [book.assets[0].width_px, book.assets[0].height_px],
        [116, 86]
    );
    Ok(())
}

fn record_editors(w: &Workspace, edits: &Value, expected_fluency: EditorialStatus) -> TestResult {
    w.write("meaning-claims.json", &w.claims("meaning")?)?;
    w.write("findings.json", &json!([]))?;
    assert_eq!(
        w.ok::<EditorialStatus>(&[
            "meaning",
            "record",
            "work",
            "--claims",
            "meaning-claims.json",
            "--findings",
            "findings.json",
        ])?,
        EditorialStatus::Accepted
    );
    w.write("fluency-claims.json", &w.claims("fluency")?)?;
    w.write("edits.json", edits)?;
    assert_eq!(
        w.ok::<EditorialStatus>(&[
            "fluency",
            "record",
            "work",
            "--claims",
            "fluency-claims.json",
            "--edits",
            "edits.json",
        ])?,
        expected_fluency
    );
    Ok(())
}

fn translate_and_accept_page(w: &Workspace) -> TestResult<PageRenderEvidence> {
    let plan: PagePlan = w.ok(&["pages", "build", "work"])?;
    let [job] = plan.jobs.as_slice() else {
        return Err("expected exactly one scan job".into());
    };
    assert_eq!(job.page, 1);
    assert!(job.source_pdf.as_ref().is_some_and(|source| source.scanned));
    assert_eq!(
        job.ocr_review_sha256.as_deref(),
        Some(sha256_file(w.path("ocr-review.json"))?.as_str())
    );
    let mut prose_id = None;
    for sheet in std::iter::once(&job.sheet).chain(&job.additional_sheets) {
        let mut reply = sheet.clone();
        for unit in &mut reply.units {
            unit.text = match unit.kind {
                PublishedKind::Title => "داستان گربه".into(),
                PublishedKind::ChapterTitle => "فصل اول".into(),
                PublishedKind::Paragraph if unit.text == IDENTIFIER => IDENTIFIER.into(),
                PublishedKind::Paragraph if unit.text == "A CAT SAT." => {
                    assert!(prose_id.replace(unit.id.clone()).is_none());
                    FIRST_TRANSLATION.into()
                }
                _ => return Err(format!("unexpected source unit {}", unit.id).into()),
            };
        }
        fs::write(
            w.path("work/pages").join(reply.reply_filename()),
            reply.to_markdown(),
        )?;
    }
    let prose_id = prose_id.ok_or("missing adopted scan prose in the worksheet")?;
    success(w, &["pages", "merge", "work", "1"])?;
    record_editors(
        w,
        &json!([{"id": prose_id, "text": FINAL_TRANSLATION}]),
        EditorialStatus::ChangesRequested,
    )?;
    let applied: Value = w.ok(&["fluency", "apply", "work"])?;
    assert_eq!(applied["applied"], json!([prose_id]));
    assert_eq!(
        w.ok::<EditorialStatus>(&["meaning", "status", "work"])?,
        EditorialStatus::Stale
    );
    record_editors(w, &json!([]), EditorialStatus::Accepted)?;

    let preview: Value = w.ok(&["pages", "preview", "work", "1"])?;
    let rendered: PageRenderEvidence = w.ok(&["pages", "render", "work", "1"])?;
    assert_eq!(preview["sha256"], rendered.preview_sha256);
    assert_eq!(rendered.target_pngs.len(), 1);
    assert!(rendered.findings.is_empty());
    w.write(
        "page-review.json",
        &VisualReview {
            preview_sha256: rendered.preview_sha256.clone(),
            visual_sha256: Some(rendered.visual_sha256.clone()),
            layout_matches: true,
            text_readable: true,
            direction_correct: true,
            images_preserved: true,
            notes_preserved: true,
        },
    )?;
    assert_eq!(
        w.ok::<Value>(&[
            "pages",
            "review",
            "work",
            "1",
            "--verdict",
            "page-review.json"
        ])?,
        "qa_passed"
    );
    assert_eq!(
        w.ok::<Value>(&["pages", "accept", "work", "1"])?,
        "accepted"
    );
    Ok(rendered)
}

fn reviewed_delivery(w: &Workspace) -> TestResult<(PathBuf, PathBuf)> {
    review_intake(w)?;
    let preview = translate_and_accept_page(w)?;
    let book = load_book(w.path("work/book.json"))?;
    let units = revayat_core::published_units(&book);
    assert!(units.iter().any(|unit| unit.text == IDENTIFIER));
    assert!(units.iter().any(|unit| unit.text == FINAL_TRANSLATION));
    let revision = published_digest(&book)?;
    let build: Value = w.ok(&["build", "work", "--out", "delivery.docx", "--json"])?;
    assert_eq!(build["images"], 1);
    let rendered: Value = w.ok(&["render-qa", "delivery.docx", "--out", "rendered", "--json"])?;
    let evidence_path = w.path("rendered/render-evidence.json");
    assert!(rendered.get("font_review").is_none());
    let render: RenderEvidence = serde_json::from_slice(&fs::read(&evidence_path)?)?;
    let document = EvidenceFile::capture(&w.path("delivery.docx"))?;
    assert_eq!(render.document, document);
    assert_eq!(build["sha256"], document.sha256);
    let [page] = render.pages.as_slice() else {
        return Err("expected one rendered delivery page".into());
    };
    assert_eq!(page.number, 1);
    let raster = render
        .pdf
        .path
        .parent()
        .ok_or("missing render directory")?
        .join(&page.path);
    assert_eq!(sha256_file(&raster)?, page.sha256);
    let rendering = EvidenceFile::capture(&evidence_path)?;
    for stage in TranslationStage::ALL {
        let visual = matches!(
            stage,
            TranslationStage::RecheckAndRepair | TranslationStage::FinalReviewDelivery
        );
        let evidence = StageEvidence {
            stage,
            revision: revision.clone(),
            document: (stage == TranslationStage::TypesettingLayout || visual)
                .then(|| document.clone()),
            rendering: visual.then(|| rendering.clone()),
            reviewed_pages: if visual {
                vec![page.sha256.clone()]
            } else {
                vec![]
            },
        };
        let path = format!("stage-{stage:?}.json");
        w.write(&path, &evidence)?;
        if visual {
            let review: Value = w.ok(&[
                "doc-qa",
                "review",
                "delivery.docx",
                "--work",
                "work",
                "--evidence",
                &path,
                "--json",
            ])?;
            assert_eq!(review["findings"], json!([]));
        } else {
            success(w, &["pages", "record-stage", "work", &path])?;
        }
    }
    let state = RunState::load(w.path("work"))?;
    assert_eq!(state.stages.len(), 6);
    assert!(
        state
            .stages
            .values()
            .all(|record| record.status == StageStatus::Verified && record.revision == revision)
    );
    let book_qa: Value = w.ok(&["qa", "check", "work", "--json"])?;
    assert_eq!(book_qa["signoff"]["state"], "approved");
    let delivery: Value = w.ok(DELIVERY)?;
    assert_eq!(delivery["findings"], json!([]));
    Ok((raster, preview.source_png))
}

fn change_word(w: &Workspace) -> TestResult {
    let mut book = load_book(w.path("work/book.json"))?;
    let mut edited = 0;
    for block in book
        .chapters
        .iter_mut()
        .flat_map(|chapter| &mut chapter.blocks)
    {
        if let Block::Paragraph { runs, .. } = block {
            for run in runs {
                if run.text == FINAL_TRANSLATION {
                    run.text = "روباه نشست.".into();
                    edited += 1;
                }
            }
        }
    }
    assert_eq!(edited, 1);
    fs::create_dir_all(w.path("changed/assets"))?;
    for asset in &book.assets {
        fs::copy(
            w.path("work/assets").join(&asset.rel_path),
            w.path("changed/assets").join(&asset.rel_path),
        )?;
    }
    save_book(w.path("changed/book.json"), &book)?;
    success(w, &["build", "changed", "--out", "changed.docx"])?;
    success(w, &["qa", "docx", "changed.docx"])?;
    fs::copy(w.path("changed.docx"), w.path("delivery.docx"))?;
    Ok(())
}

#[test]
#[ignore = "requires equipped Linux with Tesseract and LibreOffice"]
fn qa_gate_chain_case() -> TestResult {
    require_equipped();
    for (change_raster, expected) in [(true, "RecheckAndRepair"), (false, "TypesettingLayout")] {
        let w = sandbox()?;
        let (raster, source) = reviewed_delivery(&w)?;
        let original_book = fs::read(w.path("work/book.json"))?;
        let original_docx = sha256_file(w.path("delivery.docx"))?;
        let original_raster = sha256_file(&raster)?;
        if change_raster {
            fs::copy(source, &raster)?;
        } else {
            change_word(&w)?;
        }
        assert_eq!(
            sha256_file(w.path("delivery.docx"))? == original_docx,
            change_raster
        );
        assert_eq!(sha256_file(&raster)? != original_raster, change_raster);
        let refusal = w.run(DELIVERY)?;
        assert_eq!(refusal.status.code(), Some(1), "{refusal:?}");
        assert!(refusal.stdout.is_empty());
        assert!(String::from_utf8(refusal.stderr)?.contains(&format!("Rejected({expected})")));
        assert_eq!(fs::read(w.path("work/book.json"))?, original_book);
    }
    println!("qa_gate_chain_case reached final assertions");
    Ok(())
}

#[test]
#[ignore = "requires equipped Linux with Tesseract and LibreOffice"]
fn qa_gate_chain_control() -> TestResult {
    require_equipped();
    let w = sandbox()?;
    let (raster, source) = reviewed_delivery(&w)?;
    assert!(raster.is_file() && source.is_file());
    let book = load_book(w.path("work/book.json"))?;
    let reread = revayat_ooxml::read_docx(&w.path("delivery.docx"), &w.path("reopened-assets"))?;
    for text in [IDENTIFIER, FINAL_TRANSLATION] {
        assert!(
            revayat_core::published_units(&reread)
                .iter()
                .any(|unit| unit.text == text)
        );
    }
    assert_eq!(reread.assets[0].sha256, book.assets[0].sha256);
    assert_eq!(w.ok::<Value>(DELIVERY)?["findings"], json!([]));
    println!("qa_gate_chain_control reached final assertions");
    Ok(())
}
