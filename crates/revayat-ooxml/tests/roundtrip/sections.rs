use super::*;
use revayat_core::{
    ChapterProvenance, DocumentSection, Orientation, PageGeometry, PageNumberFormat, PageNumbering,
    PageProvenance, SectionKind,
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
    let historical_json = book.to_json()?;
    assert!(!historical_json.contains("page_numbering"));
    assert_eq!(
        BookDocument::from_json(&historical_json)?.to_json()?,
        historical_json
    );
    // A normal Roman front matter and decimal restart is valid input. Inject
    // authored numbering into an otherwise valid source package.
    let front = r#"<w:pgNumType w:fmt="lowerRoman" w:start="5"/>"#;
    let body = r#"<w:pgNumType w:fmt="decimal" w:start="1"/>"#;
    rewrite_part(&output, &changed, "word/document.xml", |xml| {
        xml.replacen(
            r#"w:gutter="121"/><w:bidi"#,
            &format!(r#"w:gutter="121"/>{front}<w:bidi"#),
            1,
        )
        .replacen(
            r#"w:gutter="0"/><w:bidi"#,
            &format!(r#"w:gutter="0"/>{body}<w:bidi"#),
            1,
        )
    })?;
    let authored = read_docx(&changed, &dir.path().join("numbered-source"))?;
    assert_eq!(
        authored.sections[0].page_numbering,
        Some(PageNumbering {
            format: PageNumberFormat::LowerRoman,
            start: Some(5),
        })
    );
    assert_eq!(
        authored.sections[1].page_numbering,
        Some(PageNumbering {
            format: PageNumberFormat::Decimal,
            start: Some(1),
        })
    );
    assert!(authored.sections[2].page_numbering.is_none());
    // The default decimal setting is semantically identical to omission and
    // must retain the historical serialized section representation.
    rewrite_part(&output, &changed, "word/document.xml", |xml| {
        xml.replacen(
            r#"w:gutter="121"/><w:bidi"#,
            r#"w:gutter="121"/><w:pgNumType w:fmt="decimal"/><w:bidi"#,
            1,
        )
    })?;
    let default = read_docx(&changed, &dir.path().join("default-numbering"))?;
    assert_eq!(default.sections[0], book.sections[0]);

    for bad in [
        r#"<w:pgNumType w:start="-1"/>"#,
        r#"<w:pgNumType w:start="2147483648"/>"#,
        r#"<w:pgNumType w:start="1.5"/>"#,
        r#"<w:pgNumType w:fmt="lowerLetter"/>"#,
        r#"<w:pgNumType w:chapStyle="1"/>"#,
        r#"<w:pgNumType w:chapSep="hyphen"/>"#,
        r#"<w:pgNumType w:fmt="decimal"/><w:pgNumType w:fmt="decimal"/>"#,
        r#"<w:pgNumType><w:foo/></w:pgNumType>"#,
        r#"<w:pgNumType fmt="decimal"/>"#,
    ] {
        rewrite_part(&output, &changed, "word/document.xml", |xml| {
            xml.replacen(
                r#"w:gutter="121"/><w:bidi"#,
                &format!(r#"w:gutter="121"/>{bad}<w:bidi"#),
                1,
            )
        })?;
        assert!(
            read_docx(&changed, &dir.path().join("unsupported")).is_err(),
            "{bad}"
        );
    }
    book.sections[0].page_numbering = authored.sections[0].page_numbering;
    book.sections[1].page_numbering = authored.sections[1].page_numbering;
    book.sections[2].page_numbering = Some(PageNumbering {
        format: PageNumberFormat::UpperRoman,
        start: Some(0),
    });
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
    let numbered = read_docx(&changed, &dir.path().join("numbered-round-trip"))?;
    assert_eq!(
        numbered
            .sections
            .iter()
            .map(|s| s.page_numbering)
            .collect::<Vec<_>>(),
        book.sections
            .iter()
            .map(|s| s.page_numbering)
            .collect::<Vec<_>>()
    );
    let numbered_xml = Package::open(&changed)?.xml("word/document.xml")?;
    assert!(numbered_xml.contains(front));
    assert!(numbered_xml.contains(body));
    assert!(numbered_xml.contains(r#"<w:pgNumType w:fmt="upperRoman" w:start="0"/>"#));
    let tampered = dir.path().join("numbering-tampered.docx");
    for (old, new) in [
        (front, ""),
        (front, r#"<w:pgNumType w:fmt="upperRoman" w:start="5"/>"#),
        (body, r#"<w:pgNumType w:fmt="decimal" w:start="2"/>"#),
    ] {
        rewrite_part(&changed, &tampered, "word/document.xml", |xml| {
            xml.replacen(old, new, 1)
        })?;
        assert!(!check_docx(&tampered, Some(&book))?.summary(None).ok);
    }
    book.sections[1].end = 1;
    assert!(book.validate().is_err());
    book.sections[1].end = 3;
    book.sections[2].end = 3;
    assert!(book.validate().is_err());
    Ok(())
}

#[test]
fn equal_width_section_columns_are_preserved_and_checked() -> Result<(), Box<dyn std::error::Error>>
{
    use revayat_core::SectionColumns;

    let dir = tempfile::tempdir()?;
    let source = dir.path().join("source.docx");
    let authored = dir.path().join("authored.docx");
    let rebuilt = dir.path().join("rebuilt.docx");
    let changed = dir.path().join("changed.docx");
    let mut book = BookDocument::new(SourceFormat::Docx, sha256_bytes(b"columns"), "", "fa");
    book.chapters.push(Chapter {
        id: "columns".into(),
        index: 1,
        blocks: (1..=50)
            .map(|i| paragraph(&format!("p{i}"), vec![run(&format!("سطر {i}"))]))
            .collect(),
        ..Default::default()
    });
    book.sections.push(DocumentSection {
        end: 50,
        ..Default::default()
    });
    let options = BuildOptions {
        toc: false,
        ..Default::default()
    };
    build_docx(&book, &source, &options)?;
    let plain = read_docx(&source, &dir.path().join("plain"))?;
    assert!(plain.sections[0].columns.is_none());
    let insert = |xml: String, cols: &str| {
        xml.replace(
            "<w:bidi/></w:sectPr>",
            &format!("{cols}<w:bidi/></w:sectPr>"),
        )
    };
    let explicit = r#"<w:cols w:num="2" w:space="360" w:sep="on"/>"#;
    rewrite_part(&source, &authored, "word/document.xml", |xml| {
        insert(xml, explicit)
    })?;
    let imported = read_docx(&authored, &dir.path().join("imported"))?;
    assert_eq!(
        imported.sections[0].columns,
        Some(SectionColumns {
            count: 2,
            spacing_twips: 360,
            separator: true
        })
    );
    build_docx(&imported, &rebuilt, &options)?;
    let expected = r#"<w:cols w:num="2" w:space="360" w:sep="1" w:equalWidth="1"/>"#;
    assert!(
        Package::open(&rebuilt)?
            .xml("word/document.xml")?
            .contains(expected)
    );
    assert!(check_docx(&rebuilt, Some(&imported))?.summary(None).ok);
    let roundtrip = read_docx(&rebuilt, &dir.path().join("roundtrip"))?;
    assert_eq!(roundtrip.sections, imported.sections);

    for replacement in [
        "",
        r#"<w:cols w:num="3" w:space="360" w:sep="1"/>"#,
        r#"<w:cols w:num="2" w:space="720" w:sep="1"/>"#,
        r#"<w:cols w:num="2" w:space="360" w:sep="0"/>"#,
    ] {
        rewrite_part(&rebuilt, &changed, "word/document.xml", |xml| {
            xml.replace(expected, replacement)
        })?;
        assert!(!check_docx(&changed, Some(&imported))?.summary(None).ok);
    }

    rewrite_part(&source, &changed, "word/document.xml", |xml| {
        insert(xml, r#"<w:cols w:num="2"/>"#)
    })?;
    let defaults = read_docx(&changed, &dir.path().join("defaults"))?;
    assert_eq!(
        defaults.sections[0].columns,
        Some(SectionColumns {
            count: 2,
            spacing_twips: 720,
            separator: false
        })
    );

    rewrite_part(&source, &changed, "word/document.xml", |xml| {
        insert(xml, r#"<w:cols w:space="360"/>"#)
    })?;
    let single = read_docx(&changed, &dir.path().join("single"))?;
    assert_eq!(
        single.sections[0].columns,
        Some(SectionColumns {
            count: 1,
            spacing_twips: 360,
            separator: false
        })
    );

    // The standard says child column definitions are ignored in equal-width mode.
    rewrite_part(&source, &changed, "word/document.xml", |xml| {
        insert(
            xml,
            r#"<w:cols w:num="2" w:space="360" w:sep="1" w:equalWidth="1"><w:col w:w="1234"/><w:col w:w="5678"/></w:cols>"#,
        )
    })?;
    let equal = read_docx(&changed, &dir.path().join("equal"))?;
    assert_eq!(equal.sections, imported.sections);

    for invalid in [
        r#"<w:cols w:equalWidth="0"><w:col w:w="2000" w:space="360"/><w:col w:w="3000"/></w:cols>"#,
        r#"<w:cols w:num="0"/>"#,
        r#"<w:cols w:num="46"/>"#,
        r#"<w:cols w:num="2" w:space="4294967295"/>"#,
        r#"<w:cols w:num="2" w:equalWidth="maybe"/>"#,
    ] {
        rewrite_part(&source, &changed, "word/document.xml", |xml| {
            insert(xml, invalid)
        })?;
        assert!(
            read_docx(&changed, &dir.path().join("invalid")).is_err(),
            "{invalid}"
        );
    }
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
        assert_eq!(
            xml.matches(r#"<w:br w:type="page"/>"#).count(),
            1,
            "{kind:?}"
        );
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

#[test]
fn section_vertical_alignment_is_imported_emitted_and_checked()
-> Result<(), Box<dyn std::error::Error>> {
    use revayat_core::SectionVerticalAlignment;

    let historical = concat!(
        "{\"index\":0,\"end\":0,\"geometry\":{",
        "\"width_twips\":9354,\"height_twips\":13323,",
        "\"margin_top_twips\":1240,\"margin_bottom_twips\":1240,",
        "\"margin_inner_twips\":1240,\"margin_outer_twips\":1000,",
        "\"orientation\":\"portrait\"},\"kind\":\"nextPage\",",
        "\"header_distance\":720,\"footer_distance\":720,\"gutter\":0,",
        "\"furniture\":{\"header\":null,\"footer\":null,",
        "\"header_page\":false,\"footer_page\":false}}"
    );
    let default: DocumentSection = serde_json::from_str(historical)?;
    assert_eq!(default, DocumentSection::default());
    assert_eq!(serde_json::to_string(&default)?, historical);

    let dir = tempfile::tempdir()?;
    let source = dir.path().join("plain.docx");
    let mut book = BookDocument::new(SourceFormat::Docx, sha256_bytes(b"title page"), "", "fa");
    book.chapters.push(Chapter {
        id: "title".into(),
        index: 1,
        blocks: vec![paragraph("title-content", vec![run("Synthetic title")])],
        ..Default::default()
    });
    book.sections.push(DocumentSection {
        end: 1,
        ..Default::default()
    });
    let options = BuildOptions {
        toc: false,
        ..Default::default()
    };
    build_docx(&book, &source, &options)?;
    assert!(
        !Package::open(&source)?
            .xml("word/document.xml")?
            .contains("w:vAlign")
    );
    let plain = read_docx(&source, &dir.path().join("plain"))?;
    assert_eq!(plain.sections[0].vertical_alignment, None);
    assert!(check_docx(&source, Some(&book))?.summary(None).ok);

    let insert = |xml: String, alignment: &str| {
        xml.replace(
            "<w:bidi/></w:sectPr>",
            &format!("{alignment}<w:bidi/></w:sectPr>"),
        )
    };
    for (value, alignment) in [
        ("center", SectionVerticalAlignment::Center),
        ("bottom", SectionVerticalAlignment::Bottom),
        ("both", SectionVerticalAlignment::Both),
        ("top", SectionVerticalAlignment::Top),
    ] {
        let authored = dir.path().join(format!("authored-{value}.docx"));
        let rebuilt = dir.path().join(format!("rebuilt-{value}.docx"));
        let changed = dir.path().join(format!("changed-{value}.docx"));
        let tag = format!(r#"<w:vAlign w:val="{value}"/>"#);
        rewrite_part(&source, &authored, "word/document.xml", |xml| {
            insert(xml, &tag)
        })?;
        let imported = read_docx(&authored, &dir.path().join(format!("import-{value}")))?;
        assert_eq!(imported.sections[0].vertical_alignment, Some(alignment));
        let serialized = imported.to_json()?;
        assert_eq!(
            BookDocument::from_json(&serialized)?.sections,
            imported.sections
        );
        build_docx(&imported, &rebuilt, &options)?;
        let xml = Package::open(&rebuilt)?.xml("word/document.xml")?;
        assert!(xml.contains(&format!("{tag}<w:bidi/></w:sectPr>")));
        assert!(check_docx(&rebuilt, Some(&imported))?.summary(None).ok);
        let roundtrip = read_docx(&rebuilt, &dir.path().join(format!("roundtrip-{value}")))?;
        assert_eq!(roundtrip.sections, imported.sections);
        for replacement in [
            "",
            if value == "center" {
                r#"<w:vAlign w:val="top"/>"#
            } else {
                r#"<w:vAlign w:val="center"/>"#
            },
        ] {
            rewrite_part(&rebuilt, &changed, "word/document.xml", |xml| {
                xml.replace(&tag, replacement)
            })?;
            assert!(!check_docx(&changed, Some(&imported))?.summary(None).ok);
        }
    }

    for (index, invalid) in [
        r#"<w:vAlign/>"#,
        r#"<w:vAlign w:val=""/>"#,
        r#"<w:vAlign w:val="middle"/>"#,
        r#"<w:vAlign w:val="center"/><w:vAlign w:val="center"/>"#,
        r#"<w:vAlign val="center"/>"#,
        r#"<w:vAlign w:val="center" w:extra="unsupported"/>"#,
        r#"<w:vAlign w:val="center"><w:foo/></w:vAlign>"#,
    ]
    .into_iter()
    .enumerate()
    {
        let changed = dir.path().join(format!("invalid-{index}.docx"));
        rewrite_part(&source, &changed, "word/document.xml", |xml| {
            insert(xml, invalid)
        })?;
        assert!(
            read_docx(&changed, &dir.path().join(format!("invalid-{index}"))).is_err(),
            "{invalid}"
        );
    }
    Ok(())
}
