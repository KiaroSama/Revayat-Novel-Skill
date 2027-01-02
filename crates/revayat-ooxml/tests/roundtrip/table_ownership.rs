use super::*;

fn merged_book(assets: &Path, good: &Path) -> Result<BookDocument, Box<dyn std::error::Error>> {
    let (mut book, _) = fixture(assets)?;
    let Block::Table { rows, .. } = &mut book.chapters[0].blocks[2] else {
        return Err("missing fixture table".into());
    };
    rows[0].cant_split = Some(true);
    rows[0].grid_before = 1;
    rows[0].grid_after = 1;
    rows[0].cells[0].grid_span = Some(2);
    rows[0].cells[0].row_span = Some(2);
    rows[0].cells[0].blocks.extend([
        Block::Table {
            id: "nested".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    blocks: vec![paragraph("inner", vec![run("nested text")])],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        },
        paragraph("move", vec![run("move this")]),
    ]);
    rows[0].cells.push(TableCell {
        blocks: vec![paragraph("next", vec![run("next cell")])],
        ..Default::default()
    });
    rows.push(TableRow {
        cant_split: Some(false),
        grid_before: 1,
        grid_after: 1,
        cells: vec![TableCell {
            blocks: vec![paragraph("below", vec![run("second row")])],
            ..Default::default()
        }],
        ..Default::default()
    });
    build_docx(
        &book,
        good,
        &BuildOptions {
            assets_dir: assets.to_owned(),
            ..Default::default()
        },
    )?;
    Ok(book)
}

#[test]
fn table_ownership_case() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let good = temp.path().join("good.docx");
    let changed = temp.path().join("changed.docx");
    let book = merged_book(&temp.path().join("assets"), &good)?;
    let xml = Package::open(&good)?.xml("word/document.xml")?;
    let doc = roxmltree::Document::parse(&xml)?;
    let moved = doc
        .descendants()
        .find(|node| node.has_tag_name("t") && node.text() == Some("move this"))
        .and_then(|node| node.ancestors().find(|p| p.has_tag_name("p")))
        .ok_or("missing movable paragraph")?
        .range();
    let next = doc
        .descendants()
        .find(|node| node.has_tag_name("t") && node.text() == Some("next cell"))
        .and_then(|node| node.ancestors().find(|p| p.has_tag_name("p")))
        .ok_or("missing following paragraph")?
        .range();
    let old = &xml[moved.start..next.start];
    let new = format!("{}{}", &xml[moved.end..next.start], &xml[moved.clone()]);
    for (old, new) in [
        (r#"<w:cantSplit w:val="true"/>"#, ""),
        (r#"<w:cantSplit w:val="false"/>"#, r#"<w:cantSplit/>"#),
        (r#"<w:vMerge w:val="restart"/>"#, ""),
        (
            r#"<w:gridSpan w:val="2"/><w:vMerge w:val="continue"/>"#,
            r#"<w:gridSpan w:val="1"/><w:vMerge w:val="continue"/>"#,
        ),
        (old, new.as_str()),
    ] {
        rewrite_part(&good, &changed, "word/document.xml", |xml| {
            assert!(xml.contains(old), "missing mutation target");
            xml.replacen(old, new, 1)
        })?;
        let report = check_docx(&changed, Some(&book))?;
        assert!(
            report.findings.iter().any(|f| f.code == "table-structure"),
            "expected a table-structure finding for {new}: {report:?}"
        );
    }
    rewrite_part(&good, &changed, "word/document.xml", |xml| {
        let old = r#"<w:vMerge w:val="continue"/></w:tcPr><w:p/>"#;
        assert!(xml.contains(old));
        xml.replace(
            old,
            r#"<w:vMerge w:val="continue"/></w:tcPr><w:p><w:pPr><w:pageBreakBefore/></w:pPr></w:p>"#,
        )
    })?;
    let Err(error) = read_docx(&changed, &temp.path().join("discarded-pagination")) else {
        return Err("expected merged continuation cell rejection".into());
    };
    assert!(error.to_string().contains("merged continuation cell"));
    Ok(())
}

#[test]
fn table_ownership_control() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let good = temp.path().join("good.docx");
    let book = merged_book(&temp.path().join("assets"), &good)?;
    let report = check_docx(&good, Some(&book))?;
    assert!(report.summary(None).ok, "{report:?}");
    let copy = read_docx(&good, &temp.path().join("extracted"))?;
    let Block::Table { rows, .. } = &copy.chapters[0].blocks[2] else {
        return Err("missing imported table".into());
    };
    assert_eq!((rows[1].grid_before, rows[1].grid_after), (1, 1));
    assert_eq!(rows[0].cells[0].row_span, Some(2));
    assert_eq!(rows[0].cant_split, Some(true));
    assert_eq!(rows[1].cant_split, Some(false));
    let Block::Table { rows: nested, .. } = &rows[0].cells[0].blocks[1] else {
        return Err("missing nested table".into());
    };
    assert_eq!(nested[0].cant_split, None);
    let legacy = serde_json::to_value(TableRow::default())?;
    assert!(legacy.get("cant_split").is_none());
    assert_eq!(serde_json::from_value::<TableRow>(legacy)?.cant_split, None);
    let changed = temp.path().join("cant-split.docx");
    for (replacement, expected) in [
        ("<w:cantSplit/>", Some(true)),
        (r#"<w:cantSplit w:val="on"/>"#, Some(true)),
        (r#"<w:cantSplit w:val="off"/>"#, Some(false)),
        ("", None),
    ] {
        rewrite_part(&good, &changed, "word/document.xml", |xml| {
            xml.replacen(r#"<w:cantSplit w:val="true"/>"#, replacement, 1)
        })?;
        let copy = read_docx(&changed, &temp.path().join("variant-assets"))?;
        let Block::Table { rows, .. } = &copy.chapters[0].blocks[2] else {
            return Err("missing imported table variant".into());
        };
        assert_eq!(rows[0].cant_split, expected);
    }
    for malformed in [
        r#"<w:cantSplit w:val="bad"/>"#,
        "<w:cantSplit/><w:cantSplit/>",
    ] {
        rewrite_part(&good, &changed, "word/document.xml", |xml| {
            xml.replacen(r#"<w:cantSplit w:val="true"/>"#, malformed, 1)
        })?;
        assert!(read_docx(&changed, &temp.path().join("invalid-assets")).is_err());
    }
    assert!(matches!(rows[0].cells[0].blocks[1], Block::Table { .. }));
    legacy_horizontal_merge(&temp.path().join("hmerge"))?;
    Ok(())
}

fn legacy_horizontal_merge(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let assets = root.join("assets");
    let (mut book, _) = fixture(&assets)?;
    let Block::Table { rows, .. } = &mut book.chapters[0].blocks[2] else {
        return Err("missing fixture table".into());
    };
    rows[0].cells.push(TableCell {
        blocks: vec![paragraph("merged", vec![run("merged heading")])],
        grid_span: Some(2),
        ..Default::default()
    });
    let good = root.join("canonical.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let xml = Package::open(&good)?.xml("word/document.xml")?;
    let document = roxmltree::Document::parse(&xml)?;
    let merged = document
        .descendants()
        .find(|n| n.has_tag_name("t") && n.text() == Some("merged heading"))
        .and_then(|n| n.ancestors().find(|p| p.has_tag_name("tc")))
        .ok_or("missing merged cell")?
        .range();
    let original = &xml[merged];
    let origin = original.replace(
        r#"<w:gridSpan w:val="2"/>"#,
        r#"<w:hMerge w:val="restart"/>"#,
    );
    assert_ne!(origin, original);
    for (case, continuation, succeeds) in [
        (
            "implicit",
            r#"<w:tc><w:tcPr><w:hMerge/></w:tcPr><w:p/></w:tc>"#,
            true,
        ),
        (
            "explicit",
            r#"<w:tc><w:tcPr><w:hMerge w:val="continue"/></w:tcPr><w:p/></w:tc>"#,
            true,
        ),
        (
            "invalid",
            r#"<w:tc><w:tcPr><w:hMerge w:val="unknown"/></w:tcPr><w:p/></w:tc>"#,
            false,
        ),
        (
            "duplicate",
            r#"<w:tc><w:tcPr><w:hMerge/><w:hMerge/></w:tcPr><w:p/></w:tc>"#,
            false,
        ),
        (
            "authored",
            r#"<w:tc><w:tcPr><w:hMerge/></w:tcPr><w:p><w:r><w:t>keep me</w:t></w:r></w:p></w:tc>"#,
            false,
        ),
        (
            "vertical",
            r#"<w:tc><w:tcPr><w:hMerge/><w:vMerge w:val="restart"/></w:tcPr><w:p/></w:tc>"#,
            false,
        ),
    ] {
        let changed = root.join(format!("{case}.docx"));
        rewrite_part(&good, &changed, "word/document.xml", |xml| {
            xml.replacen(original, &format!("{origin}{continuation}"), 1)
        })?;
        let extracted = root.join(format!("{case}-extracted"));
        let result = read_docx(&changed, &extracted);
        if !succeeds {
            assert!(result.is_err(), "{case} must refuse");
            continue;
        }
        let imported = result?;
        let Block::Table { rows, .. } = &imported.chapters[0].blocks[2] else {
            return Err("missing imported merged table".into());
        };
        assert_eq!(rows[0].cells.len(), 2);
        assert_eq!(rows[0].cells[0].grid_span, None);
        assert_eq!(rows[0].cells[1].grid_span, Some(2));
        let rendered = root.join(format!("{case}-rendered.docx"));
        build_docx(
            &imported,
            &rendered,
            &BuildOptions {
                assets_dir: extracted,
                ..Default::default()
            },
        )?;
        let rendered_xml = Package::open(&rendered)?.xml("word/document.xml")?;
        assert!(rendered_xml.contains(r#"<w:gridSpan w:val="2"/>"#));
        assert!(!rendered_xml.contains("w:hMerge"));
    }
    for (case, replacement) in [
        (
            "orphan",
            origin.replace(r#"w:val="restart""#, r#"w:val="continue""#),
        ),
        (
            "qa-legacy",
            original.replace("</w:tcPr>", r#"<w:hMerge w:val="restart"/></w:tcPr>"#),
        ),
    ] {
        let changed = root.join(format!("{case}.docx"));
        rewrite_part(&good, &changed, "word/document.xml", |xml| {
            xml.replacen(original, &replacement, 1)
        })?;
        if case == "orphan" {
            assert!(read_docx(&changed, &root.join("orphan-extracted")).is_err());
        } else {
            assert!(
                check_docx(&changed, Some(&book))?
                    .findings
                    .iter()
                    .any(|f| f.code == "table-structure")
            );
        }
    }
    Ok(())
}
