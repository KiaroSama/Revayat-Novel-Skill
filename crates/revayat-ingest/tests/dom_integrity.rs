use std::{error::Error, fs, io::Write};

use revayat_core::{Block, ListLabel, ListStyle};
use revayat_ingest::{import_html_files, parse_html_chapter, read_epub};
use zip::{ZipWriter, write::SimpleFileOptions};

#[test]
fn html_keeps_a_literal_and_one_reference_per_marker() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("chapter.html");
    fs::write(
        &source,
        "<article><p>Before <code>A  <b>B</b>\tC<br>D</code><a role='doc-noteref' href='#one'><b>1</b><i>2</i></a><a role='doc-noteref' href='#one'></a> after</p><aside id='one' role='doc-footnote'><p>12 people<br><samp>A  B</samp></p></aside></article>",
    )?;
    let book = import_html_files(&[source], &dir.path().join("assets"))?;
    assert_eq!(book.footnotes.len(), 2);
    let runs = book.chapters[0].blocks[0].runs();
    let literal: Vec<_> = runs.iter().filter(|run| run.verbatim).collect();
    assert_eq!(literal.len(), 1);
    assert_eq!(literal[0].text, "A  B\tC\nD");
    assert_eq!(
        runs.iter()
            .filter_map(|run| run.footnote_ref.as_deref())
            .collect::<Vec<_>>(),
        ["fn0001", "fn0002"]
    );
    assert_eq!(book.chapters[0].blocks.len(), 1);
    for note in &book.footnotes {
        assert_eq!(
            note.blocks
                .iter()
                .flat_map(Block::runs)
                .map(|run| run.text.as_str())
                .collect::<String>(),
            "12 people\nA  B"
        );
    }
    Ok(())
}

#[test]
fn visible_chapters_refuse_missing_notes_and_unrepresentable_math() -> Result<(), Box<dyn Error>> {
    for html in [
        "<div hidden><article><p>Hidden chapter</p></article></div>",
        "<article><p>Half is <math><mfrac><mn>1</mn><mn>2</mn></mfrac></math></p></article>",
        "<article><p>Read<a role='doc-noteref' href='#absent'></a></p></article>",
    ] {
        assert!(parse_html_chapter(html, None, None).is_err());
    }
    let book = parse_html_chapter(
        "<div hidden>Hidden</div><article><p>Text</p></article>",
        None,
        None,
    )?;
    assert_eq!(book.blocks[0].runs()[0].text, "Text");
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("math.epub");
    let mut zip = ZipWriter::new(fs::File::create(&path)?);
    for (part, body) in [
        ("mimetype", "application/epub+zip"),
        (
            "META-INF/container.xml",
            "<container><rootfiles><rootfile full-path='book.opf'/></rootfiles></container>",
        ),
        (
            "book.opf",
            "<package><metadata><title>Sample</title></metadata><manifest><item id='chapter' href='chapter.xhtml' media-type='application/xhtml+xml'/></manifest><spine><itemref idref='chapter'/></spine></package>",
        ),
        (
            "chapter.xhtml",
            "<html><body><p>Read <code><m:math><m:mfrac><m:mn>1</m:mn><m:mn>2</m:mn></m:mfrac></m:math></code></p></body></html>",
        ),
    ] {
        zip.start_file(part, SimpleFileOptions::default())?;
        zip.write_all(body.as_bytes())?;
    }
    zip.finish()?;
    let Err(error) = read_epub(&path, &dir.path().join("assets")) else {
        return Err("MathML must be refused".into());
    };
    assert!(error.to_string().contains("unsupported math"), "{error}");
    Ok(())
}

#[test]
fn html_visibility_selects_the_visible_chapter() -> Result<(), Box<dyn Error>> {
    let chapter = parse_html_chapter(
        "<div hidden><article><p>A much longer hidden duplicate chapter.</p></article></div><article><p>Keep this.</p></article>",
        None,
        None,
    )?;
    assert_eq!(chapter.blocks.len(), 1);
    assert_eq!(chapter.blocks[0].runs()[0].text, "Keep this.");
    Ok(())
}

#[test]
fn html_visibility_omits_hidden_table_content() -> Result<(), Box<dyn Error>> {
    let chapter = parse_html_chapter(
        "<article><table><caption hidden>Hidden caption</caption><thead aria-hidden='true'><tr><th>Hidden heading</th></tr></thead><tbody><tr hidden><td>Hidden row</td></tr><tr><td>Visible cell</td><td hidden>Hidden cell</td></tr></tbody></table><table><tbody hidden><tr><td>Hidden table</td></tr></tbody></table><p>Visible text</p></article>",
        None,
        None,
    )?;
    assert_eq!(chapter.blocks.len(), 2);
    let Block::Table { rows, .. } = &chapter.blocks[0] else {
        return Err("expected visible table".into());
    };
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cells.len(), 1);
    assert_eq!(rows[0].cells[0].blocks[0].runs()[0].text, "Visible cell");
    assert_eq!(chapter.blocks[1].runs()[0].text, "Visible text");
    Ok(())
}

#[test]
fn formatted_html_fragments_resolve_to_one_source_anchor() -> Result<(), Box<dyn Error>> {
    let doc = "<article><p><a href='#landing'>Read <b>the end</b></a></p><h2 id='landing'>The end</h2></article>";
    let chapter = parse_html_chapter(doc, Some("https://example.org/story"), None)?;
    let target = format!("#{}", chapter.blocks[1].id());
    let links: Vec<_> = chapter.blocks[0]
        .runs()
        .iter()
        .filter_map(|run| run.hyperlink.as_deref())
        .collect();
    assert_eq!(links, [target.as_str(), target.as_str()]);
    let duplicate = doc.replace("</article>", "<p id='landing'>Duplicate</p></article>");
    assert!(parse_html_chapter(&duplicate, None, None).is_err());
    Ok(())
}

#[test]
fn epub_cross_chapter_fragment_uses_the_extracted_target() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("links.epub");
    let mut zip = ZipWriter::new(fs::File::create(&path)?);
    for (part, body) in [
        ("mimetype", "application/epub+zip"),
        (
            "META-INF/container.xml",
            "<container><rootfiles><rootfile full-path='book.opf'/></rootfiles></container>",
        ),
        (
            "book.opf",
            "<package><metadata><title>Sample</title></metadata><manifest><item id='one' href='one.xhtml' media-type='application/xhtml+xml'/><item id='two' href='two.xhtml' media-type='application/xhtml+xml'/></manifest><spine><itemref idref='one'/><itemref idref='two'/></spine></package>",
        ),
        (
            "one.xhtml",
            "<html><body><p><a href='two.xhtml#end'>Read <i>the end</i></a></p></body></html>",
        ),
        (
            "two.xhtml",
            "<html><body><h2 id='end'>The end</h2></body></html>",
        ),
    ] {
        zip.start_file(part, SimpleFileOptions::default())?;
        zip.write_all(body.as_bytes())?;
    }
    zip.finish()?;
    let book = read_epub(&path, &dir.path().join("assets"))?;
    let target = format!("#{}", book.chapters[1].blocks[0].id());
    assert!(
        book.chapters[0].blocks[0]
            .runs()
            .iter()
            .all(|run| run.hyperlink.as_deref() == Some(target.as_str()))
    );
    Ok(())
}

#[test]
fn html_keeps_list_levels_kinds_ordinals_and_item_continuations() -> Result<(), Box<dyn Error>> {
    let chapter = parse_html_chapter(
        "<article><ol start='4'><li>Parent<ul><li>Child</li></ul>Tail</li><li>Next</li></ol><blockquote>Quote</blockquote></article>",
        None,
        None,
    )?;
    let mut items = Vec::new();
    for block in &chapter.blocks {
        let Block::Paragraph { runs, style, .. } = block else {
            return Err("expected paragraphs".into());
        };
        items.push((
            runs[0].text.as_str(),
            style.as_deref().and_then(ListStyle::from_style),
        ));
    }
    assert_eq!(
        items,
        [
            (
                "Parent",
                Some(ListStyle {
                    level: 1,
                    label: ListLabel::Number(4)
                })
            ),
            (
                "Child",
                Some(ListStyle {
                    level: 2,
                    label: ListLabel::Bullet
                })
            ),
            (
                "Tail",
                Some(ListStyle {
                    level: 1,
                    label: ListLabel::Continuation
                })
            ),
            (
                "Next",
                Some(ListStyle {
                    level: 1,
                    label: ListLabel::Number(5)
                })
            ),
            ("Quote", None),
        ]
    );
    assert!(
        matches!(&chapter.blocks[4], Block::Paragraph { style: Some(style), .. } if style == "Quote")
    );
    Ok(())
}
