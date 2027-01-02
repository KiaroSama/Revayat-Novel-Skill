use super::*;

const NATIVE_NUMBERING: &str = r#"
<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
    <w:abstractNum w:abstractNumId="3">
        <w:multiLevelType w:val="multilevel"/>
        <w:lvl w:ilvl="0"><w:start w:val="4"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
        <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%2."/></w:lvl>
    </w:abstractNum>
    <w:num w:numId="101"><w:abstractNumId w:val="3"/></w:num>
    <w:num w:numId="102"><w:abstractNumId w:val="3"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="9"/></w:lvlOverride></w:num>
</w:numbering>"#;

fn labels(book: &BookDocument) -> Vec<ListStyle> {
    book.chapters
        .iter()
        .flat_map(|ch| &ch.blocks)
        .filter_map(|block| match block {
            Block::Paragraph {
                style: Some(style), ..
            } => ListStyle::from_style(style),
            _ => None,
        })
        .collect()
}

fn source_book(
    path: &Path,
    assets: &Path,
    styles: &[ListStyle],
) -> Result<BookDocument, Box<dyn std::error::Error>> {
    let (mut book, _) = fixture(assets)?;
    for (index, style) in styles.iter().enumerate() {
        book.chapters[0].blocks.push(Block::Paragraph {
            page_break_before: None,
            id: format!("native-list-{index}"),
            runs: vec![run("numbered text")],
            style: Some(style.paragraph_style()),
            align: None,
            rtl: true,
        });
    }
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
fn word_numbering_case() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let source = root.join("source.docx");
    let numbered = root.join("numbered.docx");
    let native = root.join("native.docx");
    let rows = [
        (101, 1, 4),
        (101, 2, 1),
        (101, 2, 2),
        (101, 1, 5),
        (101, 2, 1),
        (102, 1, 9),
        (101, 1, 6),
        (102, 1, 10),
    ];
    let expected: Vec<_> = rows
        .iter()
        .map(|&(_, level, ordinal)| ListStyle {
            level,
            label: ListLabel::Number(ordinal),
        })
        .collect();
    source_book(&source, &root.join("assets"), &expected)?;
    rewrite_part(&source, &numbered, "word/numbering.xml", |_| {
        NATIVE_NUMBERING.into()
    })?;
    rewrite_part(&numbered, &native, "word/document.xml", |mut xml| {
        for (index, ((id, _, _), style)) in rows.iter().zip(&expected).enumerate() {
            let old_id = format!(r#"<w:numId w:val="{}"/>"#, index + 1);
            assert!(xml.contains(&old_id));
            xml = xml
                .replace(&old_id, &format!(r#"<w:numId w:val="{id}"/>"#))
                .replace(&style.paragraph_style(), "ListParagraph");
        }
        assert!(!xml.contains("RevayatList-"));
        xml
    })?;
    let extracted = root.join("extracted");
    let imported = read_docx(&native, &extracted)?;
    assert_eq!(labels(&imported), expected);
    let exported = root.join("exported.docx");
    build_docx(
        &imported,
        &exported,
        &BuildOptions {
            assets_dir: extracted,
            ..Default::default()
        },
    )?;
    let report = check_docx(&exported, Some(&imported))?;
    assert!(report.summary(None).ok, "{report:?}");
    let rerun = read_docx(&exported, &root.join("rerun"))?;
    assert_eq!(labels(&rerun), expected);
    let changed = root.join("changed.docx");
    rewrite_part(&exported, &changed, "word/document.xml", |xml| {
        let num_pr = r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>"#;
        assert!(xml.contains(num_pr));
        xml.replacen(num_pr, "", 1)
    })?;
    let report = check_docx(&changed, Some(&imported))?;
    assert!(
        report.findings.iter().any(|f| f.code == "publication-text"),
        "deleting only numPr passed QA: {report:?}"
    );
    rewrite_part(&native, &changed, "word/numbering.xml", |xml| {
        xml.replacen(r#"w:val="decimal""#, r#"w:val="lowerRoman""#, 1)
    })?;
    let refused_assets = root.join("refused");
    assert!(matches!(
        read_docx(&changed, &refused_assets),
        Err(revayat_ooxml::OoxmlError::Unsupported(ref detail)) if detail.contains("numbering") && detail.contains("paragraph")
    ));
    assert!(!refused_assets.exists());
    Ok(())
}

#[test]
fn word_numbering_control() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("continuation.docx");
    let expected = [
        ListStyle {
            level: 2,
            label: ListLabel::Bullet,
        },
        ListStyle {
            level: 2,
            label: ListLabel::Continuation,
        },
    ];
    let book = source_book(&path, &temp.path().join("assets"), &expected)?;
    assert!(check_docx(&path, Some(&book))?.summary(None).ok);
    let imported = read_docx(&path, &temp.path().join("extracted"))?;
    assert_eq!(labels(&imported), expected);
    Ok(())
}
