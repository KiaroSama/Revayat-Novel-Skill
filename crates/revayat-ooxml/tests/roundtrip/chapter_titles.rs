use revayat_core::{PublishedKind, published_units, strip_bidi_controls};
use roxmltree::{Document, Node};

use super::*;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
type TestResult = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug)]
struct TitleEvidence {
    body_matches: usize,
    toc_links: usize,
    reachable_links: usize,
    xml_parts: Vec<String>,
    qa_ok: bool,
}

fn inspect_title(
    title: &str,
    has_heading: bool,
    authored_navigation: bool,
    toc: bool,
) -> Result<TitleEvidence, Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let mut book = BookDocument::new(
        SourceFormat::Epub,
        sha256_bytes(b"Synthetic source"),
        "Sample book",
        "en",
    );
    let mut blocks = vec![paragraph("body", vec![run("A letter arrived.")])];
    if has_heading {
        blocks.insert(
            0,
            Block::Heading {
                page_break_before: None,
                id: "opening".into(),
                level: 1,
                runs: vec![run(title)],
            },
        );
    }
    book.chapters.push(Chapter {
        id: "chapter1".into(),
        index: 1,
        title: title.into(),
        blocks,
        provenance: Some(revayat_core::ChapterProvenance {
            source_sha256: sha256_bytes(b"chapter source"),
            authored_navigation_title: authored_navigation,
            ..Default::default()
        }),
    });
    let encoded = book.to_json()?;
    assert_eq!(
        encoded.contains("authored_navigation_title"),
        authored_navigation
    );
    if !authored_navigation {
        let legacy_provenance = format!(
            "\"source_sha256\": \"{}\",\n        \"source_locator\": null,\n        \"pages\": []",
            sha256_bytes(b"chapter source")
        );
        assert!(
            encoded.contains(&legacy_provenance),
            "legacy canonical encoding changed"
        );
        let with_false = encoded.replace(
            &legacy_provenance,
            &format!("{legacy_provenance},\n        \"authored_navigation_title\": false"),
        );
        let legacy = BookDocument::from_json(&encoded)?;
        let explicit = BookDocument::from_json(&with_false)?;
        assert_eq!(legacy.to_json()?, explicit.to_json()?);
        assert_eq!(
            revayat_core::published_digest(&legacy)?,
            format!("pub3:{}", sha256_bytes(encoded.as_bytes()))
        );
        assert_eq!(
            revayat_core::published_digest(&legacy)?,
            revayat_core::published_digest(&explicit)?
        );
    }
    assert!(
        published_units(&book)
            .iter()
            .any(|unit| unit.kind == PublishedKind::ChapterTitle && unit.text == title)
    );
    let path = temp.path().join("title.docx");
    build_docx(
        &book,
        &path,
        &BuildOptions {
            toc,
            ..BuildOptions::default()
        },
    )?;
    let mut package = Package::open(&path)?;
    let main = package.xml("word/document.xml")?;
    let doc = Document::parse(&main)?;
    let paragraphs = doc.descendants().filter(|node| node.has_tag_name((W, "p")));
    let (navigation, body): (Vec<_>, Vec<_>) = paragraphs.partition(|node| {
        node.descendants().any(|style| {
            style.has_tag_name((W, "pStyle")) && style.attribute((W, "val")) == Some("RevayatTOC")
        })
    });
    let links: Vec<_> = navigation
        .iter()
        .flat_map(Node::descendants)
        .filter(|node| node.has_tag_name((W, "hyperlink")) && visible_text(*node) == title)
        .collect();
    let bookmarks = body
        .iter()
        .flat_map(Node::descendants)
        .filter(|node| node.has_tag_name((W, "bookmarkStart")));
    let reachable_links = links
        .iter()
        .filter(|link| {
            link.attribute((W, "anchor")).is_some_and(|anchor| {
                let mut matches = bookmarks
                    .clone()
                    .filter(|bookmark| bookmark.attribute((W, "name")) == Some(anchor));
                matches
                    .next()
                    .and_then(|bookmark| bookmark.parent())
                    .is_some_and(|paragraph| {
                        visible_text(paragraph)
                            == if has_heading {
                                title
                            } else {
                                "A letter arrived."
                            }
                    })
                    && matches.next().is_none()
            })
        })
        .count();
    let names: Vec<_> = package
        .names()
        .filter(|name| name.ends_with(".xml"))
        .map(str::to_owned)
        .collect();
    let mut xml_parts = Vec::new();
    for name in names {
        if package.xml(&name)?.contains(title) {
            xml_parts.push(name);
        }
    }
    if authored_navigation && !has_heading && toc {
        assert!(
            !main.contains("TOC \\o"),
            "field refresh would discard the navigation-only title"
        );
        let damaged = temp.path().join("damaged.docx");
        rewrite_part(&path, &damaged, "word/document.xml", |xml| {
            xml.replace(title, "Wrong label")
        })?;
        assert!(
            check_docx(&damaged, Some(&book))?
                .findings
                .iter()
                .any(|finding| finding.code == "publication-navigation")
        );
        let duplicate = temp.path().join("duplicate.docx");
        let toc = &main[navigation[0].range()];
        rewrite_part(&path, &duplicate, "word/document.xml", |xml| {
            xml.replace(toc, &format!("{toc}{}", toc.replace(title, "Wrong label")))
        })?;
        let report = check_docx(&duplicate, Some(&book))?;
        assert!(
            !report.summary(None).ok
                && report
                    .findings
                    .iter()
                    .any(|finding| finding.code == "publication-navigation"),
            "an extra table of contents must not bypass the navigation check"
        );
    }
    Ok(TitleEvidence {
        body_matches: body
            .iter()
            .filter(|node| visible_text(**node) == title)
            .count(),
        toc_links: links.len(),
        reachable_links,
        xml_parts,
        qa_ok: check_docx(&path, Some(&book))?.summary(None).ok,
    })
}

fn visible_text(node: Node<'_, '_>) -> String {
    let text: String = node
        .descendants()
        .filter(|node| node.has_tag_name((W, "t")))
        .filter_map(|node| node.text())
        .collect();
    strip_bidi_controls(&text)
}

#[test]
fn chapter_titles_case() -> TestResult {
    for (title, authored) in [("A guide to the first letter", true), ("Chapter 1", false)] {
        for toc in [true, false] {
            let evidence = inspect_title(title, false, authored, toc)?;
            assert_eq!(evidence.body_matches, 0, "{evidence:?}");
            assert_eq!(
                evidence.toc_links,
                usize::from(authored && toc),
                "{evidence:?}"
            );
            assert_eq!(
                evidence.reachable_links,
                usize::from(authored && toc),
                "{evidence:?}"
            );
            assert!(evidence.qa_ok, "{evidence:?}");
            if !authored || !toc {
                assert!(evidence.xml_parts.is_empty());
            }
        }
    }
    Ok(())
}

#[test]
fn chapter_titles_control() -> TestResult {
    for toc in [true, false] {
        let evidence = inspect_title("The first letter", true, true, toc)?;
        assert_eq!(evidence.body_matches, 1, "{evidence:?}");
        assert_eq!(evidence.toc_links, usize::from(toc), "{evidence:?}");
        assert_eq!(evidence.reachable_links, usize::from(toc), "{evidence:?}");
        assert!(evidence.qa_ok, "{evidence:?}");
    }
    Ok(())
}

#[test]
fn chapter_titles_reject_front_matter_in_table_cells() -> TestResult {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    book.chapters[0].title = "Opening letters".into();
    book.chapters[0].provenance = Some(revayat_core::ChapterProvenance {
        source_sha256: sha256_bytes(b"chapter source"),
        authored_navigation_title: true,
        ..Default::default()
    });
    let path = temp.path().join("original.docx");
    build_docx(
        &book,
        &path,
        &BuildOptions {
            assets_dir: assets,
            ..BuildOptions::default()
        },
    )?;
    let positive = check_docx(&path, Some(&book))?;
    assert!(positive.summary(None).ok, "{:?}", positive.findings);
    let mut package = Package::open(&path)?;
    let main = package.xml("word/document.xml")?;
    let doc = Document::parse(&main)?;
    let mut accepted = Vec::new();
    for style in ["RevayatTOC", "RevayatBookTitle"] {
        let paragraph = doc
            .descendants()
            .find(|node| {
                node.has_tag_name((W, "p"))
                    && node.descendants().any(|child| {
                        child.has_tag_name((W, "pStyle"))
                            && child.attribute((W, "val")) == Some(style)
                    })
            })
            .ok_or("missing generated paragraph")?;
        let duplicate = &main[paragraph.range()];
        let damaged = temp.path().join(format!("{style}.docx"));
        rewrite_part(&path, &damaged, "word/document.xml", |xml| {
            xml.replacen("</w:tc>", &format!("{duplicate}</w:tc>"), 1)
        })?;
        if check_docx(&damaged, Some(&book))?.summary(None).ok {
            accepted.push(style);
        }
    }
    assert!(
        accepted.is_empty(),
        "unexpected table text passed QA: {accepted:?}"
    );
    Ok(())
}
