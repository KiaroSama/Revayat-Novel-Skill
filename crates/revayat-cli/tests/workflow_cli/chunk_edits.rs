use super::*;

fn translated(dir: &str) -> TestResult<(Workspace, WorksheetManifest)> {
    let workspace = Workspace::new(2, SourceFormat::Text)?;
    let path = workspace.path("work/book.json");
    let mut book = load_book(&path)?;
    for chapter in &mut book.chapters {
        let Block::Paragraph { runs, .. } = &mut chapter.blocks[0] else {
            return Err("test requires a paragraph".into());
        };
        runs[0].text = "An original letter arrived. ".repeat(120);
    }
    save_book(path, &book)?;
    let plan: WorksheetManifest =
        workspace.ok(&["chunk", "build", "work", "--out", dir, "--json"])?;
    assert!(plan.sheets.len() >= 2);
    workspace.answers(dir, &plan.sheets, "علي نامه‌ای آورد.")?;
    correct_reply(&workspace, dir, &plan, "b2", "**نورا پنجره را باز کرد.**")?;
    let _: Value = workspace.ok(&["merge", "work", "--json"])?;
    let _: Value = workspace.ok(&["falint", "fix", "work", "--json"])?;
    Ok((workspace, plan))
}

fn correct_reply(
    work: &Workspace,
    dir: &str,
    plan: &WorksheetManifest,
    id: &str,
    text: &str,
) -> TestResult {
    let sheet = plan
        .sheets
        .iter()
        .find(|sheet| sheet.units.iter().any(|unit| unit.id == id))
        .ok_or("missing assigned unit")?;
    let path = work.path(dir).join(sheet.reply_filename());
    let mut reply = Worksheet::from_markdown(&fs::read_to_string(&path)?)?;
    let unit = reply
        .units
        .iter_mut()
        .find(|unit| unit.id == id)
        .ok_or("missing reply unit")?;
    unit.text = text.into();
    fs::write(path, reply.to_markdown())?;
    Ok(())
}

#[test]
fn chunk_edits_case() -> TestResult {
    for dir in ["work/chunks", "assigned"] {
        let (work, plan) = translated(dir)?;
        let status: ChunkStatus = work.ok(&["chunk", "status", "work", "--json"])?;
        assert_eq!(status.merged, plan.sheets.len());
        correct_reply(&work, dir, &plan, "b2", "**نورا در را باز کرد.**")?;
        let _: Value = work.ok(&["merge", "work", "--json"])?;
        let book = load_book(work.path("work/book.json"))?;
        assert_eq!(
            book.chapters[0].blocks[0].runs()[0].text,
            "علی نامه‌ای آورد."
        );
        assert_eq!(
            book.chapters[1].blocks[0].runs()[0].text,
            "نورا در را باز کرد."
        );
    }
    Ok(())
}

#[test]
fn chunk_edits_control() -> TestResult {
    let (work, plan) = translated("work/chunks")?;
    let path = work.path("work/book.json");
    let before = fs::read(&path)?;
    correct_reply(
        &work,
        "work/chunks",
        &plan,
        "b1",
        "**علی نامه را باز کرد.**",
    )?;
    work.refuses(&["merge", "work", "--json"], "authorized editorial edit")?;
    assert!(fs::read(&path)? == before);
    let mut external = load_book(&path)?;
    external.chapters[0].title = "External chapter title".into();
    save_book(&path, &external)?;
    work.refuses(&["chunk", "status", "work", "--json"], "stale artifact")?;
    assert_eq!(load_book(&path)?, external);
    Ok(())
}
