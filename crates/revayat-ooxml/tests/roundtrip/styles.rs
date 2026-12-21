use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const NATIVE_STYLES: &str = r#"
<w:style w:type="paragraph" w:styleId="NativeBase"><w:rPr><w:i/><w:iCs/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="NativeDerived"><w:basedOn w:val="NativeBase"/></w:style>
<w:style w:type="character" w:styleId="NativeCharBase"><w:rPr><w:b/><w:bCs/></w:rPr></w:style>
<w:style w:type="character" w:styleId="NativeChar"><w:basedOn w:val="NativeCharBase"/></w:style>
"#;

fn emphasis(book: &BookDocument, words: &str) -> Vec<(char, bool, bool, bool)> {
    book.chapters
        .iter()
        .flat_map(|chapter| &chapter.blocks)
        .find(|block| {
            block
                .runs()
                .iter()
                .map(|run| run.text.as_str())
                .collect::<String>()
                .contains(words)
        })
        .into_iter()
        .flat_map(Block::runs)
        .flat_map(|run| {
            run.text
                .chars()
                .filter(|c| c.is_alphabetic())
                .map(|c| (c, run.bold, run.italic, run.underline))
        })
        .collect()
}

#[test]
fn word_styles_case() -> TestResult {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    let mut styled = paragraph("native-style", vec![run("Latin فارسی")]);
    if let Block::Paragraph { style, .. } = &mut styled {
        *style = Some("NativeDerived".into());
    }
    book.chapters[0].blocks.push(styled);
    book.chapters[0]
        .blocks
        .push(paragraph("defaults", vec![run("default text")]));
    let original = temp.path().join("original.docx");
    let styled = temp.path().join("styled.docx");
    let native = temp.path().join("native.docx");
    build_docx(
        &book,
        &original,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    rewrite_part(&original, &styled, "word/styles.xml", |xml| {
        xml.replace("</w:styles>", &format!("{NATIVE_STYLES}</w:styles>"))
            .replacen(
                "</w:rPr></w:rPrDefault>",
                r#"<w:u w:val="single"/></w:rPr></w:rPrDefault>"#,
                1,
            )
    })?;
    let xml = Package::open(&styled)?.xml("word/document.xml")?;
    let document = roxmltree::Document::parse(&xml)?;
    let range = document
        .descendants()
        .find(|n| n.has_tag_name("t") && n.text() == Some("Latin فارسی"))
        .and_then(|node| node.parent_element())
        .ok_or("missing native style run")?
        .range();
    rewrite_part(&styled, &native, "word/document.xml", |mut xml| {
        xml.replace_range(range, r#"<w:r><w:rPr><w:rStyle w:val="NativeChar"/><w:bCs w:val="0"/><w:iCs w:val="false"/></w:rPr><w:t>Latin فارسی</w:t></w:r>"#);
        xml
    })?;
    let extracted = temp.path().join("extracted");
    let imported = read_docx(&native, &extracted)?;
    let expected: Vec<_> = "Latin"
        .chars()
        .map(|c| (c, true, true, true))
        .chain("فارسی".chars().map(|c| (c, false, false, true)))
        .collect();
    assert_eq!(emphasis(&imported, "Latin فارسی"), expected);
    assert!(
        emphasis(&imported, "default text")
            .iter()
            .all(|&(_, bold, italic, underline)| !bold && !italic && underline)
    );
    let roundtripped = temp.path().join("roundtripped.docx");
    build_docx(
        &imported,
        &roundtripped,
        &BuildOptions {
            assets_dir: extracted,
            ..Default::default()
        },
    )?;
    let copy = read_docx(&roundtripped, &temp.path().join("copied"))?;
    assert_eq!(emphasis(&copy, "Latin فارسی"), expected);
    rewrite_part(&native, &original, "word/styles.xml", |xml| {
        let start = r#"<w:style w:type="paragraph" w:styleId="NativeBase">"#;
        assert!(xml.contains(start));
        xml.replace(
            start,
            &format!(r#"{start}<w:basedOn w:val="NativeDerived"/>"#),
        )
    })?;
    let refused_assets = temp.path().join("refused");
    assert!(read_docx(&original, &refused_assets).is_err_and(|e| e.to_string().contains("cyclic")));
    assert!(!refused_assets.exists());
    Ok(())
}

#[test]
fn word_styles_control() -> TestResult {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    book.chapters[0]
        .blocks
        .push(paragraph("plain", vec![run("plain text")]));
    let output = temp.path().join("unstyled.docx");
    build_docx(
        &book,
        &output,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let imported = read_docx(&output, &temp.path().join("extracted"))?;
    assert_eq!(
        emphasis(&imported, "plain text"),
        "plaintext"
            .chars()
            .map(|c| (c, false, false, false))
            .collect::<Vec<_>>()
    );
    Ok(())
}
