use super::*;
use revayat_core::{TableCell, TableRow, load_book};
use revayat_pipeline::PipelineError;

fn mixed_book() -> BookDocument {
    let mut book = source();
    book.chapters[0].blocks.push(Block::Heading {
        page_break_before: None,
        id: "late-heading".into(),
        level: 2,
        runs: vec![TextRun {
            text: "Chapter heading".into(),
            ..Default::default()
        }],
    });
    let Block::Paragraph { runs, .. } = &book.chapters[1].blocks[0] else {
        return book;
    };
    let cell = Block::Paragraph {
        page_break_before: None,
        id: "nested-cell".into(),
        runs: runs.clone(),
        style: None,
        align: None,
        rtl: false,
    };
    book.chapters[1].blocks.push(Block::Table {
        id: "table".into(),
        rows: vec![TableRow {
            cells: vec![TableCell {
                blocks: vec![cell],
                ..Default::default()
            }],
            ..Default::default()
        }],
    });
    book
}

#[test]
fn qa_index_case() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = dir.path();
    let path = work.join("book.json");
    let mut book = mixed_book();
    save_book(&path, &book)?;
    chunk::build_worksheets(&book, &work.join("chunks"), chunk::ChunkBudget::default())?;
    let before = editorial::meaning::sheets(work)?;
    assert_eq!(before, editorial::meaning::sheets(work)?);
    let manifest = fs::read(work.join("meaning/manifest.json"))?;
    book.chapters[0].blocks.pop();
    book.chapters[1].blocks.pop();
    save_book(&path, &book)?;
    let report = qa::qa_work_dir(work)?;
    let missing: Vec<_> = report
        .report
        .findings
        .iter()
        .filter(|finding| finding.code == "missing-unit")
        .map(|finding| finding.unit.as_str())
        .collect();
    assert_eq!(missing, ["late-heading", "nested-cell"]);
    assert!(editorial::meaning::sheets(work).is_err_and(|error| {
        error
            .to_string()
            .contains("a source unit is missing from the book")
    }));
    assert_eq!(fs::read(work.join("meaning/manifest.json"))?, manifest);
    Ok(())
}

#[test]
fn qa_index_control() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = dir.path();
    let path = work.join("book.json");
    let book = mixed_book();
    save_book(&path, &book)?;
    chunk::build_worksheets(&book, &work.join("chunks"), chunk::ChunkBudget::default())?;
    assert!(
        qa::qa_work_dir(work)?
            .report
            .findings
            .iter()
            .all(|finding| finding.code != "missing-unit")
    );
    let mut duplicate = load_book(&path)?;
    let Block::Paragraph { id, .. } = &mut duplicate.chapters[0].blocks[0] else {
        return Err("expected paragraph".into());
    };
    *id = "title".into();
    save_book(&path, &duplicate)?;
    assert!(matches!(qa::qa_work_dir(work), Err(PipelineError::Duplicate(id)) if id == "title"));
    Ok(())
}
