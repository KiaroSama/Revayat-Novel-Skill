use super::*;
use revayat_core::{
    AssetRecord, ChapterProvenance, DocumentSection, Footnote, Furniture, PageProvenance,
};

fn mixed_pages() -> BookDocument {
    let mut book = source();
    let hash = book.source_sha256.clone();
    let provenance = |numbers: &[u32]| ChapterProvenance {
        source_sha256: hash.clone(),
        pages: numbers
            .iter()
            .map(|number| PageProvenance {
                geometry: None,
                page_number: *number,
                source_sha256: hash.clone(),
            })
            .collect(),
        ..Default::default()
    };
    book.chapters[0].provenance = Some(provenance(&[2, 4]));
    book.chapters[1].provenance = Some(provenance(&[2]));
    book.chapters[0]
        .blocks
        .push(Block::PageBreak { id: "break".into() });
    book.chapters[0].blocks.push(Block::Paragraph {
        page_break_before: None,
        id: "later-paragraph".into(),
        runs: vec![TextRun {
            text: "Another original paragraph.".into(),
            footnote_ref: Some("fn0001".into()),
            ..Default::default()
        }],
        style: None,
        align: None,
        rtl: false,
    });
    book.chapters[1].blocks.push(Block::Image {
        id: "figure".into(),
        asset_id: "plate".into(),
        width_emu: 500,
        height_emu: 250,
        caption: vec![TextRun {
            text: "A caption.".into(),
            ..Default::default()
        }],
    });
    book.assets.push(AssetRecord {
        id: "plate".into(),
        media_type: "image/png".into(),
        sha256: sha256_bytes(b"synthetic"),
        width_px: 2,
        height_px: 1,
        rel_path: "plate.png".into(),
        original_bytes_preserved: true,
    });
    book.footnotes.push(Footnote {
        id: "fn0001".into(),
        number: 1,
        origin_chapter: Some("ch1".into()),
        anchor_block: Some("later-paragraph".into()),
        blocks: vec![Block::Paragraph {
            page_break_before: None,
            id: "note-body".into(),
            runs: vec![TextRun {
                text: "An author note.".into(),
                ..Default::default()
            }],
            style: None,
            align: None,
            rtl: false,
        }],
        ..Default::default()
    });
    book.sections.push(DocumentSection {
        end: 5,
        furniture: Furniture {
            header: Some("Letters and notes.".into()),
            ..Default::default()
        },
        ..Default::default()
    });
    book
}

#[test]
fn page_allocation_case() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    save_book(work.join("book.json"), &mixed_pages())?;
    let plan = pages::build(work, ChunkBudget::default())?;
    let identities = plan
        .jobs
        .iter()
        .map(|job| (job.page, &job.source, &job.sheet.request))
        .collect::<Vec<_>>();
    assert_eq!(
        identities
            .iter()
            .map(|(number, digest, request)| (*number, digest.as_str(), request.as_str()))
            .collect::<Vec<_>>(),
        [
            (
                2,
                "3525db2f7ba6a4fbbc4fefc470c383835273aad18af06efb5c954c5034b6459a",
                "sheet1:4c3b721c1c5bec19f34b38a50b4b51be4d952f83ca1208f6889dfe373c07604f"
            ),
            (
                4,
                "2c69441c88d6583924300ad24e22249e08a9c29bd5d3c48b57ffe40daf8f8595",
                "sheet1:fac408ec552b31f9294c8129be29e7bb57bbec2e8c5a4ec8ceff39da8c31ebc9"
            ),
        ]
    );
    assert_eq!(
        plan.jobs.iter().map(|job| job.page).collect::<Vec<_>>(),
        [2, 4]
    );
    assert!(
        plan.jobs[0]
            .sheet
            .units
            .iter()
            .any(|unit| unit.id == "title")
    );
    assert!(
        plan.jobs[1]
            .sheet
            .units
            .iter()
            .any(|unit| unit.id == "note-body")
    );
    assert!(
        !plan.jobs[1]
            .sheet
            .units
            .iter()
            .any(|unit| unit.id == "title")
    );
    assert_eq!(pages::build(work, ChunkBudget::default())?, plan);
    Ok(())
}

#[test]
fn page_allocation_control() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let mut damaged = mixed_pages();
    damaged.chapters[0].blocks[1] = Block::SceneBreak {
        id: "not-a-page-break".into(),
    };
    save_book(work.join("book.json"), &damaged)?;
    let result = pages::build(work, ChunkBudget::default());
    assert!(result.is_err_and(|error| error.to_string().contains("no block-to-page boundaries")));
    assert!(!work.join("pages/manifest.json").exists());
    Ok(())
}
