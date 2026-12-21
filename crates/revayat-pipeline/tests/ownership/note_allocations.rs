use super::*;
use revayat_pipeline::pages;

fn source() -> BookDocument {
    let mut book = book();
    for index in 1..=2 {
        book.chapters.push(Chapter {
            id: format!("ch{index}"),
            index,
            title: "Letter".into(),
            blocks: vec![paragraph(
                &format!("b{index}"),
                vec![run("The original letter arrived.")],
            )],
            ..Default::default()
        });
    }
    book
}

fn reply(dir: &Path, sheet: &Worksheet, local: &str) -> TestResult {
    let mut reply = sheet.clone();
    for unit in &mut reply.units {
        unit.text = if unit.id.starts_with('b') {
            format!("نامه رسید.[[fn:{local}]]")
        } else {
            "فصل".into()
        };
    }
    reply.units.push(WorksheetUnit {
        id: local.into(),
        kind: revayat_core::PublishedKind::Footnote,
        text: "یادداشت مترجم".into(),
    });
    fs::write(dir.join(reply.reply_filename()), reply.to_markdown())?;
    Ok(())
}

#[test]
fn note_allocation_case() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let path = work.join("book.json");
    save_book(&path, &source())?;
    let plan = pages::build(work, ChunkBudget::default())?;
    for job in &plan.jobs {
        reply(&work.join("pages"), &job.sheet, "tr-note")?;
        pages::merge(work, job.page)?;
    }
    let before = load_book(&path)?;
    reply(&work.join("pages"), &plan.jobs[0].sheet, "tr-note")?;
    pages::merge(work, 1)?;
    let notes = |book: &BookDocument| {
        book.footnotes
            .iter()
            .map(|note| (note.anchor_block.clone(), note.id.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(notes(&load_book(&path)?), notes(&before));
    let ledger = work.join("pages/note-allocations.json");
    let mut forged: serde_json::Value = serde_json::from_slice(&fs::read(&ledger)?)?;
    let id = &plan.jobs[0].sheet.id;
    let foreign = &plan.jobs[1].sheet.id;
    forged["sheets"][id]["entries"]["tr-note"]["number"] =
        forged["sheets"][foreign]["entries"]["tr-note"]["number"].clone();
    fs::write(&ledger, serde_json::to_vec(&forged)?)?;
    let previous = fs::read(&path)?;
    assert!(matches!(
        pages::merge(work, 1),
        Err(PipelineError::Stale(_))
    ));
    assert!(fs::read(path)? == previous);
    Ok(())
}

#[test]
fn note_allocation_control() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let source = source();
    save_book(work.join("book.json"), &source)?;
    let plan = batch::plan_shards(&source, work, 55)?;
    assert_eq!(plan.shards.len(), 2);
    let mut dirs = Vec::new();
    for shard in &plan.shards {
        let dir = work.join(&shard.work_dir);
        let book = load_book(dir.join("book.json"))?;
        let chunks = dir.join("chunks");
        let manifest = chunk::build_worksheets(&book, &chunks, ChunkBudget::default())?;
        reply(&chunks, &manifest.sheets[0], "tr-old")?;
        merge::merge_work_dir(&dir)?;
        reply(&chunks, &manifest.sheets[0], "tr-replacement")?;
        merge::merge_work_dir(&dir)?;
        assert_eq!(load_book(dir.join("book.json"))?.footnotes[0].number, 2);
        dirs.push(dir);
    }
    batch::merge_shards(work, &dirs)?;
    let book = load_book(work.join("book.json"))?;
    assert_eq!(book.footnotes.len(), 2);
    assert_ne!(book.footnotes[0].id, book.footnotes[1].id);
    assert!(revayat_core::check_note_graph(&book).is_empty());
    Ok(())
}
