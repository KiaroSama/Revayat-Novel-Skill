use super::*;
use revayat_core::{
    ChapterProvenance, DocumentSection, Orientation, PageGeometry, PageProvenance, SectionKind,
};

fn landscape() -> PageGeometry {
    PageGeometry {
        orientation: Orientation::Landscape,
        width_twips: 16000,
        height_twips: 10300,
        margin_inner_twips: 1540,
        margin_outer_twips: 1240,
        ..Default::default()
    }
}

#[test]
fn sections_keep_boundaries_after_paragraphs_and_tables() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = tempfile::tempdir()?;
    let assets = dir.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    let output = dir.path().join("sections.docx");
    let changed = dir.path().join("changed.docx");
    book.sections = vec![
        DocumentSection {
            end: 2,
            header_distance: 541,
            footer_distance: 692,
            gutter: 121,
            ..Default::default()
        },
        DocumentSection {
            index: 1,
            end: 3,
            kind: SectionKind::Continuous,
            ..Default::default()
        },
        DocumentSection {
            index: 2,
            end: 4,
            geometry: landscape(),
            kind: SectionKind::OddPage,
            ..Default::default()
        },
    ];
    build_docx(
        &book,
        &output,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let report = check_docx(&output, Some(&book))?;
    assert!(report.summary(None).ok, "{report:?}");
    let copy = read_docx(&output, &dir.path().join("extracted"))?;
    assert_eq!(copy.sections, book.sections);
    for (old, new) in [
        ("oddPage", "evenPage"),
        ("692", "691"),
        ("16000", "15000"),
        ("gutter=\"121\"", "gutter=\"21\""),
    ] {
        rewrite_part(&output, &changed, "word/document.xml", |xml| {
            xml.replace(old, new)
        })?;
        assert!(
            !check_docx(&changed, Some(&book))?.summary(None).ok,
            "{old}"
        );
    }
    rewrite_part(&output, &changed, "word/document.xml", |xml| {
        xml.replacen("<w:sectPr>", "<w:sectPr><w:pgNumType w:start=\"5\"/>", 1)
    })?;
    assert!(read_docx(&changed, &dir.path().join("unsupported")).is_err());
    book.sections[0].furniture.header = Some("Vol. 1 از کتاب".into());
    book.sections[0].furniture.footer_page = true;
    build_docx(
        &book,
        &changed,
        &BuildOptions {
            assets_dir: dir.path().join("assets"),
            ..Default::default()
        },
    )?;
    assert!(check_docx(&changed, Some(&book))?.summary(None).ok);
    book.sections[1].end = 1;
    assert!(book.validate().is_err());
    book.sections[1].end = 3;
    book.sections[2].end = 3;
    assert!(book.validate().is_err());
    Ok(())
}

#[test]
fn mixed_size_pdf_emits_one_break_per_page_and_round_trips()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let output = dir.path().join("pages.docx");
    let mut book = BookDocument::new(SourceFormat::Pdf, sha256_bytes(b"pdf"), "", "fa");
    let mut chapter = Chapter {
        id: "pdf".into(),
        index: 1,
        ..Default::default()
    };
    let mut origin = ChapterProvenance {
        source_sha256: book.source_sha256.clone(),
        ..Default::default()
    };
    for (page_number, geometry) in [(1, book.page_geometry), (2, landscape()), (3, landscape())] {
        if page_number > 1 {
            chapter.blocks.push(Block::PageBreak {
                id: format!("break{page_number}"),
            });
        }
        chapter.blocks.push(paragraph(
            &format!("text{page_number}"),
            vec![run("متن صفحه")],
        ));
        origin.pages.push(PageProvenance {
            page_number,
            geometry: Some(geometry),
            source_sha256: book.source_sha256.clone(),
        });
    }
    chapter.provenance = Some(origin);
    book.chapters.push(chapter);
    build_docx(
        &book,
        &output,
        &BuildOptions {
            toc: false,
            ..Default::default()
        },
    )?;
    let xml = Package::open(&output)?.xml("word/document.xml")?;
    assert_eq!(xml.matches("<w:sectPr>").count(), 2);
    assert_eq!(xml.matches("<w:br w:type=\"page\"").count(), 1);
    let report = check_docx(&output, Some(&book))?;
    assert!(report.summary(None).ok, "{report:?}");
    let copy = read_docx(&output, &dir.path().join("extracted"))?;
    assert_eq!(copy.sections[1].geometry, landscape());
    assert_eq!(copy.sections[0].end, 2);
    assert_eq!(copy.sections[1].end, 5);
    Ok(())
}

#[test]
fn explicit_page_break_survives_non_page_section_transitions()
-> Result<(), Box<dyn std::error::Error>> {
    for kind in [SectionKind::Continuous, SectionKind::NextColumn] {
        let dir = tempfile::tempdir()?;
        let output = dir.path().join("sections.docx");
        let mut book = BookDocument::new(SourceFormat::Docx, sha256_bytes(b"docx"), "", "fa");
        book.chapters.push(Chapter {
            id: "chapter".into(),
            index: 1,
            blocks: vec![
                paragraph("before", vec![run("صفحه اول")]),
                Block::PageBreak { id: "break".into() },
                paragraph("after", vec![run("صفحه دوم")]),
            ],
            ..Default::default()
        });
        book.sections = vec![
            DocumentSection {
                end: 2,
                ..Default::default()
            },
            DocumentSection {
                index: 1,
                end: 3,
                kind,
                ..Default::default()
            },
        ];
        build_docx(
            &book,
            &output,
            &BuildOptions {
                toc: false,
                ..Default::default()
            },
        )?;
        let xml = Package::open(&output)?.xml("word/document.xml")?;
        assert_eq!(xml.matches(r#"<w:br w:type="page"/>"#).count(), 1, "{kind:?}");
        assert!(!xml.contains("RevayatSectionPage"), "{kind:?}");
        assert_eq!(xml.matches("<w:sectPr>").count(), 2, "{kind:?}");
        let report = check_docx(&output, Some(&book))?;
        assert!(report.summary(None).ok, "{report:?}");
        let copy = read_docx(&output, &dir.path().join("extracted"))?;
        assert_eq!(copy.sections, book.sections);
        assert!(matches!(
            copy.chapters[0].blocks[1],
            Block::PageBreak { .. }
        ));
    }
    Ok(())
}
