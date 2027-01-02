use std::{collections::BTreeMap, error::Error, fs, path::Path};

use revayat_core::{
    AssetRecord, Block, BookDocument, Chapter, Footnote, FootnoteOrigin, SourceFormat, TableCell,
    TableRow, TextRun, load_book, save_book, sha256_bytes, sha256_file,
};
use revayat_pipeline::{
    PipelineError, batch,
    chunk::{self, ChunkBudget, Worksheet, WorksheetUnit},
    editorial::{EditorialStatus, ReviewClaims, fluency, meaning},
    merge, qa,
};

type TestResult = Result<(), Box<dyn Error>>;

#[path = "ownership/editorial.rs"]
mod editorial_contracts;

#[path = "ownership/note_allocations.rs"]
mod note_allocations;

#[path = "ownership/merge_index.rs"]
mod merge_index;

fn paragraph(id: &str, runs: Vec<TextRun>) -> Block {
    Block::Paragraph {
        page_break_before: None,
        id: id.into(),
        runs,
        style: None,
        align: None,
        rtl: false,
    }
}

fn run(text: &str) -> TextRun {
    TextRun {
        text: text.into(),
        ..Default::default()
    }
}

fn book() -> BookDocument {
    BookDocument::new(
        SourceFormat::Text,
        sha256_bytes(b"synthetic book with illustrations"),
        "Letters",
        "en",
    )
}

fn answer(dir: &Path, sheet: &Worksheet) -> TestResult {
    let mut reply = sheet.clone();
    let mut note = false;
    for unit in &mut reply.units {
        unit.text = match unit.id.as_str() {
            "b1" => {
                note = true;
                "نامه رسید.[[fn:fn0001]][[fn:tr-local]]"
            }
            "b2" => {
                note = true;
                "پاسخ رسید.[[fn:tr-local]]"
            }
            _ => "تصویر کتاب و نامه",
        }
        .into();
    }
    if note {
        reply.units.push(WorksheetUnit {
            id: "tr-local".into(),
            kind: revayat_core::PublishedKind::Footnote,
            text: "یادداشت مترجم".into(),
        });
    }
    fs::write(
        dir.join(reply.reply_filename()).with_extension("json"),
        serde_json::to_vec(&reply)?,
    )?;
    Ok(())
}

#[test]
fn shard_merge_rekeys_colliding_notes_in_table_cells_and_checks_assets() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let assets = work.join("assets");
    fs::create_dir(&assets)?;
    let asset = assets.join("plate.png");
    image::RgbImage::from_pixel(2, 2, image::Rgb([90, 40, 230])).save(&asset)?;
    let mut book = book();
    book.assets.push(AssetRecord {
        id: "plate".into(),
        media_type: "image/png".into(),
        sha256: sha256_file(&asset)?,
        width_px: 2,
        height_px: 2,
        rel_path: "plate.png".into(),
        original_bytes_preserved: true,
    });
    book.chapters.push(Chapter {
        id: "one".into(),
        title: "A first letter".into(),
        index: 1,
        blocks: vec![
            paragraph(
                "b1",
                vec![TextRun {
                    footnote_ref: Some("fn0001".into()),
                    ..run("The letter came.")
                }],
            ),
            Block::Image {
                id: "image".into(),
                asset_id: "plate".into(),
                width_emu: 50_000,
                height_emu: 50_000,
                caption: vec![run("The original envelope.")],
            },
        ],
        ..Default::default()
    });
    book.chapters.push(Chapter {
        id: "two".into(),
        title: "The reply".into(),
        index: 2,
        blocks: vec![Block::Table {
            id: "table".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    blocks: vec![paragraph(
                        "b2",
                        vec![run("The reply came a few days later.")],
                    )],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }],
        ..Default::default()
    });
    book.footnotes.push(Footnote {
        id: "fn0001".into(),
        number: 1,
        origin_chapter: Some("one".into()),
        anchor_block: Some("b1".into()),
        blocks: vec![paragraph(
            "original-note",
            vec![run("An original author note.")],
        )],
        ..Default::default()
    });
    let book_path = work.join("book.json");
    save_book(&book_path, &book)?;
    let image_bytes = fs::read(&asset)?;
    fs::write(&asset, b"invalid asset substitution")?;
    assert!(
        batch::plan_shards(&book, work, 100)
            .is_err_and(|error| matches!(error, PipelineError::Stale(_)))
    );
    fs::write(&asset, &image_bytes)?;
    let plan = batch::plan_shards(&book, work, 100)?;
    assert_eq!(plan, batch::plan_shards(&book, work, 100)?);
    assert_eq!(plan.shards.len(), 2);
    let mut dirs = Vec::new();
    for shard in &plan.shards {
        let dir = work.join(&shard.work_dir);
        assert_eq!(fs::read(dir.join("assets/plate.png"))?, image_bytes);
        let chunks = dir.join("chunks");
        let snapshot = load_book(dir.join("book.json"))?;
        let manifest = chunk::build_worksheets(&snapshot, &chunks, ChunkBudget::default())?;
        for sheet in &manifest.sheets {
            answer(&chunks, sheet)?;
        }
        assert_eq!(merge::merge_work_dir(&dir)?.translator_notes, 1);
        dirs.push(dir);
    }
    let report = batch::merge_shards(work, &dirs)?;
    assert_eq!(report.translator_notes, 2);
    let translated = load_book(&book_path)?;
    let notes = translated
        .footnotes
        .iter()
        .filter(|note| note.origin == FootnoteOrigin::Translator)
        .map(|note| (note.id.as_str(), note.anchor_block.as_deref()))
        .collect::<Vec<_>>();
    assert_eq!(notes, [("fn0002", Some("b1")), ("fn0003", Some("b2"))]);
    assert!(revayat_core::check_note_graph(&translated).is_empty());
    assert_eq!(translated.assets, book.assets);
    let out = work.join("batch-plan");
    assert_eq!(
        batch::plan_books(&dirs, &out)?,
        batch::plan_books(&dirs, &out)?
    );
    assert!(batch::plan_books(&dirs[1..], &out).is_err());
    Ok(())
}

#[test]
fn protected_runs_keep_native_style_and_literal_markup_in_nested_cells() -> TestResult {
    let mut book = book();
    let formatted = vec![
        run("See "),
        TextRun {
            bold: true,
            underline: true,
            hyperlink: Some("https://example.com/letter".into()),
            ..run("letter")
        },
        TextRun {
            verbatim: true,
            ..run("Keep  A")
        },
    ];
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "The letter".into(),
        blocks: vec![Block::Table {
            id: "table".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    blocks: vec![paragraph("body", formatted.clone())],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }],
        ..Default::default()
    });
    let before = book.clone();
    let invalid = BTreeMap::from([("body".into(), "**نامه**`Keep  A`".into())]);
    assert!(
        merge::apply_units(&mut book, &invalid)
            .is_err_and(|error| error.to_string().contains("protected run formatting"))
    );
    assert_eq!(book, before);
    let valid = BTreeMap::from([("body".into(), "ببین **نامه**`Keep  A`".into())]);
    merge::apply_units(&mut book, &valid)?;
    let Block::Table { rows, .. } = &book.chapters[0].blocks[0] else {
        return Err("missing book table".into());
    };
    let runs = rows[0].cells[0].blocks[0].runs();
    assert_eq!(runs[1].hyperlink, formatted[1].hyperlink);
    assert!(runs[1].underline && runs[1].bold && runs[2].verbatim);
    assert_eq!(runs[2].text, "Keep  A");
    Ok(())
}

#[test]
fn strict_merge_preserves_literal_emphasis() -> TestResult {
    for (bold, italic, marker) in [(true, false, "**"), (false, true, "*"), (true, true, "***")] {
        let mut book = book();
        book.chapters.push(Chapter {
            id: "chapter".into(),
            title: "Letters".into(),
            index: 1,
            blocks: vec![paragraph(
                "body",
                vec![
                    run("Read "),
                    TextRun {
                        bold,
                        italic,
                        verbatim: true,
                        ..run("Keep  A")
                    },
                    run(" twice."),
                ],
            )],
            ..Default::default()
        });
        let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = temp.path();
        let path = work.join("book.json");
        save_book(&path, &book)?;
        let before = fs::read(&path)?;
        let dir = work.join("chunks");
        let plan = chunk::build_worksheets(&book, &dir, ChunkBudget::default())?;
        let invalid = format!("{marker}Read{marker} `Keep  A` twice.");
        let valid = format!("Read {marker}`Keep  A`{marker} again.");
        for sheet in &plan.sheets {
            let mut reply = sheet.clone();
            if let Some(unit) = reply.units.iter_mut().find(|unit| unit.id == "body") {
                assert_eq!(unit.text, format!("Read {marker}`Keep  A`{marker} twice."));
                unit.text = invalid.clone();
            }
            fs::write(dir.join(reply.reply_filename()), reply.to_markdown())?;
        }
        assert!(merge::merge_work_dir(work).is_err(), "{marker}");
        assert_eq!(fs::read(&path)?, before);
        assert_eq!(chunk::chunk_status(&book, &dir)?.invalid, 1);

        for sheet in &plan.sheets {
            let mut reply = sheet.clone();
            if let Some(unit) = reply.units.iter_mut().find(|unit| unit.id == "body") {
                unit.text = valid.clone();
            }
            fs::write(dir.join(reply.reply_filename()), reply.to_markdown())?;
        }
        merge::merge_work_dir(work)?;
        let result = load_book(&path)?;
        let runs = result.chapters[0].blocks[0].runs();
        assert_eq!(runs[1], book.chapters[0].blocks[0].runs()[1]);
        assert_eq!(runs[2].text, " again.");
    }
    Ok(())
}

#[test]
fn strict_merge_restores_separator_after_literal_or_note() -> TestResult {
    for (protected, marker) in [
        (
            TextRun {
                bold: true,
                verbatim: true,
                ..run("Keep  A")
            },
            "**`Keep  A`**",
        ),
        (
            TextRun {
                footnote_ref: Some("fn0001".into()),
                ..Default::default()
            },
            "[[fn:fn0001]]",
        ),
    ] {
        let mut book = book();
        let following = format!(" {}", "word ".repeat(140));
        book.chapters.push(Chapter {
            id: "chapter".into(),
            title: "Letters".into(),
            index: 1,
            blocks: vec![paragraph(
                "body",
                vec![run("Read "), protected.clone(), run(&following)],
            )],
            ..Default::default()
        });
        if protected.footnote_ref.is_some() {
            book.footnotes.push(Footnote {
                id: "fn0001".into(),
                number: 1,
                origin_chapter: Some("chapter".into()),
                anchor_block: Some("body".into()),
                blocks: vec![paragraph("note", vec![run("Source note.")])],
                ..Default::default()
            });
        }
        let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = temp.path();
        let path = work.join("book.json");
        save_book(&path, &book)?;
        let dir = work.join("chunks");
        let plan = chunk::build_worksheets(
            &book,
            &dir,
            ChunkBudget {
                max_chars: 250,
                max_tokens: 250,
            },
        )?;
        for trim in [false, true] {
            for sheet in &plan.sheets {
                let mut reply = sheet.clone();
                for unit in &mut reply.units {
                    match unit.id.as_str() {
                        "body#1" => {
                            assert_eq!(unit.text, format!("Read {marker}"));
                            unit.text = format!("Please read {marker}");
                        }
                        "body#2" if trim => {
                            assert!(unit.text.starts_with(' '));
                            unit.text = unit.text.trim_start().into();
                        }
                        _ => {}
                    }
                }
                fs::write(dir.join(reply.reply_filename()), reply.to_markdown())?;
            }
            merge::merge_work_dir(work)?;
            let merged = load_book(&path)?;
            assert_eq!(
                merged.chapters[0].blocks[0].runs(),
                [run("Please read "), protected.clone(), run(&following)],
                "{marker}, trim={trim}"
            );
        }
    }
    Ok(())
}

#[test]
fn protected_spans_case() -> TestResult {
    let mut book = book();
    let formatted = vec![
        run(&"The letter arrived. ".repeat(32)),
        TextRun {
            hyperlink: Some("https://example.com/first".into()),
            ..run("First")
        },
        TextRun {
            hyperlink: Some("https://example.com/second".into()),
            ..run("Second")
        },
        TextRun {
            underline: true,
            ..run("Signed")
        },
        TextRun {
            footnote_ref: Some("fn0001".into()),
            ..Default::default()
        },
    ];
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "Letters".into(),
        blocks: vec![Block::Table {
            id: "table".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    blocks: vec![paragraph("body", formatted.clone())],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }],
        ..Default::default()
    });
    book.footnotes.push(Footnote {
        id: "fn0001".into(),
        number: 1,
        origin_chapter: Some("chapter".into()),
        anchor_block: Some("body".into()),
        blocks: vec![paragraph("note", vec![run("Source note.")])],
        ..Default::default()
    });
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let book_path = work.join("book.json");
    save_book(&book_path, &book)?;
    let dir = work.join("chunks");
    let plan = chunk::build_worksheets(
        &book,
        &dir,
        ChunkBudget {
            max_chars: 440,
            max_tokens: 320,
        },
    )?;
    assert!(
        plan.sheets
            .iter()
            .flat_map(|sheet| &sheet.units)
            .any(|unit| unit.id == "body#2")
    );
    for sheet in &plan.sheets {
        let mut reply = sheet.clone();
        for unit in &mut reply.units {
            unit.text = unit.text.replace("The letter arrived.", "نامه رسید.");
        }
        fs::write(dir.join(reply.reply_filename()), reply.to_markdown())?;
    }
    merge::merge_work_dir(work)?;
    let result = load_book(&book_path)?;
    let Block::Table { rows, .. } = &result.chapters[0].blocks[0] else {
        return Err("expected nested table".into());
    };
    let runs = rows[0].cells[0].blocks[0].runs();
    assert_eq!(runs.len(), formatted.len());
    assert!(runs[0].text.contains("نامه رسید."));
    assert_eq!(&runs[1..], &formatted[1..]);
    assert!(revayat_core::check_note_graph(&result).is_empty());
    let before = fs::read(&book_path)?;
    let sheet = plan
        .sheets
        .iter()
        .find(|sheet| sheet.units.iter().any(|unit| unit.text.contains("Second")))
        .ok_or("missing linked run")?;
    assert!(sheet.request.starts_with("sheet3:"));
    let answer = dir.join(sheet.reply_filename());
    let valid = fs::read_to_string(&answer)?;
    for changed in [
        valid.replace("[[run:3|Second]]", "Second"),
        valid.replace("[[run:3|Second]]", "[[run:3|Second]][[run:3|extra]]"),
        valid.replace("Second", "[[run:4|Second\\]\\]"),
        valid
            .replace("[[run:2|", "[[run:3|")
            .replacen("[[run:3|Second", "[[run:2|Second", 1),
    ] {
        assert_ne!(changed, valid);
        fs::write(&answer, changed)?;
        assert!(merge::merge_work_dir(work).is_err());
        assert_eq!(fs::read(&book_path)?, before);
    }
    Ok(())
}

#[test]
fn protected_spans_control() -> TestResult {
    let mut book = book();
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "Letters".into(),
        blocks: vec![paragraph(
            "literal",
            vec![run("Keep [[run:3|Second]] literal.")],
        )],
        ..Default::default()
    });
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    save_book(work.join("book.json"), &book)?;
    let dir = work.join("chunks");
    let plan = chunk::build_worksheets(&book, &dir, ChunkBudget::default())?;
    for sheet in &plan.sheets {
        assert!(sheet.request.starts_with("sheet1:"));
        fs::write(dir.join(sheet.reply_filename()), sheet.to_markdown())?;
    }
    merge::merge_work_dir(work)?;
    assert_eq!(load_book(work.join("book.json"))?, book);
    Ok(())
}

#[test]
fn editorial_archives_prior_review_and_pins_the_approved_meaning_record() -> TestResult {
    let tmp = tempfile::tempdir()?;
    let work = tmp.path();
    let mut book = book();
    book.chapters.push(Chapter {
        id: "chapter".into(),
        title: "Letter".into(),
        index: 1,
        blocks: vec![paragraph("b1", vec![run("The letter came.")])],
        ..Default::default()
    });
    let book_path = work.join("book.json");
    save_book(&book_path, &book)?;
    let chunks = work.join("chunks");
    let plan = chunk::build_worksheets(&book, &chunks, ChunkBudget::default())?;
    for sheet in plan.sheets {
        let mut reply = sheet;
        for unit in &mut reply.units {
            unit.text = "نامه به خانه رسید.".into();
        }
        fs::write(chunks.join(reply.reply_filename()), reply.to_markdown())?;
    }
    merge::merge_work_dir(work)?;
    let claims = |manifest: revayat_pipeline::editorial::EditorialManifest| ReviewClaims {
        request: manifest.request,
        sheets: manifest
            .sheets
            .into_iter()
            .map(|sheet| sheet.request)
            .collect(),
        reviewed: manifest.units.into_iter().map(|unit| unit.id).collect(),
    };
    let meaning_claim = claims(meaning::sheets(work)?);
    assert_eq!(
        meaning::record(work, meaning_claim.clone(), Vec::new())?,
        EditorialStatus::Accepted
    );
    assert_eq!(
        fluency::record(work, claims(fluency::sheets(work, &[])?), Vec::new())?,
        EditorialStatus::Accepted
    );
    let meaning_bytes = fs::read(work.join("meaning/review.json"))?;
    let finding = revayat_core::Finding::new(
        revayat_core::Severity::Warning,
        "precision",
        "b1",
        "Verify that the house is implicit in the source.",
    );
    assert_eq!(
        meaning::record(work, meaning_claim, vec![finding])?,
        EditorialStatus::Accepted
    );
    let archives = fs::read_dir(work.join("meaning"))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("review-"))
        .collect::<Vec<_>>();
    let [archive] = archives.as_slice() else {
        return Err("expected exactly one archive".into());
    };
    assert!(archive.file_type()?.is_file());
    let archived = fs::read(archive.path())?;
    assert_eq!(archived, meaning_bytes);
    assert_eq!(
        archive.file_name().to_string_lossy(),
        format!("review-{}.json", sha256_bytes(&archived))
    );
    assert_eq!(fluency::status(work)?, EditorialStatus::Stale);
    fs::remove_file(chunks.join("source.json"))?;
    assert!(qa::qa_work_dir(work).is_err());
    Ok(())
}

#[test]
fn split_replies_keep_source_line_boundaries_and_reject_partial_ownership() -> TestResult {
    let mut book = book();
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "Letter".into(),
        blocks: vec![paragraph("owner", vec![run("First line.\nSecond line.")])],
        ..Default::default()
    });
    let part = |index: usize, source: &str, target: &str| {
        let worksheet = Worksheet {
            id: format!("chunk{index:04}"),
            request: format!("sheet1:{index:064}"),
            context: None,
            units: vec![WorksheetUnit {
                id: format!("owner#{index}"),
                kind: revayat_core::PublishedKind::Paragraph,
                text: source.into(),
            }],
        };
        let mut reply = worksheet.clone();
        reply.units[0].text = target.into();
        (worksheet, reply)
    };
    let pairs = [
        part(2, "\nSecond line.", "خط دوم."),
        part(1, "First line.", "خط اول."),
    ];
    let translated = merge::rejoin_units(&book, &pairs)?;
    assert_eq!(translated["owner"], "خط اول.\nخط دوم.");
    assert!(
        merge::rejoin_units(&book, &pairs[..1])
            .is_err_and(|error| error.to_string().contains("incomplete segments"))
    );
    assert!(
        merge::rejoin_units(&book, &pairs[1..])
            .is_err_and(|error| error.to_string().contains("do not cover source unit"))
    );
    Ok(())
}

#[test]
fn a_running_head_has_one_translation_owner_across_shards() -> TestResult {
    let temp = tempfile::tempdir()?;
    let work = temp.path();
    let mut source = book();
    for index in 1..=3 {
        source.chapters.push(Chapter {
            id: format!("ch{index}"),
            index,
            blocks: vec![paragraph(
                &format!("para{index}"),
                vec![run("The letter finally arrived at the house.")],
            )],
            ..Default::default()
        });
    }
    source.sections = vec![
        revayat_core::DocumentSection {
            end: 2,
            page_numbering: Some(revayat_core::PageNumbering {
                format: revayat_core::PageNumberFormat::LowerRoman,
                start: Some(5),
            }),
            furniture: revayat_core::Furniture {
                header: Some("Letters".into()),
                ..Default::default()
            },
            ..Default::default()
        },
        revayat_core::DocumentSection {
            index: 1,
            end: 3,
            page_numbering: Some(revayat_core::PageNumbering {
                format: revayat_core::PageNumberFormat::Decimal,
                start: Some(1),
            }),
            furniture: revayat_core::Furniture {
                footer: Some("Read on".into()),
                footer_page: true,
                ..Default::default()
            },
            ..Default::default()
        },
    ];
    let file = work.join("book.json");
    save_book(&file, &source)?;
    let plan = batch::plan_shards(&source, work, 60)?;
    assert_eq!(plan.shards.len(), 3);
    let mut dirs = Vec::new();
    let mut owned = Vec::new();
    for shard in plan.shards {
        let dir = work.join(shard.work_dir);
        let snapshot = load_book(dir.join("book.json"))?;
        assert_eq!(snapshot.sections[0].end, 1);
        let Some(numbering) = snapshot.sections[0].page_numbering else {
            return Err("expected section page_numbering".into());
        };
        match snapshot.chapters[0].id.as_str() {
            "ch1" => assert_eq!(numbering.start, Some(5)),
            "ch2" => {
                assert_eq!(numbering.format, revayat_core::PageNumberFormat::LowerRoman);
                assert_eq!(numbering.start, None);
            }
            "ch3" => assert_eq!(numbering.start, Some(1)),
            other => panic!("unexpected shard chapter {other}"),
        }
        let chunks = dir.join("chunks");
        let manifest = chunk::build_worksheets(&snapshot, &chunks, ChunkBudget::default())?;
        for sheet in &manifest.sheets {
            owned.extend(
                sheet
                    .units
                    .iter()
                    .filter(|u| u.id.starts_with("section-"))
                    .map(|u| u.id.clone()),
            );
            answer(&chunks, sheet)?;
        }
        merge::merge_work_dir(&dir)?;
        dirs.push(dir);
    }
    assert_eq!(owned, ["section-0:header", "section-1:footer"]);
    batch::merge_shards(work, &dirs)?;
    let merged = load_book(&file)?;
    assert_eq!(
        merged.sections[0].furniture.header.as_deref(),
        Some("تصویر کتاب و نامه")
    );
    assert_eq!(
        merged.sections[1].furniture.footer.as_deref(),
        Some("تصویر کتاب و نامه")
    );
    assert!(merged.sections[1].furniture.footer_page);
    assert_eq!(
        merged.sections[0].page_numbering,
        source.sections[0].page_numbering
    );
    assert_eq!(
        merged.sections[1].page_numbering,
        source.sections[1].page_numbering
    );
    Ok(())
}
