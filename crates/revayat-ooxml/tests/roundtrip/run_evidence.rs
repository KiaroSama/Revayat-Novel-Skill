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
