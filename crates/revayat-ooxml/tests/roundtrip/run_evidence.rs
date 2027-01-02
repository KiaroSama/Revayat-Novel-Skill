use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn publication(assets: &Path, path: &Path) -> Result<BookDocument, Box<dyn std::error::Error>> {
    let (mut book, _) = fixture(assets)?;
    book.chapters[0].blocks.push(paragraph(
        "internal-link",
        vec![TextRun {
            hyperlink: Some("#head".into()),
            ..run("internal link")
        }],
    ));
    let Block::Image { caption, .. } = &mut book.chapters[0].blocks[3] else {
        return Err("missing fixture image".into());
    };
    caption.push(TextRun {
        verbatim: true,
        ..run("exact caption")
    });
    book.footnotes[0].blocks[0] = paragraph(
        "note",
        vec![TextRun {
            italic: true,
            ..run("an italic note")
        }],
    );
    build_docx(
        &book,
        path,
        &BuildOptions {
            assets_dir: assets.to_owned(),
            ..Default::default()
        },
    )?;
    Ok(book)
}

#[test]
fn run_evidence_case() -> TestResult {
    let temp = tempfile::tempdir()?;
    let good = temp.path().join("good.docx");
    let bad = temp.path().join("modified.docx");
    let book = publication(&temp.path().join("assets"), &good)?;
    let xml = Package::open(&good)?.xml("word/document.xml")?;
    let document = roxmltree::Document::parse(&xml)?;
    let external = document
        .descendants()
        .find(|node| {
            node.has_tag_name("hyperlink")
                && node
                    .descendants()
                    .any(|sub| sub.has_tag_name("t") && sub.text() == Some("Alice"))
        })
        .ok_or("missing external hyperlink")?;
    let wrapper = &xml[external.range()];
    let content = wrapper
        .split_once('>')
        .and_then(|(_, body)| body.strip_suffix("</w:hyperlink>"))
        .ok_or("missing hyperlink payload")?;
    let anchor = |id: &str| {
        format!(
            r#"w:anchor="Revayat_{}""#,
            &sha256_bytes(id.as_bytes())[..30]
        )
    };
    let from = anchor("head");
    let to = anchor("p1");
    for (part, from, to, code) in [
        (
            "word/document.xml",
            "<w:i/><w:iCs/>",
            "",
            "publication-emphasis",
        ),
        (
            "word/document.xml",
            wrapper,
            content,
            "publication-hyperlink",
        ),
        (
            "word/document.xml",
            from.as_str(),
            to.as_str(),
            "publication-hyperlink",
        ),
        (
            "word/document.xml",
            r#"<w:rStyle w:val="RevayatVerbatim"/>"#,
            "",
            "publication-emphasis",
        ),
        (
            "word/footnotes.xml",
            "<w:i/><w:iCs/>",
            "",
            "publication-emphasis",
        ),
    ] {
        rewrite_part(&good, &bad, part, |xml| {
            assert!(xml.contains(from));
            xml.replace(from, to)
        })?;
        let report = check_docx(&bad, Some(&book))?;
        assert!(
            report.findings.iter().any(|f| f.code == code),
            "{code} in {part}: {report:?}"
        );
    }
    Ok(())
}

#[test]
fn run_evidence_control() -> TestResult {
    let temp = tempfile::tempdir()?;
    let good = temp.path().join("good.docx");
    let split = temp.path().join("split.docx");
    let book = publication(&temp.path().join("assets"), &good)?;
    let xml = Package::open(&good)?.xml("word/document.xml")?;
    let document = roxmltree::Document::parse(&xml)?;
    let span = document
        .descendants()
        .find(|n| n.has_tag_name("t") && n.text() == Some("Alice"))
        .and_then(|n| n.parent_element())
        .ok_or("missing styled run")?
        .range();
    let original = xml[span.clone()].to_owned();
    let replacement = format!(
        "{}{}",
        original.replace("Alice", "Al"),
        original.replace("Alice", "ice")
    );
    rewrite_part(&good, &split, "word/document.xml", |mut xml| {
        xml.replace_range(span, &replacement);
        xml
    })?;
    for output in [&good, &split] {
        let report = check_docx(output, Some(&book))?;
        assert!(report.summary(None).ok, "{report:?}");
    }
    Ok(())
}

#[test]
fn captioned_image_keeps_next_without_chaining_caption_or_uncaptioned_image() -> TestResult {
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, image_bytes) = fixture(&assets)?;
    let Block::Image { caption, .. } = &mut book.chapters[0].blocks[3] else {
        return Err("missing fixture image".into());
    };
    caption.push(run("caption marker"));
    book.chapters[0].blocks.extend([
        paragraph("after-caption", vec![run("following prose")]),
        Block::Image {
            id: "uncaptioned".into(),
            asset_id: "asset1".into(),
            width_emu: 130_000,
            height_emu: 70_000,
            caption: vec![],
        },
    ]);
    let good = temp.path().join("good.docx");
    let bad = temp.path().join("mutated.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let mut package = Package::open(&good)?;
    let xml = package.xml("word/document.xml")?;
    let document = roxmltree::Document::parse(&xml)?;
    let pictures: Vec<_> = document
        .descendants()
        .filter(|p| p.has_tag_name((W, "p")))
        .filter(|p| p.descendants().any(|n| n.has_tag_name((W, "drawing"))))
        .collect();
    assert_eq!(pictures.len(), 2);
    let [first, last] = [pictures[0], pictures[1]];
    let keep_next = |p: roxmltree::Node<'_, '_>| {
        p.children()
            .find(|n| n.has_tag_name((W, "pPr")))
            .is_some_and(|pr| {
                pr.children().any(|n| {
                    n.has_tag_name((W, "keepNext"))
                        && !matches!(n.attribute((W, "val")), Some("0" | "false" | "off"))
                })
            })
    };
    let caption = first.next_sibling_element().ok_or("missing caption")?;
    let following = caption.next_sibling_element().ok_or("missing prose")?;
    assert!(
        caption
            .descendants()
            .any(|n| n.text() == Some("caption marker"))
    );
    assert!(
        following
            .descendants()
            .any(|n| n.text() == Some("following prose"))
    );
    assert!(keep_next(first));
    assert!(!keep_next(caption) && !keep_next(following) && !keep_next(last));
    for picture in pictures {
        let extent = picture
            .descendants()
            .find(|n| n.has_tag_name((WP, "extent")))
            .ok_or("missing extent")?;
        assert_eq!(extent.attribute("cx"), Some("130000"));
        assert_eq!(extent.attribute("cy"), Some("70000"));
        assert!(
            picture
                .descendants()
                .any(|n| n.has_tag_name((W, "bookmarkStart")))
        );
        assert!(picture.descendants().any(|n| n.has_tag_name((W, "bidi"))));
    }
    let media: Vec<_> = package
        .names()
        .filter(|name| name.starts_with("word/media/"))
        .map(str::to_owned)
        .collect();
    assert_eq!(media.len(), 1);
    assert_eq!(package.read(&media[0])?, image_bytes);
    assert!(check_docx(&good, Some(&book))?.summary(None).ok);

    let range = first.range();
    for replacement in [
        "",
        r#"<w:keepNext w:val="0"/>"#,
        r#"<w:keepNext w:val="false"/>"#,
    ] {
        rewrite_part(&good, &bad, "word/document.xml", |mut body| {
            let paragraph_xml = body[range.clone()].replace("<w:keepNext/>", replacement);
            body.replace_range(range.clone(), &paragraph_xml);
            body
        })?;
        let checked = check_docx(&bad, Some(&book))?;
        assert!(
            checked
                .findings
                .iter()
                .any(|f| f.code == "publication-caption-flow")
        );
        // Generic document inspection and input import must not require the renderer's property.
        assert!(
            !check_docx(&bad, None)?
                .findings
                .iter()
                .any(|f| f.code == "publication-caption-flow")
        );
        let copy = read_docx(&bad, &temp.path().join("recovered"))?;
        assert!(copy.chapters.iter().flat_map(|c| &c.blocks).any(|b| {
            matches!(b, Block::Image { caption, .. }
                if caption.iter().any(|run| run.text.contains("caption marker")))
        }));
    }
    Ok(())
}
