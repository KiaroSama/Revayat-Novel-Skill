use revayat_core::{
    Block, BookDocument, Chapter, DocumentSection, Footnote, Furniture, SourceFormat, TableCell,
    TableRow, TextRun, published_digest, published_units,
};
use revayat_persian::falint::{Options, fix_book, lint_book};

#[test]
fn book_typography_visits_cells_and_keeps_run_styles_and_links()
-> Result<(), Box<dyn std::error::Error>> {
    let mut book = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
    book.chapters.push(Chapter {
        id: "c1".into(),
        title: "كتاب".into(),
        blocks: vec![Block::Table {
            id: "table".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    blocks: vec![Block::Paragraph {
                        page_break_before: None,
                        id: "cell-text".into(),
                        style: None,
                        align: None,
                        rtl: true,
                        runs: vec![
                            TextRun {
                                text: "PDF ".into(),
                                bold: true,
                                ..TextRun::default()
                            },
                            TextRun {
                                text: "كتاب 12 ".into(),
                                italic: true,
                                ..TextRun::default()
                            },
                            TextRun {
                                text: "پیوند".into(),
                                hyperlink: Some("https://example.test/كتاب/١".into()),
                                ..TextRun::default()
                            },
                        ],
                    }],
                    ..TableCell::default()
                }],
                ..TableRow::default()
            }],
        }],
        ..Chapter::default()
    });
    let report = fix_book(&mut book, &Options::default())?;
    assert_eq!(report.changed, ["c1", "cell-text"]);
    assert_eq!(book.chapters[0].title, "کتاب");
    let Block::Table { rows, .. } = &book.chapters[0].blocks[0] else {
        return Err("table layout changed".into());
    };
    let runs = rows[0].cells[0].blocks[0].runs();
    assert_eq!(runs[0].text, "\u{200f}\u{2067}PDF ");
    assert!(runs[0].bold);
    assert_eq!(runs[1].text, "کتاب ۱۲ ");
    assert!(runs[1].italic);
    assert_eq!(runs[2].text, "پیوند");
    assert_eq!(
        runs[2].hyperlink.as_deref(),
        Some("https://example.test/كتاب/١")
    );
    assert_eq!(runs[3].text, "\u{2069}");
    assert!(runs[3].hyperlink.is_none());
    assert_eq!(
        runs.iter().map(|run| run.text.as_str()).collect::<String>(),
        "\u{200f}\u{2067}PDF کتاب ۱۲ پیوند\u{2069}"
    );
    assert_eq!(fix_book(&mut book, &Options::default())?.changed_count, 0);
    assert_eq!(lint_book(&book)?.count, 0);
    Ok(())
}

#[test]
fn literal_runs_case() -> Result<(), Box<dyn std::error::Error>> {
    let literal = TextRun {
        text: "PDF 12 ".into(),
        verbatim: true,
        bold: true,
        lang: Some("en".into()),
        ..TextRun::default()
    };
    let link = TextRun {
        text: "PDF كارت 24 ".into(),
        hyperlink: Some("https://example.test/24".into()),
        underline: true,
        ..TextRun::default()
    };
    let prose = TextRun {
        text: "كتاب 12 ".into(),
        italic: true,
        ..TextRun::default()
    };
    for (index, (first, last)) in [(&literal, &link), (&link, &literal)]
        .into_iter()
        .enumerate()
    {
        let note_id = format!("fn{:04}", index + 1);
        let id = format!("cell-{index}");
        let note = TextRun {
            footnote_ref: Some(note_id.clone()),
            superscript: true,
            ..TextRun::default()
        };
        let mut sample = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
        sample.footnotes.push(Footnote {
            id: note_id,
            number: index as u32 + 1,
            anchor_block: Some(id.clone()),
            ..Footnote::default()
        });
        sample.chapters.push(Chapter {
            id: "c1".into(),
            title: "خانه".into(),
            blocks: vec![Block::Table {
                id: "table".into(),
                rows: vec![TableRow {
                    cells: vec![TableCell {
                        blocks: vec![Block::Paragraph {
                            page_break_before: None,
                            id: id.clone(),
                            style: None,
                            align: None,
                            rtl: true,
                            runs: vec![first.clone(), prose.clone(), note.clone(), last.clone()],
                        }],
                        ..TableCell::default()
                    }],
                    ..TableRow::default()
                }],
            }],
            ..Chapter::default()
        });
        let notes = sample.footnotes.clone();
        assert_eq!(fix_book(&mut sample, &Options::default())?.changed, [id]);
        let Block::Table { rows, .. } = &sample.chapters[0].blocks[0] else {
            return Err("table layout changed".into());
        };
        let runs = rows[0].cells[0].blocks[0].runs();
        let protected: Vec<_> = runs
            .iter()
            .filter(|run| run.verbatim || run.hyperlink.is_some() || run.footnote_ref.is_some())
            .collect();
        assert_eq!(protected, [first, &note, last]);
        assert!(runs.iter().any(|run| run.italic && run.text == "کتاب ۱۲ "));
        let display: String = runs.iter().map(|run| run.text.as_str()).collect();
        assert!(display.starts_with("\u{200f}\u{2067}") && display.ends_with('\u{2069}'));
        assert_eq!(sample.footnotes, notes);
        let fixed = sample.clone();
        assert_eq!(fix_book(&mut sample, &Options::default())?.changed_count, 0);
        assert_eq!(sample, fixed);
    }
    Ok(())
}

#[test]
fn literal_runs_control() -> Result<(), Box<dyn std::error::Error>> {
    for (input, expected) in [
        ("كتاب 12", "کتاب ۱۲"),
        ("PDF كتاب", "\u{200f}\u{2067}PDF کتاب\u{2069}"),
    ] {
        let mut book = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
        book.chapters.push(Chapter {
            id: "c1".into(),
            title: "خانه".into(),
            blocks: vec![Block::Paragraph {
                page_break_before: None,
                id: "p1".into(),
                style: None,
                align: None,
                rtl: true,
                runs: vec![TextRun {
                    text: input.into(),
                    italic: true,
                    ..TextRun::default()
                }],
            }],
            ..Chapter::default()
        });
        assert_eq!(fix_book(&mut book, &Options::default())?.changed, ["p1"]);
        let runs = book.chapters[0].blocks[0].runs();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, expected);
        assert!(runs[0].italic);
        assert_eq!(fix_book(&mut book, &Options::default())?.changed_count, 0);
    }
    Ok(())
}

fn paragraph(id: &str, runs: Vec<TextRun>) -> Block {
    Block::Paragraph {
        page_break_before: None,
        id: id.into(),
        runs,
        style: None,
        align: None,
        rtl: true,
    }
}

#[test]
fn literal_lint_case() -> Result<(), Box<dyn std::error::Error>> {
    let mut book = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
    let latin = "An ordinary sentence with a missing translation";
    let link = "https://example.test/chapter/12";
    book.chapters.push(Chapter {
        id: "c1".into(),
        title: "خانه".into(),
        blocks: vec![
            paragraph(
                "literal",
                vec![TextRun {
                    text: latin.into(),
                    verbatim: true,
                    ..Default::default()
                }],
            ),
            paragraph(
                "ordinary",
                vec![TextRun {
                    text: latin.into(),
                    ..Default::default()
                }],
            ),
            paragraph(
                "technical-link",
                vec![TextRun {
                    text: link.into(),
                    hyperlink: Some(link.into()),
                    ..Default::default()
                }],
            ),
            paragraph(
                "note-anchor",
                vec![TextRun {
                    text: latin.into(),
                    footnote_ref: Some("fn0001".into()),
                    ..Default::default()
                }],
            ),
        ],
        ..Chapter::default()
    });
    book.footnotes.push(Footnote {
        id: "fn0001".into(),
        number: 1,
        anchor_block: Some("note-anchor".into()),
        ..Default::default()
    });
    let digest = published_digest(&book)?;
    let report = lint_book(&book)?;
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|finding| finding.issue.code == "untranslated")
            .map(|finding| finding.unit.as_str())
            .collect::<Vec<_>>(),
        ["ordinary"]
    );
    assert!(
        published_units(&book)
            .iter()
            .any(|unit| unit.id == "literal" && unit.text == latin)
    );
    assert_eq!(published_digest(&book)?, digest);
    Ok(())
}

#[test]
fn literal_lint_control() -> Result<(), Box<dyn std::error::Error>> {
    for (text, link, untranslated) in [
        ("کتاب", None, false),
        (
            "Read the next chapter",
            Some("https://example.test/next"),
            true,
        ),
        ("An ordinary Latin paragraph", None, true),
    ] {
        let mut book = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
        book.chapters.push(Chapter {
            id: "c1".into(),
            title: "خانه".into(),
            blocks: vec![paragraph(
                "p1",
                vec![TextRun {
                    text: text.into(),
                    hyperlink: link.map(str::to_owned),
                    ..Default::default()
                }],
            )],
            ..Chapter::default()
        });
        assert_eq!(
            lint_book(&book)?
                .findings
                .iter()
                .any(|finding| finding.issue.code == "untranslated" && finding.unit == "p1"),
            untranslated,
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn raw_technical_literals_are_protected_in_book_lint() -> Result<(), Box<dyn std::error::Error>> {
    let mut book = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
    let literal = "نشانی https://example.test/كتاب را ببینید.";
    let ordinary = "نشانی كتاب را ببینید.";
    book.chapters.push(Chapter {
        id: "c1".into(),
        title: "خانه".into(),
        blocks: vec![
            paragraph("url", vec![text_run(literal)]),
            paragraph("prose", vec![text_run(ordinary)]),
        ],
        ..Chapter::default()
    });
    let report = lint_book(&book)?;
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|finding| finding.issue.code == "arabic-forms")
            .map(|finding| finding.unit.as_str())
            .collect::<Vec<_>>(),
        ["prose"]
    );
    assert!(revayat_persian::falint::lint_text(literal)?.is_empty());
    assert!(
        revayat_persian::falint::lint_text(ordinary)?
            .iter()
            .any(|issue| issue.code == "arabic-forms")
    );
    Ok(())
}

#[test]
fn quoted_technical_literals_keep_quote_balance() -> Result<(), Box<dyn std::error::Error>> {
    for (text, unclosed, arabic_forms) in [
        ("«https://example.test/كتاب»", false, false),
        ("«https://example.test/كتاب».", false, false),
        ("«https://example.test/كتاب»،", false, false),
        ("«https://example.test/كتاب»،كتاب را دید.", false, true),
        ("«https://example.test/كتاب", true, false),
    ] {
        let mut book = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
        book.chapters.push(Chapter {
            id: "c1".into(),
            title: "خانه".into(),
            blocks: vec![paragraph("p1", vec![text_run(text)])],
            ..Chapter::default()
        });
        let book_lint = lint_book(&book)?;
        let text_lint = revayat_persian::falint::lint_text(text)?;
        for (code, expected) in [("guillemets", unclosed), ("arabic-forms", arabic_forms)] {
            assert_eq!(
                book_lint
                    .findings
                    .iter()
                    .any(|finding| finding.issue.code == code),
                expected,
                "{text}"
            );
            assert_eq!(
                text_lint.iter().any(|issue| issue.code == code),
                expected,
                "{text}"
            );
        }
    }
    Ok(())
}

fn text_run(text: &str) -> TextRun {
    TextRun {
        text: text.into(),
        ..Default::default()
    }
}

#[test]
fn quote_sequence_case() -> Result<(), Box<dyn std::error::Error>> {
    let mut book = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
    book.chapters.push(Chapter {
        id: "c1".into(),
        title: "خانه".into(),
        blocks: vec![
            paragraph("open", vec![text_run("«صبر کن")]),
            Block::PageBreak { id: "page".into() },
            paragraph("close", vec![text_run("تا برگردم.»")]),
            paragraph("reversed", vec![text_run("»گفت«")]),
            paragraph(
                "code",
                vec![TextRun {
                    verbatim: true,
                    ..text_run("«داده")
                }],
            ),
        ],
        ..Chapter::default()
    });
    book.footnotes.push(Footnote {
        id: "fn0001".into(),
        number: 1,
        blocks: vec![paragraph("note", vec![text_run("«یادداشت")])],
        ..Footnote::default()
    });
    let report = lint_book(&book)?;
    let mismatches: Vec<_> = report
        .findings
        .iter()
        .filter(|finding| finding.issue.code == "guillemets")
        .map(|finding| finding.unit.as_str())
        .collect();
    assert_eq!(mismatches, ["reversed", "note"]);
    Ok(())
}

#[test]
fn quote_sequence_control() -> Result<(), Box<dyn std::error::Error>> {
    let mut book = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
    for (number, id, text) in [
        (1, "open", "«یادداشت"),
        (2, "close", "یادداشت»"),
        (3, "paired", "«یادداشت»"),
    ] {
        book.footnotes.push(Footnote {
            id: format!("fn{number:04}"),
            number,
            blocks: vec![paragraph(id, vec![text_run(text)])],
            ..Footnote::default()
        });
    }
    let report = lint_book(&book)?;
    let mismatches: Vec<_> = report
        .findings
        .iter()
        .filter(|finding| finding.issue.code == "guillemets")
        .map(|finding| finding.unit.as_str())
        .collect();
    assert_eq!(mismatches, ["open", "close"]);
    assert!(
        revayat_persian::falint::lint_text("«یادداشت")?
            .iter()
            .any(|issue| issue.code == "guillemets")
    );
    Ok(())
}

fn running_book(furniture: Furniture) -> BookDocument {
    let mut book = BookDocument::new(SourceFormat::Docx, "0".repeat(64), "خانه", "fa");
    book.chapters.push(Chapter {
        id: "c1".into(),
        title: "خانه".into(),
        blocks: vec![
            paragraph("a", vec![text_run("اینجا خانه است.")]),
            paragraph("b", vec![text_run("خانه آرام است.")]),
        ],
        ..Default::default()
    });
    book.sections = vec![
        DocumentSection {
            index: 4,
            end: 1,
            furniture,
            ..Default::default()
        },
        DocumentSection {
            index: 7,
            end: 2,
            ..Default::default()
        },
    ];
    book
}

#[test]
fn running_fixes_case() -> Result<(), Box<dyn std::error::Error>> {
    for (header, footer, running_id) in [
        (Some("كتاب"), Some(""), "section-4:header"),
        (None, Some("كتاب"), "section-4:footer"),
    ] {
        let mut book = running_book(Furniture {
            header: header.map(str::to_owned),
            footer: footer.map(str::to_owned),
            header_page: true,
            footer_page: true,
        });
        let original = book.clone();
        assert!(
            lint_book(&book)?
                .findings
                .iter()
                .any(|finding| finding.unit == running_id)
        );
        assert_eq!(
            fix_book(&mut book, &Options::default())?.changed,
            [running_id]
        );
        let mut expected = original;
        let furniture = &mut expected.sections[0].furniture;
        if header == Some("كتاب") {
            furniture.header = Some("کتاب".into());
        }
        if footer == Some("كتاب") {
            furniture.footer = Some("کتاب".into());
        }
        assert_eq!(book, expected);
        assert_eq!(lint_book(&book)?.count, 0);
        assert_eq!(fix_book(&mut book, &Options::default())?.changed_count, 0);
        assert_eq!(book, expected);
    }
    Ok(())
}

#[test]
fn running_fixes_control() -> Result<(), Box<dyn std::error::Error>> {
    for (header, footer) in [(Some("کتاب"), None), (None, Some("")), (None, Some("  "))] {
        let mut book = running_book(Furniture {
            header: header.map(str::to_owned),
            footer: footer.map(str::to_owned),
            footer_page: true,
            ..Default::default()
        });
        let before = book.clone();
        assert_eq!(fix_book(&mut book, &Options::default())?.changed_count, 0);
        assert_eq!(book, before);
    }
    Ok(())
}
