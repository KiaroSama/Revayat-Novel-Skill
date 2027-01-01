use super::*;
use revayat_core::{AssetRecord, Footnote, TableCell, TableRow, sha256_bytes};
use revayat_persian::glossary::{load, make_entry};

fn mention(id: &str) -> Block {
    Block::Paragraph {
        page_break_before: None,
        id: id.into(),
        runs: vec![TextRun {
            text: "Ali.".into(),
            ..Default::default()
        }],
        style: None,
        align: None,
        rtl: false,
    }
}

fn proposed() -> Glossary {
    Glossary {
        entries: vec![make_entry(1, "Ali", "person", 0, [])],
        ..Default::default()
    }
}

fn count(work: &Workspace, dir: &str, glossary: &str) -> TestResult {
    let args = ["glossary", "count", dir, "--glossary", glossary];
    let output = work.run(&args)?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[test]
fn glossary_count_case() -> TestResult {
    let work = Workspace::new(1, SourceFormat::Text)?;
    let path = work.path("work/book.json");
    let mut book = load_book(&path)?;
    book.chapters[0].blocks = vec![
        Block::Paragraph {
            page_break_before: None,
            id: "b1".into(),
            runs: vec![TextRun {
                text: "Ali.".into(),
                footnote_ref: Some("fn0001".into()),
                ..Default::default()
            }],
            style: None,
            align: None,
            rtl: false,
        },
        Block::Image {
            id: "figure".into(),
            asset_id: "asset".into(),
            width_emu: 200,
            height_emu: 100,
            caption: vec![TextRun {
                text: "Ali.".into(),
                ..Default::default()
            }],
        },
        Block::Table {
            id: "table".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    blocks: vec![mention("cell")],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        },
    ];
    book.footnotes.push(Footnote {
        id: "fn0001".into(),
        number: 1,
        origin_chapter: Some("ch1".into()),
        anchor_block: Some("b1".into()),
        blocks: vec![mention("note")],
        ..Default::default()
    });
    book.assets.push(AssetRecord {
        id: "asset".into(),
        media_type: "image/png".into(),
        sha256: sha256_bytes(b"synthetic"),
        width_px: 2,
        height_px: 1,
        rel_path: "figure.png".into(),
        original_bytes_preserved: true,
    });
    save_book(path, &book)?;
    work.write("bound.json", &proposed())?;
    work.write("terms.json", &proposed())?;
    let plan: WorksheetManifest = work.ok(&[
        "chunk",
        "build",
        "work",
        "--out",
        "assigned",
        "--glossary",
        "bound.json",
        "--json",
    ])?;
    let bound = fs::read(work.path("bound.json"))?;
    work.refuses(
        &["glossary", "count", "work", "--glossary", "bound.json"],
        "bound worksheet glossary",
    )?;
    assert!(fs::read(work.path("bound.json"))? == bound);
    count(&work, "work", "terms.json")?;
    assert_eq!(load(&work.path("terms.json"))?.entries[0].frequency, 4);
    for mut sheet in plan.sheets {
        for unit in &mut sheet.units {
            unit.text = if unit.id == "b1" {
                "علی آمد.[[fn:fn0001]]"
            } else {
                "علی آمد."
            }
            .into();
        }
        fs::write(
            work.path("assigned").join(sheet.reply_filename()),
            sheet.to_markdown(),
        )?;
    }
    let _: Value = work.ok(&["merge", "work", "--json"])?;
    let counted = fs::read(work.path("terms.json"))?;
    count(&work, "work", "terms.json")?;
    assert!(fs::read(work.path("terms.json"))? == counted);
    Ok(())
}

#[test]
fn glossary_count_control() -> TestResult {
    let work = Workspace::new(1, SourceFormat::Text)?;
    work.translated("علی نامه آورد.")?;
    work.write("terms.json", &proposed())?;
    let counted = fs::read(work.path("terms.json"))?;
    fs::rename(work.path("work/chunks"), work.path("held-chunks"))?;
    work.refuses(
        &["glossary", "count", "work", "--glossary", "terms.json"],
        "source cannot be verified",
    )?;
    assert!(fs::read(work.path("terms.json"))? == counted);

    fs::write(work.path("original.txt"), "Ali carried a letter.")?;
    let _: Value = work.ok(&["extract", "original.txt", "--out", "fresh", "--json"])?;
    count(&work, "fresh", "terms.json")?;
    assert_eq!(load(&work.path("terms.json"))?.entries[0].frequency, 1);
    Ok(())
}
