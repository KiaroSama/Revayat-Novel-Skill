use super::*;
type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn word_containers_case() -> TestResult {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    let Block::Image { caption, .. } = &mut book.chapters[0].blocks[3] else {
        return Err("missing fixture image".into());
    };
    caption.push(run("caption text"));
    let good = temp.path().join("good.docx");
    let bad = temp.path().join("bad.docx");
    let target = temp.path().join("output");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let xml = Package::open(&good)?.xml("word/document.xml")?;
    let doc = roxmltree::Document::parse(&xml)?;
    for (tag, sibling) in [
        ("r", ""),
        ("tr", "<w:tr><w:tc><w:p/></w:tc></w:tr>"),
        ("tc", "<w:tc><w:p/></w:tc>"),
    ] {
        let element = doc
            .descendants()
            .find(|node| {
                node.has_tag_name(tag)
                    && (tag != "r"
                        || node
                            .descendants()
                            .any(|text| text.text() == Some("caption text")))
            })
            .ok_or("missing fixture element")?;
        let range = element.range();
        let wrapped = format!(
            "<w:sdt><w:sdtContent>{}</w:sdtContent></w:sdt>{sibling}",
            &xml[range.clone()]
        );
        rewrite_part(&good, &bad, "word/document.xml", |xml| {
            let mut xml = xml;
            xml.replace_range(range, &wrapped);
            xml
        })?;
        let result = read_docx(&bad, &target);
        assert!(
            matches!(result, Err(revayat_ooxml::OoxmlError::Unsupported(_))),
            "expected unsupported {tag} wrapper"
        );
        assert!(!target.exists(), "{tag} wrapper published assets");
    }
    Ok(())
}

#[test]
fn word_containers_control() -> TestResult {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    let [.., Block::Table { rows, .. }, Block::Image { caption, .. }] =
        book.chapters[0].blocks.as_mut_slice()
    else {
        return Err("missing fixture table and image".into());
    };
    caption.push(run("caption text"));
    rows[0].grid_before = 1;
    rows[0].grid_after = 1;
    rows[0].cells[0].blocks.push(Block::Table {
        id: "nested".into(),
        rows: vec![TableRow {
            cells: vec![TableCell {
                blocks: vec![paragraph("nested-cell", vec![run("nested text")])],
                ..Default::default()
            }],
            ..Default::default()
        }],
    });
    let good = temp.path().join("good.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let copy = read_docx(&good, &temp.path().join("output"))?;
    let [.., Block::Table { rows, .. }, Block::Image { caption, .. }] =
        copy.chapters[0].blocks.as_slice()
    else {
        return Err("missing recovered table and image".into());
    };
    assert_eq!((rows[0].grid_before, rows[0].grid_after), (1, 1));
    assert!(rows[0].header);
    assert!(rows[0].cells[0].blocks.iter().any(|block| {
        matches!(block, Block::Table { rows, .. }
            if rows[0].cells[0].blocks[0].runs()[0].text == "nested text")
    }));
    assert_eq!(caption[0].text, "caption text");
    Ok(())
}

#[test]
fn invalid_package_edges_cannot_publish_partial_assets() -> TestResult {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let assets = root.join("original");
    let (book, _) = fixture(&assets)?;
    let good = root.join("good.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let bad = root.join("bad.docx");
    let target = root.join("output");
    let document = "word/document.xml";
    let rels = "word/_rels/document.xml.rels";
    for (part, before, after) in [
        ("[Content_Types].xml", "PartName=\"/", "PartName=\""),
        ("_rels/.rels", "/officeDocument\"", "/missing\""),
        (
            document,
            "<w:body>",
            "<w:body><w:bookmarkStart w:name=\"stray\"/>",
        ),
        (document, "w:body", "w:missing"),
        (document, "w:pgSz w:w=\"", "w:pgSz w:w=\"x"),
        (document, "w:pgMar w:top=", "w:pgMar w:absent="),
        (document, "wp:extent", "wp:noSize"),
        (document, "wp:extent cx=\"", "wp:extent cx=\"-"),
        (document, "a:blip ", "a:missing "),
        (document, "r:embed=\"", "r:embed=\"not-"),
        (document, "w:hyperlink r:id=\"", "w:hyperlink r:id=\"bad-"),
        (
            document,
            "w:hyperlink r:id=\"",
            "w:hyperlink w:anchor=\"bad-",
        ),
        (
            document,
            "footnoteReference w:id=\"",
            "footnoteReference w:id=\"99",
        ),
        (rels, "/footnotes\"", "/lostNotes\""),
        (rels, "/image\"", "/unknown\""),
        (rels, "media/original.png", "../../other.png"),
    ] {
        rewrite_part(&good, &bad, part, |s| {
            assert!(s.contains(before), "fixture changed: {before}");
            s.replace(before, after)
        })?;
        let result = read_docx(&bad, &target);
        assert!(
            result.is_err(),
            "accepted altered {part} {before} -> {after}"
        );
        assert!(!target.exists(), "early write on {part} {before}");
    }
    let recovered = read_docx(&good, &target)?;
    assert_eq!(recovered.assets.len(), 1);
    let asset = target.join(&recovered.assets[0].rel_path);
    fs::write(&asset, b"existing user file")?;
    assert!(read_docx(&good, &target).is_err());
    assert_eq!(fs::read(&asset)?, b"existing user file");
    Ok(())
}

#[test]
fn missing_metadata_uses_filename_and_bad_font_links_fail_qa() -> TestResult {
    let dir = tempfile::tempdir()?;
    let assets = dir.path().join("assets");
    let (book, _) = fixture(&assets)?;
    let good = dir.path().join("source.docx");
    let changed = dir.path().join("fallback.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    rewrite_part(&good, &changed, "_rels/.rels", |s| {
        s.replace("metadata/core-properties", "metadata/other")
    })?;
    let recovered = read_docx(&changed, &dir.path().join("other"))?;
    assert_eq!(
        (recovered.title.as_str(), recovered.language.as_str()),
        ("fallback", "und")
    );
    for (before, after) in [
        ("embedRegular", "missingRegular"),
        ("r:id=\"rId1\"", "r:id=\"rId999\""),
        ("r:id=\"rId1\"", "r:id=\"rId2\""),
    ] {
        rewrite_part(&good, &changed, "word/fontTable.xml", |s| {
            s.replace(before, after)
        })?;
        let report = check_docx(&changed, Some(&book))?;
        assert!(
            !report.summary(None).ok,
            "accepted altered font reference {after}"
        );
    }
    Ok(())
}

#[test]
fn invalid_xml_encoding_and_ambiguous_opc_names_fail_before_intake() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("invalid.docx");
    for duplicate in [false, true] {
        let mut zip = ZipWriter::new(fs::File::create(&path)?);
        zip.start_file("word/document.xml", SimpleFileOptions::default())?;
        zip.write_all(&[0xff, 0xfe, 0x3c])?;
        if duplicate {
            zip.start_file("Word/DOCUMENT.XML", SimpleFileOptions::default())?;
        }
        zip.finish()?;
        if duplicate {
            assert!(Package::open(&path).is_err());
        } else {
            assert!(Package::open(&path)?.xml("word/document.xml").is_err());
        }
    }
    Ok(())
}
