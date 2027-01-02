use super::*;

pub(super) fn check() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let good = temp.path().join("direct.docx");
    let soft = temp.path().join("changed.docx");
    // A paragraph property is not an inserted page-break block. It can
    // coexist with a section boundary and an explicit false override.
    let mut direct = BookDocument::new(SourceFormat::Docx, sha256_bytes(b"direct"), "", "en");
    let first = Block::Paragraph {
        id: "first".into(),
        runs: vec![run("FIRST")],
        style: None,
        align: None,
        rtl: false,
        page_break_before: Some(true),
    };
    let heading = Block::Heading {
        id: "heading".into(),
        level: 1,
        runs: vec![run("SECOND")],
        page_break_before: Some(true),
    };
    let following = Block::Paragraph {
        id: "following".into(),
        runs: vec![run("THIRD")],
        style: None,
        align: None,
        rtl: false,
        page_break_before: Some(false),
    };
    direct.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        blocks: vec![
            first,
            heading,
            following,
            paragraph("ordinary", vec![run("FOURTH")]),
        ],
        ..Default::default()
    });
    direct.sections = vec![
        revayat_core::DocumentSection {
            end: 1,
            ..Default::default()
        },
        revayat_core::DocumentSection {
            index: 1,
            end: 4,
            ..Default::default()
        },
    ];
    let encoded = direct.to_json()?;
    assert_eq!(encoded.matches("page_break_before").count(), 3);
    let direct = BookDocument::from_json(&encoded)?;
    build_docx(
        &direct,
        &good,
        &BuildOptions {
            toc: false,
            page_numbers: false,
            ..Default::default()
        },
    )?;
    let xml = Package::open(&good)?.xml("word/document.xml")?;
    let yes = r#"<w:pageBreakBefore w:val="1"/>"#;
    let no = r#"<w:pageBreakBefore w:val="0"/>"#;
    assert_eq!(xml.matches(yes).count(), 2);
    assert_eq!(xml.matches(no).count(), 1);
    assert!(!xml.contains(r#"w:type="page""#));
    assert!(check_docx(&good, Some(&direct))?.summary(None).ok);
    let copy = read_docx(&good, &temp.path().join("direct"))?;
    assert_eq!(copy.sections.len(), 2);
    assert_eq!(copy.sections[0].end, 1);
    let flags = copy
        .chapters
        .iter()
        .flat_map(|ch| &ch.blocks)
        .map(Block::page_break_before)
        .collect::<Vec<_>>();
    assert_eq!(flags, vec![Some(true), Some(true), Some(false), None]);
    for replacement in [
        "",
        no,
        r#"<w:pageBreakBefore w:val="invalid"/>"#,
        r#"<w:pageBreakBefore/><w:pageBreakBefore/>"#,
    ] {
        rewrite_part(&good, &soft, "word/document.xml", |xml| {
            xml.replacen(yes, replacement, 1)
        })?;
        assert!(
            !check_docx(&soft, Some(&direct))?.summary(None).ok,
            "{replacement}"
        );
        if replacement.contains("invalid") || replacement.contains("/><") {
            assert!(read_docx(&soft, &temp.path().join("invalid")).is_err());
        }
    }
    rewrite_part(&good, &soft, "word/document.xml", |xml| {
        xml.replacen(yes, "<w:pageBreakBefore/>", 1)
    })?;
    assert!(check_docx(&soft, Some(&direct))?.summary(None).ok);
    rewrite_part(&good, &soft, "word/document.xml", |xml| {
        xml.replacen("FIRST</w:t>", r#"FIRST</w:t><w:br w:type="page"/>"#, 1)
    })?;
    let Err(error) = read_docx(&soft, &temp.path().join("split")) else {
        return Err("expected pageBreakBefore split rejection".into());
    };
    assert!(error.to_string().contains("pageBreakBefore"));
    Ok(())
}
