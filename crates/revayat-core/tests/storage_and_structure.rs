use std::{collections::BTreeMap, fs, path::Path};

use revayat_core::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn atomic_writers_case() -> TestResult {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let destination = dir.path().join(BOOK_FILENAME);
    fs::create_dir(&destination)?;
    fs::write(destination.join("marker"), b"existing destination")?;
    let book = BookDocument::new(SourceFormat::Text, sha256_bytes(b"source"), "Book", "en");
    assert!(matches!(
        save_book(&destination, &book),
        Err(CoreError::Io {
            operation: "replace",
            ..
        })
    ));
    assert_eq!(
        fs::read(destination.join("marker"))?,
        b"existing destination"
    );
    assert_eq!(fs::read_dir(dir.path())?.count(), 2);
    Ok(())
}

#[test]
fn atomic_writers_control() -> TestResult {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = dir.path().join(BOOK_FILENAME);
    let book = BookDocument::new(SourceFormat::Text, sha256_bytes(b"source"), "Book", "en");
    save_book(&path, &book)?;
    let unchanged = fs::read(&path)?;
    update_book(&path, |_| Ok(()))?;
    assert_eq!(fs::read(&path)?, unchanged);
    update_book(&path, |book| {
        book.title = "Revised".into();
        Ok(())
    })?;
    assert_ne!(fs::read(&path)?, unchanged);
    assert_eq!(load_book(&path)?.title, "Revised");
    Ok(())
}

#[test]
fn replace_book_requires_current_source_and_failed_commit_leaves_previous_bytes() -> TestResult {
    let work = tempfile::tempdir()?;
    let path = work.path().join(BOOK_FILENAME);
    let current = BookDocument::new(
        SourceFormat::Text,
        sha256_bytes(b"source"),
        "Original",
        "en",
    );
    let mut replacement = current.clone();
    replacement.title = "Replacement".into();
    save_book(&path, &current)?;
    let digest = sha256_file(&path)?;
    let original = fs::read(&path)?;
    let stale = replace_book(&path, &replacement, &sha256_bytes(b"previous revision"));
    assert!(matches!(stale, Err(CoreError::StaleFile(file)) if file == path));
    assert_eq!(fs::read(&path)?, original);
    let lock = BookLock::acquire(&path)?;
    assert_eq!(lock.path(), lock_path(&path));
    assert!(matches!(
        replace_book(&path, &replacement, &digest),
        Err(CoreError::LockBusy(_))
    ));
    drop(lock);
    replace_book(&path, &replacement, &digest)?;
    assert_eq!(load_book(&path)?, replacement);
    assert!(matches!(
        replace_book(&path, &current, &digest),
        Err(CoreError::StaleFile(_))
    ));
    Ok(())
}

#[test]
fn lock_and_replace_fail_if_file_locations_are_obstructed() -> TestResult {
    let dir = tempfile::tempdir()?;
    let missing = dir.path().join("missing/subdir/book.json");
    assert!(matches!(
        BookLock::acquire(&missing),
        Err(CoreError::Io { .. })
    ));
    assert!(matches!(sha256_file(&missing), Err(CoreError::Io { .. })));
    assert!(matches!(sha256_file(dir.path()), Err(CoreError::Io { .. })));
    let existing = dir.path().join("book-dir");
    fs::create_dir(&existing)?;
    fs::write(existing.join("marker"), b"keep")?;
    let book = BookDocument::new(SourceFormat::Text, sha256_bytes(b"source"), "Book", "en");
    assert!(matches!(
        save_book(&existing, &book),
        Err(CoreError::Io { .. })
    ));
    assert_eq!(fs::read(existing.join("marker"))?, b"keep");
    assert!(existing.is_dir());
    Ok(())
}

#[test]
fn update_detects_an_external_write_between_validation_and_commit() -> TestResult {
    let dir = tempfile::tempdir()?;
    let target = dir.path().join(BOOK_FILENAME);
    let source = BookDocument::new(
        SourceFormat::Text,
        sha256_bytes(b"source"),
        "Original",
        "en",
    );
    save_book(&target, &source)?;
    let mut external = source.clone();
    external.title = "Externally updated".into();
    let new_bytes = external.to_json()?;
    let outcome = update_book(&target, |book| {
        book.title = "Stale edit".into();
        fs::write(&target, &new_bytes)
            .map_err(|error| CoreError::InvalidBook(error.to_string()))?;
        Ok(())
    });
    assert!(matches!(outcome, Err(CoreError::StaleFile(path)) if path == target));
    assert_eq!(load_book(&target)?, external);
    Ok(())
}

#[test]
fn filenames_for_work_output_and_receipts_share_the_same_portable_sanitizer() {
    for unsafe_name in [
        "NUL.txt",
        "LPT¹.log",
        "COM9",
        "CONOUT$",
        "later?",
        "foo\u{2067}",
    ] {
        assert!(!is_safe_filename(unsafe_name));
        assert!(is_safe_filename(&safe_filename(unsafe_name)));
    }
    assert_eq!(safe_filename(" . . "), "book");
    assert_eq!(safe_filename(&"ر".repeat(140)).len(), 230);
    assert_eq!(safe_filename("COM0.txt"), "COM0.txt");
    assert_eq!(work_dir_name("A/B"), "A_B_work");
    assert_eq!(output_filename("A/B"), "A_B.docx");
    assert_eq!(checkpoint_filename("A/B"), "A_B-checkpoint.json");
    assert_eq!(report_filename("A/B"), "A_B-report.json");
    assert_eq!(
        lock_path(Path::new("library/book.json")),
        Path::new("library/book.json.lock")
    );
}

#[test]
fn introducing_and_flattening_an_alias_does_not_edit_literals_or_broken_matching_boundaries() {
    let parenthetical = "ماری (Marie)";
    let canonical = "ماری";
    let mixed = "`ماری` https://example.test/ماری [[fn:fn0001]] **ماری** آمد و ماریان رفت.";
    assert_eq!(placement_spans(mixed, canonical).len(), 1);
    assert!(placement_spans("**ما**ری", canonical).is_empty());
    assert_eq!(introduction_count("**ما**ری", canonical), 1);
    assert!(introduce_in_prose("ماریان `ماری`", canonical, parenthetical).is_none());
    let expected =
        "`ماری` https://example.test/ماری [[fn:fn0001]] **ماری (Marie)** آمد و ماریان رفت.";
    assert_eq!(
        introduce_in_prose(mixed, canonical, parenthetical).as_deref(),
        Some(expected)
    );
    assert_eq!(
        introduce_in_prose(expected, canonical, parenthetical).as_deref(),
        Some(expected)
    );
    let repeated = format!("{expected} {parenthetical} دوباره.");
    let (once, removed) = flatten_in_prose(&repeated, parenthetical, canonical, true);
    assert_eq!(removed, 1);
    assert_eq!(introduction_count(&once, parenthetical), 1);
    assert!(once.ends_with("ماری دوباره."));
    assert!(introduction_spans("ماری", "").is_empty());
}

#[test]
fn logging_refuses_unsafe_component_and_reports_obstructed_directories() -> TestResult {
    let dir = tempfile::tempdir()?;
    assert!(matches!(
        RunLog::create(dir.path(), "../../book"),
        Err(CoreError::InvalidLogComponent(_))
    ));
    assert!(matches!(
        RunLog::create(dir.path(), "qa report"),
        Err(CoreError::InvalidLogComponent(_))
    ));
    fs::write(dir.path().join("logs"), b"obstacle")?;
    assert!(matches!(
        RunLog::create(dir.path(), "qa_report"),
        Err(CoreError::Io { .. })
    ));
    let date = chrono::DateTime::from_timestamp(0, 0).ok_or("missing epoch")?;
    assert_eq!(
        format_log_line(date, LogLevel::Warning, "qa[x]", "one\u{2067}\nline"),
        "[1970-01-01 00:00:00 UTC] [WARNING] [qa_x_] one  line\n"
    );
    assert_eq!(log_stage("unknown\nforged"), "unknown");
    Ok(())
}

#[test]
fn list_labels_and_page_geometry_reject_invalid_layout_values() -> TestResult {
    for (label, style) in [
        (ListLabel::Bullet, "RevayatList-2-bullet"),
        (ListLabel::Continuation, "RevayatList-2-continuation"),
        (ListLabel::Number(-3), "RevayatList-2-n-3"),
    ] {
        assert_eq!(
            ListStyle::from_style(style),
            Some(ListStyle { level: 2, label })
        );
        assert_eq!(ListStyle { level: 2, label }.paragraph_style(), style);
    }
    for invalid in [
        "Other-2-bullet",
        "RevayatList-0-n1",
        "RevayatList-10-bullet",
        "RevayatList-2-nth",
    ] {
        assert_eq!(ListStyle::from_style(invalid), None);
    }
    let page = PageGeometry::from_points(240.0, 160.0, [12.0, 8.0, 10.0, 16.0])?;
    assert_eq!(page.orientation, Orientation::Landscape);
    assert_eq!(twips_to_points(page.margin_outer_twips), 16.0);
    for invalid in [-1.0, f64::NAN, f64::INFINITY, f64::MAX] {
        assert!(matches!(
            points_to_twips(invalid),
            Err(CoreError::InvalidLayout(_))
        ));
    }
    assert!(PageGeometry::from_points(100.0, 100.0, [50.0; 4]).is_err());
    let old_section = concat!(
        "{\"index\":0,\"end\":0,\"geometry\":{",
        "\"width_twips\":9354,\"height_twips\":13323,",
        "\"margin_top_twips\":1240,\"margin_bottom_twips\":1240,",
        "\"margin_inner_twips\":1240,\"margin_outer_twips\":1000,",
        "\"orientation\":\"portrait\"},\"kind\":\"nextPage\",",
        "\"header_distance\":720,\"footer_distance\":720,\"gutter\":0,",
        "\"furniture\":{\"header\":null,\"footer\":null,",
        "\"header_page\":false,\"footer_page\":false}}"
    );
    let section: DocumentSection = serde_json::from_str(old_section)?;
    assert_eq!(section, DocumentSection::default());
    assert_eq!(serde_json::to_string(&section)?, old_section);
    let mut book = BookDocument::new(SourceFormat::Docx, sha256_bytes(b"numbering"), "", "fa");
    book.sections.push(section);
    for start in [0, 1, i32::MAX as u32] {
        book.sections[0].page_numbering = Some(PageNumbering {
            format: PageNumberFormat::Decimal,
            start: Some(start),
        });
        let serialized = book.to_json()?;
        assert_eq!(BookDocument::from_json(serialized)?, book);
    }
    book.sections[0].page_numbering = Some(PageNumbering {
        format: PageNumberFormat::Decimal,
        start: Some(i32::MAX as u32 + 1),
    });
    assert!(book.validate().is_err());
    Ok(())
}

#[test]
fn table_guide_case() -> TestResult {
    let book = book_with_nested_table();
    for field in ["tables", "events"] {
        let mut invalid = serde_json::to_value(&book)?;
        invalid[field] = serde_json::json!([]);
        assert!(BookDocument::from_json(serde_json::to_vec(&invalid)?).is_err());
    }
    let native = include_str!("../../../skills/revayat-novel/references/native-docx.md");
    let intake = include_str!("../../../skills/revayat-novel/references/docx-intake-integrity.md");
    for guide in [native, intake] {
        assert!(guide.contains("Block::Table"));
        assert!(!guide.contains("optional validated `tables` inventory"));
        assert!(!guide.contains("Ordered `table` events"));
    }
    Ok(())
}

fn book_with_nested_table() -> BookDocument {
    let mut book = BookDocument::new(
        SourceFormat::Docx,
        sha256_bytes(b"synthetic"),
        "Tables",
        "en",
    );
    let inner = Block::Table {
        id: "inner".into(),
        rows: vec![TableRow {
            cells: vec![TableCell {
                blocks: vec![Block::Paragraph {
                    page_break_before: None,
                    id: "blank".into(),
                    runs: vec![],
                    style: None,
                    align: None,
                    rtl: false,
                }],
                ..TableCell::default()
            }],
            ..TableRow::default()
        }],
    };
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "Grids".into(),
        blocks: vec![Block::Table {
            id: "outer".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    grid_span: Some(2),
                    row_span: Some(1),
                    blocks: vec![inner],
                }],
                grid_before: 1,
                grid_after: 0,
                header: true,
                cant_split: None,
            }],
        }],
        ..Chapter::default()
    });
    book
}

#[test]
fn table_guide_control() -> TestResult {
    let book = book_with_nested_table();
    let wire = book.to_json()?;
    let json: serde_json::Value = serde_json::from_str(&wire)?;
    let outer = &json["chapters"][0]["blocks"][0];
    let row = &outer["rows"][0];
    assert_eq!(outer["type"], "table");
    assert_eq!(row["grid_before"], 1);
    let cell = &row["cells"][0];
    assert_eq!(cell["grid_span"], 2);
    assert_eq!(cell["row_span"], 1);
    let blank = &cell["blocks"][0]["rows"][0]["cells"][0]["blocks"][0];
    assert_eq!(blank["type"], "paragraph");
    assert_eq!(blank["runs"], serde_json::json!([]));
    assert_eq!(BookDocument::from_json(wire)?, book);
    Ok(())
}

#[test]
fn provenance_and_run_state_reject_corrupt_or_out_of_order_evidence() -> TestResult {
    let revision = sha256_bytes(b"source");
    let page = |number| PageProvenance {
        geometry: None,
        page_number: number,
        source_sha256: revision.clone(),
    };
    let mut sources = ChapterProvenance {
        source_sha256: revision.clone(),
        pages: vec![page(2), page(1)],
        ..Default::default()
    };
    assert!(sources.validate().is_err());
    sources.pages = vec![page(0), page(1)];
    assert!(sources.validate().is_err());
    sources.pages = vec![page(1), page(2)];
    sources.validate()?;
    let mut state = RunState::default();
    assert!(
        state
            .record(
                TranslationStage::InitialTranslation,
                StageStatus::Verified,
                None,
                &revision,
                0
            )
            .is_err()
    );
    assert!(state.note_page_source(0, &revision).is_err());
    assert!(state.note_page_source(1, &revision)?);
    assert!(!state.note_page_source(1, &revision)?);
    state.pages.get_mut(&1).ok_or("page not present")?.qa = Some("wat".into());
    assert_eq!(
        state.signoff(&revision),
        SignoffState::Rejected(TranslationStage::InitialTranslation)
    );
    let dir = tempfile::tempdir()?;
    let file = dir.path().join(RUN_STATE_FILENAME);
    fs::create_dir(&file)?;
    assert!(matches!(
        RunState::load(dir.path()),
        Err(CoreError::Io { .. })
    ));
    Ok(())
}

#[test]
fn render_markup_keeps_spacing_and_footnote_mapping_preserves_unallocated_tokens() {
    let result = render_markup([
        ("  red", true, false),
        (" sky  ", true, false),
        (" and ", false, false),
        (" *blue* ", false, true),
    ]);
    assert_eq!(result, "  **red sky**   and  *\\*blue\\** ");
    assert_eq!(plain_text(&result), "  red sky   and  *blue* ");
    let raw = "**Part [[fn:tr-local]] [[fn:fn0006]]** and `[[fn:tr-local]]`";
    assert_eq!(footnote_refs(raw), ["fn0006"]);
    assert_eq!(footnote_refs_with_local(raw, true), ["tr-local", "fn0006"]);
    let mapped =
        rewrite_footnote_refs(raw, &BTreeMap::from([("tr-local".into(), "fn0007".into())]));
    assert_eq!(footnote_refs(&mapped), ["fn0007", "fn0006"]);
    assert!(mapped.ends_with("`[[fn:tr-local]]`"));
    assert_eq!(rewrite_footnote_refs(raw, &BTreeMap::new()), raw);
}
