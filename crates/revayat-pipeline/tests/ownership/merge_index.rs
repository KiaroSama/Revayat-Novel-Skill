use super::*;

fn merge_fixture(
    max_chars: usize,
    with_notes: bool,
    duplicate: bool,
) -> Result<(BookDocument, usize), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let path = work.join("book.json");
    let mut source = book();
    for index in 1..=2 {
        source.chapters.push(Chapter {
            id: format!("ch{index}"),
            index,
            blocks: vec![paragraph(
                &format!("b{index}"),
                vec![run(&"The letter arrived. ".repeat(12))],
            )],
            ..Default::default()
        });
    }
    save_book(&path, &source)?;
    let chunks = work.join("chunks");
    let manifest = chunk::build_worksheets(
        &source,
        &chunks,
        ChunkBudget {
            max_chars,
            max_tokens: 3000,
        },
    )?;
    for sheet in &manifest.sheets {
        let mut reply = sheet.clone();
        let mut extra = Vec::new();
        for unit in &mut reply.units {
            unit.text = "نامه رسید.".into();
            if with_notes && unit.id.starts_with('b') {
                let id = format!("tr-{}", unit.id);
                unit.text.push_str(&format!("[[fn:{id}]]"));
                let note = WorksheetUnit {
                    id,
                    kind: revayat_core::PublishedKind::Footnote,
                    text: "یادداشت مترجم".into(),
                };
                extra.push(note.clone());
                if duplicate {
                    extra.push(note);
                }
            }
        }
        reply.units.extend(extra);
        fs::write(chunks.join(reply.reply_filename()), reply.to_markdown())?;
    }
    let outcome = merge::merge_work_dir(work);
    if duplicate {
        assert!(matches!(outcome, Err(PipelineError::Duplicate(_))));
        assert_eq!(load_book(path)?, source);
        return Ok((source, manifest.sheets.len()));
    }
    outcome?;
    Ok((load_book(path)?, manifest.sheets.len()))
}

#[test]
fn merge_index_case() -> TestResult {
    for with_notes in [false, true] {
        let (large, one) = merge_fixture(6000, with_notes, false)?;
        let (small, several) = merge_fixture(545, with_notes, false)?;
        assert_eq!(one, 1);
        assert!(several > 1);
        assert_eq!(large.to_json()?, small.to_json()?);
        assert_eq!(large.footnotes.len(), if with_notes { 2 } else { 0 });
    }
    Ok(())
}

#[test]
fn merge_index_control() -> TestResult {
    merge_fixture(545, true, true)?;
    Ok(())
}
