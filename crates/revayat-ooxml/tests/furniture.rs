use std::{fs::File, io::Write, path::Path};

use revayat_core::{
    Block, BookDocument, Chapter, DocumentSection, Furniture, SourceFormat, TextRun, sha256_bytes,
};
use revayat_ooxml::{BuildOptions, OoxmlError, Package, build_docx, check_docx, read_docx};
use zip::{ZipWriter, write::SimpleFileOptions};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn fixture() -> BookDocument {
    let mut book = BookDocument::new(SourceFormat::Docx, sha256_bytes(b"fixture"), "کتاب", "fa");
    let blocks = ["متن یکم", "متن دوم", "متن سوم"]
        .into_iter()
        .enumerate()
        .map(|(i, text)| Block::Paragraph {
            page_break_before: None,
            id: format!("b{i}"),
            runs: vec![TextRun {
                text: text.into(),
                ..Default::default()
            }],
            rtl: true,
            align: None,
            style: None,
        })
        .collect();
    book.chapters.push(Chapter {
        id: "c1".into(),
        index: 1,
        blocks,
        ..Default::default()
    });
    book.sections = vec![
        DocumentSection {
            index: 0,
            end: 1,
            geometry: book.page_geometry,
            furniture: Furniture {
                header: Some("عنوان\tسربرگ\nسطر دوم".into()),
                footer: Some("شمارهٔ صفحه: ".into()),
                footer_page: true,
                ..Default::default()
            },
            ..Default::default()
        },
        DocumentSection {
            index: 1,
            end: 2,
            geometry: book.page_geometry,
            ..Default::default()
        },
        DocumentSection {
            index: 2,
            end: 3,
            geometry: book.page_geometry,
            furniture: Furniture {
                header: Some(String::new()),
                footer: Some(String::new()),
                header_page: false,
                footer_page: false,
            },
            ..Default::default()
        },
    ];
    book
}

fn build(book: &BookDocument, path: &Path) -> Result<(), OoxmlError> {
    build_docx(
        book,
        path,
        &BuildOptions {
            toc: false,
            page_numbers: false,
            ..Default::default()
        },
    )?;
    Ok(())
}

fn replace_xml(
    source: &Path,
    destination: &Path,
    part: &str,
    transform: impl FnOnce(String) -> String,
) -> TestResult {
    let mut input = Package::open(source)?;
    let names: Vec<_> = input.names().map(str::to_owned).collect();
    assert!(input.contains(part));
    let modified = transform(input.xml(part)?);
    let mut output = ZipWriter::new(File::create(destination)?);
    for name in names {
        output.start_file(&name, SimpleFileOptions::default())?;
        if name == part {
            output.write_all(modified.as_bytes())?;
        } else {
            output.write_all(&input.read(&name)?)?;
        }
    }
    output.finish()?;
    Ok(())
}

#[test]
fn section_options_case() -> TestResult {
    let dir = tempfile::tempdir()?;
    let book = fixture();
    let path = dir.path().join("existing.docx");
    build(&book, &path)?;
    let before = std::fs::read(&path)?;
    let missing_dir = dir.path().join("new-output");
    for (header, footer, lane) in [
        (Some("conflicting header".into()), None, "header"),
        (None, Some("conflicting footer".into()), "footer"),
    ] {
        let options = BuildOptions {
            header,
            footer,
            ..Default::default()
        };
        for output in [&path, &missing_dir.join("book.docx")] {
            let result = build_docx(&book, output, &options);
            assert!(
                matches!(result, Err(OoxmlError::Unsupported(ref detail)) if detail.contains(lane)),
                "expected early refusal for {lane}"
            );
            assert_eq!(std::fs::read(&path)?, before);
            assert!(!missing_dir.exists());
        }
    }
    Ok(())
}

#[test]
fn section_options_control() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut book = fixture();
    let output = dir.path().join("book.docx");
    let existing = &book.sections[0].furniture;
    build_docx(
        &book,
        &output,
        &BuildOptions {
            header: existing.header.clone(),
            footer: existing.footer.clone(),
            ..Default::default()
        },
    )?;
    assert!(check_docx(&output, Some(&book))?.summary(None).ok);
    book.sections.clear();
    build_docx(
        &book,
        &output,
        &BuildOptions {
            header: Some("new header".into()),
            footer: Some("new footer".into()),
            page_numbers: false,
            ..Default::default()
        },
    )?;
    let copy = read_docx(&output, &dir.path().join("assets"))?;
    assert_eq!(
        copy.sections[0].furniture.header.as_deref(),
        Some("new header")
    );
    assert_eq!(
        copy.sections[0].furniture.footer.as_deref(),
        Some("new footer")
    );
    assert!(!copy.sections[0].furniture.footer_page);
    Ok(())
}

#[test]
fn running_parts_roundtrip_authored_controls_and_distinguish_inherited_and_blank_lanes()
-> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("furniture.docx");
    let book = fixture();
    build(&book, &path)?;
    let mut package = Package::open(&path)?;
    assert!(package.contains("word/header1.xml"));
    assert!(!package.contains("word/header2.xml"));
    assert!(!package.contains("word/footer2.xml"));
    assert!(package.contains("word/header3.xml"));
    let header = package.xml("word/header1.xml")?;
    assert!(header.contains("<w:tab/>") && header.contains("<w:br/>"));
    assert!(package.xml("word/footer1.xml")?.contains(" PAGE "));
    let report = check_docx(&path, Some(&book))?;
    assert!(report.findings.is_empty(), "{:?}", report.findings);
    let imported = read_docx(&path, &dir.path().join("assets"))?;
    assert_eq!(
        imported
            .sections
            .iter()
            .map(|s| &s.furniture)
            .collect::<Vec<_>>(),
        book.sections
            .iter()
            .map(|s| &s.furniture)
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn complex_page_field_keeps_authored_text_and_ignores_its_cached_value() -> TestResult {
    let dir = tempfile::tempdir()?;
    let original = dir.path().join("initial.docx");
    let complex = dir.path().join("complex.docx");
    let rebuilt = dir.path().join("rebuilt.docx");
    build(&fixture(), &original)?;
    replace_xml(&original, &complex, "word/footer1.xml", |_| {
        format!(
            r#"<w:ftr xmlns:w="{W}"><w:p><w:r><w:t>شماره</w:t><w:tab/><w:noBreakHyphen/><w:cr/><w:t>پایان </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PA</w:instrText></w:r><w:r><w:instrText xml:space="preserve">GE \* MERGEFORMAT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>589</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#,
        )
    })?;
    let imported = read_docx(&complex, &dir.path().join("assets"))?;
    let lane = &imported.sections[0].furniture;
    assert!(lane.footer_page);
    assert_eq!(lane.footer.as_deref(), Some("شماره\t\u{2011}\nپایان "));
    build(&imported, &rebuilt)?;
    let text = Package::open(&rebuilt)?.xml("word/footer1.xml")?;
    assert!(text.contains(" PAGE "));
    assert!(!text.contains("589"));
    assert_eq!(
        read_docx(&rebuilt, &dir.path().join("rebuilt-assets"))?.sections[0].furniture,
        *lane
    );
    Ok(())
}

#[test]
fn intake_refuses_furniture_that_cannot_roundtrip_and_qa_detects_changed_text() -> TestResult {
    let dir = tempfile::tempdir()?;
    let book = fixture();
    let original = dir.path().join("initial.docx");
    build(&book, &original)?;
    for (name, payload) in [
        ("date", r#"<w:fldSimple w:instr=" DATE "/>"#),
        (
            "page-prefix",
            r#"<w:fldSimple w:instr=" PAGE "/><w:r><w:t>authored suffix</w:t></w:r>"#,
        ),
        (
            "unfinished",
            r#"<w:r><w:fldChar w:fldCharType="begin"/><w:instrText>PAGE</w:instrText></w:r>"#,
        ),
        ("unsupported", r#"<w:r><w:drawing/></w:r>"#),
        (
            "paragraph-pagination",
            r#"<w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>text</w:t></w:r>"#,
        ),
    ] {
        let changed = dir.path().join(format!("{name}.docx"));
        replace_xml(&original, &changed, "word/footer1.xml", |_| {
            format!(r#"<w:ftr xmlns:w="{W}"><w:p>{payload}</w:p></w:ftr>"#)
        })?;
        assert!(
            matches!(
                read_docx(&changed, &dir.path().join("rejected-assets")),
                Err(OoxmlError::Unsupported(_))
            ),
            "{name}"
        );
    }
    let variant = dir.path().join("first-page.docx");
    replace_xml(&original, &variant, "word/document.xml", |xml| {
        xml.replacen(
            r#"<w:headerReference w:type="default""#,
            r#"<w:headerReference w:type="first""#,
            1,
        )
    })?;
    assert!(matches!(
        read_docx(&variant, &dir.path().join("rejected-assets")),
        Err(OoxmlError::Unsupported(_))
    ));

    let changed = dir.path().join("wrong-headers.docx");
    replace_xml(&original, &changed, "word/header1.xml", |xml| {
        xml.replace("سربرگ", "نوشتهٔ دیگر")
    })?;
    assert_eq!(
        read_docx(&changed, &dir.path().join("changed-assets"))?.sections[0]
            .furniture
            .header
            .as_deref(),
        Some("عنوان\tنوشتهٔ دیگر\nسطر دوم")
    );
    let report = check_docx(&changed, Some(&book))?;
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.severity == revayat_core::Severity::Error)
    );
    Ok(())
}
