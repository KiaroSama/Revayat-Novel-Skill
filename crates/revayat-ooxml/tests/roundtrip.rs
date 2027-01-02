use std::{fs, io::Write, path::Path};

use image::{ImageFormat, Rgb, RgbImage};
use revayat_core::{
    AssetRecord, Block, BookDocument, Chapter, Footnote, FootnoteOrigin, ListLabel, ListStyle,
    NotePlacement, SourceFormat, TableCell, TableRow, TextRun, sha256_bytes,
};
use revayat_ooxml::{BuildOptions, Package, build_docx, check_docx, read_docx};
use zip::{ZipWriter, write::SimpleFileOptions};

#[path = "roundtrip/chapter_titles.rs"]
mod chapter_titles;
#[path = "roundtrip/direct_page_breaks.rs"]
mod direct_page_breaks;
#[path = "roundtrip/image_reuse.rs"]
mod image_reuse;
#[path = "roundtrip/settings.rs"]
mod settings;

fn run(text: &str) -> TextRun {
    TextRun {
        text: text.into(),
        ..TextRun::default()
    }
}

fn paragraph(id: &str, runs: Vec<TextRun>) -> Block {
    Block::Paragraph {
        page_break_before: None,
        id: id.into(),
        runs,
        style: None,
        align: None,
        rtl: true,
    }
}

fn fixture(assets: &Path) -> Result<(BookDocument, Vec<u8>), Box<dyn std::error::Error>> {
    fs::create_dir_all(assets)?;
    let image = assets.join("original.png");
    RgbImage::from_pixel(13, 7, Rgb([10, 20, 30])).save_with_format(&image, ImageFormat::Png)?;
    let bytes = fs::read(image)?;
    let mut book = BookDocument::new(SourceFormat::Docx, sha256_bytes(b"source"), "کتاب", "fa");
    book.assets.push(AssetRecord {
        id: "asset1".into(),
        media_type: "image/png".into(),
        sha256: sha256_bytes(&bytes),
        width_px: 13,
        height_px: 7,
        rel_path: "original.png".into(),
        original_bytes_preserved: true,
    });
    book.chapters.push(Chapter {
        id: "ch1".into(),
        index: 1,
        title: "فصل".into(),
        provenance: None,
        blocks: vec![
            Block::Heading {
                page_break_before: None,
                id: "head".into(),
                level: 1,
                runs: vec![run("فصل")],
            },
            paragraph(
                "p1",
                vec![
                    TextRun {
                        bold: true,
                        italic: true,
                        underline: true,
                        strikethrough: true,
                        superscript: true,
                        hyperlink: Some("https://example.org/name?a=b&c=d".into()),
                        ..run("Alice")
                    },
                    TextRun {
                        hyperlink: Some("https://example.org/name?a=b&c=d".into()),
                        ..run(" Smith")
                    },
                    run(" به خانه برگشت."),
                    TextRun {
                        footnote_ref: Some("fn0001".into()),
                        ..TextRun::default()
                    },
                ],
            ),
            Block::Table {
                id: "table".into(),
                rows: vec![TableRow {
                    header: true,
                    cells: vec![TableCell {
                        blocks: vec![paragraph("cell", vec![run("سلول")])],
                        ..TableCell::default()
                    }],
                    ..TableRow::default()
                }],
            },
            Block::Image {
                id: "image".into(),
                asset_id: "asset1".into(),
                width_emu: 130_000,
                height_emu: 70_000,
                caption: Vec::new(),
            },
        ],
    });
    book.footnotes.push(Footnote {
        id: "fn0001".into(),
        number: 1,
        blocks: vec![paragraph("note", vec![run("یادداشت")])],
        origin_chapter: Some("ch1".into()),
        anchor_block: Some("p1".into()),
        origin: FootnoteOrigin::Source,
        placement: NotePlacement::Footnote,
    });
    Ok((book, bytes))
}

#[test]
fn book_roundtrip_preserves_media_styles_notes_navigation_and_isolation()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (book, original) = fixture(&assets)?;
    let output = temp.path().join("book.docx");
    build_docx(
        &book,
        &output,
        &BuildOptions {
            assets_dir: assets,
            header: Some("سربرگ".into()),
            ..BuildOptions::default()
        },
    )?;
    let mut pkg = Package::open(&output)?;
    let main = String::from_utf8(pkg.read("word/document.xml")?)?;
    assert_eq!(main.matches("<w:hyperlink r:id=").count(), 1);
    for bit in [
        "w:bidi",
        "w:val=\"start\"",
        "w:bidiVisual",
        "w:footnoteReference",
        "w:bookmarkStart",
        "TOC \\o",
        "\u{2067}",
        "\u{2069}",
    ] {
        assert!(main.contains(bit), "missing {bit}");
    }
    assert!(String::from_utf8(pkg.read("word/styles.xml")?)?.contains("Vazirmatn"));
    let fonts = String::from_utf8(pkg.read("word/fontTable.xml")?)?;
    assert!(fonts.contains("w:embedRegular") && fonts.contains("w:embedBold"));
    for variant in ["Regular", "Bold", "Medium", "Light"] {
        assert!(
            !pkg.read(&format!("word/fonts/Vazirmatn-{variant}.ttf"))?
                .is_empty()
        );
    }
    assert_eq!(pkg.read("word/media/original.png")?, original);
    let report = check_docx(&output, Some(&book))?;
    assert!(report.summary(None).ok, "{:?}", report.findings);
    let extracted_dir = temp.path().join("extracted");
    let extracted = read_docx(&output, &extracted_dir)?;
    assert_eq!(extracted.page_geometry, book.page_geometry);
    assert_eq!(extracted.footnotes.len(), 1);
    assert_eq!(extracted.assets[0].sha256, sha256_bytes(&original));
    assert_eq!(
        fs::read(extracted_dir.join(&extracted.assets[0].rel_path))?,
        original
    );
    assert!(
        extracted
            .chapters
            .iter()
            .flat_map(|c| &c.blocks)
            .any(|b| matches!(b, Block::Table { .. }))
    );
    assert!(
        extracted
            .chapters
            .iter()
            .flat_map(|c| &c.blocks)
            .flat_map(Block::runs)
            .any(|r| r.bold
                && r.italic
                && r.underline
                && r.strikethrough
                && r.superscript
                && r.hyperlink.is_some())
    );
    Ok(())
}

fn rewrite_part(
    source: &Path,
    output: &Path,
    part: &str,
    change: impl FnOnce(String) -> String,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut package = Package::open(source)?;
    let parts: Vec<_> = package.names().map(str::to_owned).collect();
    let body = change(String::from_utf8(package.read(part)?)?).into_bytes();
    let mut zip = ZipWriter::new(fs::File::create(output)?);
    for name in parts {
        zip.start_file(&name, SimpleFileOptions::default())?;
        if name == part {
            zip.write_all(&body)?;
        } else {
            zip.write_all(&package.read(&name)?)?;
        }
    }
    zip.finish()?;
    Ok(())
}

#[test]
fn word_breaks_case() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    book.chapters[0].blocks.push(Block::PageBreak {
        id: "page-break".into(),
    });
    let good = temp.path().join("good.docx");
    let mutated = temp.path().join("mutated.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let original = r#"<w:br w:type="page"/>"#;
    let restored = read_docx(&good, &temp.path().join("page-assets"))?;
    assert!(
        restored
            .chapters
            .iter()
            .flat_map(|c| &c.blocks)
            .any(|b| matches!(b, Block::PageBreak { .. }))
    );
    for (replacement, diagnostic) in [
        (
            r#"<w:br w:type="column"/>"#,
            "column break in Word paragraph",
        ),
        (
            r#"<w:br w:type="unknown"/>"#,
            "unknown Word paragraph break type",
        ),
        (r#"<w:br w:type=""/>"#, "unknown Word paragraph break type"),
    ] {
        rewrite_part(&good, &mutated, "word/document.xml", |xml| {
            assert!(xml.contains(original));
            xml.replace(original, replacement)
        })?;
        let rejected_assets = temp.path().join("rejected-assets");
        let Err(error) = read_docx(&mutated, &rejected_assets) else {
            return Err(format!("expected break rejection for {replacement}").into());
        };
        assert!(!rejected_assets.exists());
        assert!(
            error.to_string().contains(diagnostic),
            "{replacement}: {error}"
        );
    }
    for replacement in [r#"<w:br w:type="textWrapping"/>"#, "<w:cr/>"] {
        rewrite_part(&good, &mutated, "word/document.xml", |xml| {
            assert!(xml.contains(original));
            xml.replace(original, replacement)
        })?;
        let report = check_docx(&mutated, Some(&book))?;
        assert!(
            report.findings.iter().any(|f| f.code == "publication-text"),
            "{replacement}: {report:?}"
        );
    }
    Ok(())
}

#[test]
fn word_breaks_control() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    book.chapters[0].blocks.extend([
        Block::PageBreak {
            id: "section-break".into(),
        },
        paragraph("soft-break", vec![run("one\ntwo")]),
    ]);
    book.sections = vec![
        revayat_core::DocumentSection {
            end: 5,
            ..Default::default()
        },
        revayat_core::DocumentSection {
            index: 1,
            end: 6,
            ..Default::default()
        },
    ];
    let good = temp.path().join("good.docx");
    let soft = temp.path().join("soft.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let xml = Package::open(&good)?.xml("word/document.xml")?;
    assert!(xml.contains("RevayatSectionPage"));
    assert!(!xml.contains(r#"w:type="page""#));
    for replacement in ["<w:br/>", r#"<w:br w:type="textWrapping"/>"#, "<w:cr/>"] {
        rewrite_part(&good, &soft, "word/document.xml", |xml| {
            assert!(xml.contains("<w:br/>"));
            xml.replace("<w:br/>", replacement)
        })?;
        let report = check_docx(&soft, Some(&book))?;
        assert!(report.summary(None).ok, "{replacement}: {report:?}");
        assert!(read_docx(&soft, &temp.path().join("soft-assets")).is_ok());
    }
    direct_page_breaks::check()?;
    Ok(())
}

#[test]
fn docx_qa_detects_publication_text_and_native_control_changes()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    book.footnotes[0].blocks[0] = paragraph("note", vec![run("\nیادداشت\tخط\n")]);
    let Block::Table { rows, .. } = &mut book.chapters[0].blocks[2] else {
        return Err("missing fixture table".into());
    };
    rows[0].cells[0].blocks.push(Block::Table {
        id: "nested".into(),
        rows: vec![TableRow {
            cells: vec![TableCell {
                blocks: vec![paragraph("nested-cell", vec![run("درون")])],
                ..TableCell::default()
            }],
            ..TableRow::default()
        }],
    });
    let good = temp.path().join("good.docx");
    let mutated = temp.path().join("mutated.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..BuildOptions::default()
        },
    )?;
    let positive = check_docx(&good, Some(&book))?;
    assert!(positive.summary(None).ok, "{:?}", positive.findings);
    rewrite_part(&good, &mutated, "word/footnotes.xml", |xml| {
        xml.replace("<w:tab/>", "")
    })?;
    let changed_note = check_docx(&mutated, Some(&book))?;
    assert!(
        changed_note
            .findings
            .iter()
            .any(|finding| finding.code == "publication-text")
    );
    rewrite_part(&good, &mutated, "word/document.xml", |xml| {
        xml.replace("سلول", "دیگر")
    })?;
    let changed_body = check_docx(&mutated, Some(&book))?;
    assert!(
        changed_body
            .findings
            .iter()
            .any(|finding| finding.code == "publication-text")
    );
    rewrite_part(&good, &mutated, "word/document.xml", |xml| {
        let note = r#"<w:footnoteReference w:id="1"/>"#;
        xml.replace(note, "")
            .replace("سلول</w:t>", &format!("سلول</w:t>{note}"))
    })?;
    let moved_note = check_docx(&mutated, Some(&book))?;
    assert!(
        moved_note
            .findings
            .iter()
            .any(|finding| finding.code == "wrong-footnote-anchor")
    );
    rewrite_part(&good, &mutated, "word/document.xml", |xml| {
        xml.replace("</w:tbl><w:p/></w:tc>", "</w:tbl></w:tc>")
    })?;
    let missing_terminator = check_docx(&mutated, Some(&book))?;
    assert!(
        missing_terminator
            .findings
            .iter()
            .any(|finding| finding.code == "table-cell-terminal-paragraph")
    );
    Ok(())
}

#[test]
fn docx_qa_checks_which_image_is_at_each_bookmark() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    let image = assets.join("second.png");
    RgbImage::from_pixel(13, 7, Rgb([30, 20, 10])).save_with_format(&image, ImageFormat::Png)?;
    let mut second = book.assets[0].clone();
    second.id = "asset2".into();
    second.rel_path = "second.png".into();
    second.sha256 = sha256_bytes(&fs::read(image)?);
    book.assets.push(second);
    book.chapters[0].blocks.push(Block::Image {
        id: "image-two".into(),
        asset_id: "asset2".into(),
        width_emu: 130_000,
        height_emu: 70_000,
        caption: Vec::new(),
    });
    let good = temp.path().join("good.docx");
    let swapped = temp.path().join("swapped.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..BuildOptions::default()
        },
    )?;
    let positive = check_docx(&good, Some(&book))?;
    assert!(positive.summary(None).ok, "{:?}", positive.findings);
    let mut package = Package::open(&good)?;
    let xml = String::from_utf8(package.read("word/document.xml")?)?;
    let xml = roxmltree::Document::parse(&xml)?;
    let images = revayat_ooxml::drawing_extents(xml.root_element())?;
    assert_eq!(images.len(), 2);
    let embeds: Vec<_> = images
        .iter()
        .map(|image| format!(r#"r:embed="{}""#, image.id))
        .collect();
    rewrite_part(&good, &swapped, "word/document.xml", |xml| {
        xml.replace(&embeds[0], "REVAYAT_TEST_FIRST_EMBED")
            .replace(&embeds[1], &embeds[0])
            .replace("REVAYAT_TEST_FIRST_EMBED", &embeds[1])
    })?;
    let report = check_docx(&swapped, Some(&book))?;
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.code == "image-integrity")
    );
    Ok(())
}

#[test]
fn docx_intake_allocates_each_repeated_note_occurrence() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (book, _) = fixture(&assets)?;
    let good = temp.path().join("good.docx");
    let repeated = temp.path().join("repeated.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..BuildOptions::default()
        },
    )?;
    rewrite_part(&good, &repeated, "word/document.xml", |xml| {
        xml.replace(
            r#"<w:footnoteReference w:id="1"/>"#,
            r#"<w:footnoteReference w:id="1"/><w:footnoteReference w:id="1"/>"#,
        )
    })?;
    let extracted = read_docx(&repeated, &temp.path().join("extracted"))?;
    assert_eq!(extracted.footnotes.len(), 2);
    assert_eq!(
        extracted.footnotes[0].anchor_block,
        extracted.footnotes[1].anchor_block
    );
    assert_ne!(
        extracted.footnotes[0].blocks[0].id(),
        extracted.footnotes[1].blocks[0].id()
    );
    Ok(())
}

#[test]
fn offset_grid_and_endnote_keep_their_native_placement() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    let Block::Table { rows, .. } = &mut book.chapters[0].blocks[2] else {
        return Err("missing fixture table".into());
    };
    rows[0].grid_before = 1;
    rows[0].grid_after = 2;
    rows[0].cells[0].grid_span = Some(2);
    rows[0].cells[0].row_span = Some(2);
    rows.push(TableRow {
        grid_before: 1,
        grid_after: 2,
        ..TableRow::default()
    });
    let Block::Paragraph { runs, .. } = &mut book.chapters[0].blocks[1] else {
        return Err("missing fixture paragraph".into());
    };
    runs.push(TextRun {
        footnote_ref: Some("fn0002".into()),
        ..run(" پایان")
    });
    book.footnotes.push(Footnote {
        id: "fn0002".into(),
        number: 2,
        blocks: vec![paragraph("endnote", vec![run("یادداشت پایانی")])],
        placement: NotePlacement::Endnote,
        origin_chapter: Some("ch1".into()),
        anchor_block: Some("p1".into()),
        ..Footnote::default()
    });
    let good = temp.path().join("native.docx");
    let mutated = temp.path().join("mutated.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..BuildOptions::default()
        },
    )?;
    let checked = check_docx(&good, Some(&book))?;
    assert!(checked.summary(None).ok, "{:?}", checked.findings);
    let mut package = Package::open(&good)?;
    let main = String::from_utf8(package.read("word/document.xml")?)?;
    assert!(main.contains(r#"<w:endnoteReference w:id="2"/>"#));
    assert!(main.contains(r#"<w:gridBefore w:val="1"/><w:gridAfter w:val="2"/>"#));
    let endnotes = String::from_utf8(package.read("word/endnotes.xml")?)?;
    assert!(endnotes.contains("<w:endnoteRef/>") && endnotes.contains("یادداشت پایانی"));
    let extracted = read_docx(&good, &temp.path().join("extracted"))?;
    assert_eq!(extracted.footnotes[0].placement, NotePlacement::Footnote);
    assert_eq!(extracted.footnotes[1].placement, NotePlacement::Endnote);
    let rows = extracted
        .chapters
        .iter()
        .flat_map(|chapter| &chapter.blocks)
        .find_map(|block| {
            if let Block::Table { rows, .. } = block {
                Some(rows)
            } else {
                None
            }
        })
        .ok_or("missing reimported table")?;
    assert_eq!(
        rows.iter()
            .map(|row| (row.grid_before, row.grid_after))
            .collect::<Vec<_>>(),
        [(1, 2), (1, 2)]
    );
    assert_eq!(rows[0].cells[0].row_span, Some(2));
    assert!(rows[1].cells.is_empty());
    rewrite_part(&good, &mutated, "word/document.xml", |xml| {
        xml.replacen(r#"<w:gridBefore w:val="1"/>"#, "", 1)
            .replace("w:endnoteReference", "w:footnoteReference")
    })?;
    let corrupt = check_docx(&mutated, Some(&book))?;
    assert!(
        corrupt
            .findings
            .iter()
            .any(|finding| finding.code == "table-structure")
    );
    assert!(
        corrupt
            .findings
            .iter()
            .any(|finding| finding.code == "wrong-footnote-anchor")
    );
    assert!(read_docx(&mutated, &temp.path().join("refused")).is_err());
    Ok(())
}

#[test]
fn docx_publishes_nested_list_labels_as_native_numbering() -> Result<(), Box<dyn std::error::Error>>
{
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    let labels = [
        ListStyle {
            level: 1,
            label: ListLabel::Number(4),
        },
        ListStyle {
            level: 2,
            label: ListLabel::Bullet,
        },
        ListStyle {
            level: 1,
            label: ListLabel::Continuation,
        },
        ListStyle {
            level: 1,
            label: ListLabel::Number(5),
        },
    ];
    for (index, label) in labels.iter().enumerate() {
        book.chapters[0].blocks.push(Block::Paragraph {
            page_break_before: None,
            id: format!("list-{index}"),
            runs: vec![run("متن")],
            style: Some(label.paragraph_style()),
            align: None,
            rtl: true,
        });
    }
    let path = temp.path().join("lists.docx");
    build_docx(
        &book,
        &path,
        &BuildOptions {
            assets_dir: assets,
            ..BuildOptions::default()
        },
    )?;
    assert!(check_docx(&path, Some(&book))?.summary(None).ok);
    let mut package = Package::open(&path)?;
    let document = String::from_utf8(package.read("word/document.xml")?)?;
    let numbering = String::from_utf8(package.read("word/numbering.xml")?)?;
    assert_eq!(document.matches("<w:numPr>").count(), 3);
    assert!(document.contains(r#"<w:ilvl w:val="1"/><w:numId w:val="2"/>"#));
    assert!(numbering.contains(r#"<w:num w:numId="2"><w:abstractNumId w:val="1"/>"#));
    assert!(numbering.contains(r#"<w:startOverride w:val="4"/>"#));
    assert!(numbering.contains(r#"<w:startOverride w:val="5"/>"#));
    let extracted = read_docx(&path, &temp.path().join("extracted"))?;
    let found: Vec<_> = extracted
        .chapters
        .iter()
        .flat_map(|chapter| &chapter.blocks)
        .filter_map(|block| {
            if let Block::Paragraph {
                style: Some(style), ..
            } = block
            {
                ListStyle::from_style(style)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(found, labels);
    Ok(())
}

#[test]
fn refuses_non_zip_and_invalid_xml() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("broken.docx");
    fs::write(&path, b"not a ZIP")?;
    assert!(check_docx(&path, None).is_err());
    let mut zip = zip::ZipWriter::new(fs::File::create(&path)?);
    zip.start_file(
        "[Content_Types].xml",
        zip::write::SimpleFileOptions::default(),
    )?;
    std::io::Write::write_all(&mut zip, b"<Types")?;
    zip.finish()?;
    assert!(read_docx(&path, &temp.path().join("assets")).is_err());
    assert!(check_docx(&path, None).is_err());
    Ok(())
}

#[test]
fn rejects_modified_image_and_keeps_previous_output() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (book, _) = fixture(&assets)?;
    let output = temp.path().join("book.docx");
    let options = BuildOptions {
        assets_dir: assets.clone(),
        ..BuildOptions::default()
    };
    build_docx(&book, &output, &options)?;
    let previous = fs::read(&output)?;
    RgbImage::from_pixel(13, 7, Rgb([12, 24, 36])).save(assets.join("original.png"))?;
    assert!(build_docx(&book, &output, &options).is_err());
    assert_eq!(fs::read(&output)?, previous);
    let mut wrong = book.clone();
    wrong.assets[0].sha256 = sha256_bytes(b"not the original image");
    let report = check_docx(&output, Some(&wrong))?;
    assert!(report.findings.iter().any(|f| f.code == "image-integrity"));
    Ok(())
}

#[test]
fn namespaced_helpers_resolve_real_parts() -> Result<(), Box<dyn std::error::Error>> {
    use revayat_ooxml::{drawing_extents, footnote_bodies, footnote_references, qname, text_of};
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    assert_eq!(qname("w", "p")?, format!("{{{w}}}p"));
    assert!(qname("other", "p").is_err());
    let source = format!(
        r#"<x:footnotes xmlns:x="{w}"><x:footnote x:id="7"><x:p><x:r><x:t>Note</x:t><x:tab/><x:t>body</x:t></x:r></x:p></x:footnote><x:footnoteReference x:id="7"/></x:footnotes>"#
    );
    let doc = roxmltree::Document::parse(&source)?;
    assert_eq!(footnote_references(doc.root_element()), ["7"]);
    let notes = footnote_bodies(doc.root_element())?;
    assert_eq!(
        notes.get("7").copied().map(text_of).as_deref(),
        Some("Note\tbody")
    );
    assert!(drawing_extents(doc.root_element())?.is_empty());
    Ok(())
}

#[path = "roundtrip/damaged.rs"]
mod damaged;

#[path = "roundtrip/drawing.rs"]
mod drawing;

#[path = "roundtrip/numbering.rs"]
mod numbering;

#[path = "roundtrip/table_ownership.rs"]
mod table_ownership;

#[path = "roundtrip/sections.rs"]
mod sections;

#[path = "roundtrip/styles.rs"]
mod styles;

#[path = "roundtrip/run_evidence.rs"]
mod run_evidence;
