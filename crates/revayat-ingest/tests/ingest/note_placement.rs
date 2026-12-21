use revayat_core::NotePlacement;

use super::*;

#[test]
fn note_placement_case() -> TestResult {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = dir.path().join("notes.epub");
    let mut zip = ZipWriter::new(fs::File::create(&path)?);
    for (name, content) in [
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#,
        ),
        (
            "book.opf",
            r#"<package><manifest><item id="c" href="chapter.xhtml" media-type="application/xhtml+xml"/><item id="n" href="notes.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c"/><itemref idref="n" linear="no"/></spine></package>"#,
        ),
        (
            "chapter.xhtml",
            "<html><body><h1>First</h1><p><a role='doc-noteref' href='notes.xhtml#e'>1</a> <a role='doc-noteref' href='notes.xhtml#e'>2</a> <a role='doc-noteref' href='notes.xhtml#r'>3</a> <a role='doc-noteref' href='notes.xhtml#f'>4</a> <sup><a href='notes.xhtml#plain'>5</a></sup></p></body></html>",
        ),
        (
            "notes.xhtml",
            "<html><body><aside id='e' role='doc-endnote'><p>End note.</p></aside><aside id='r' epub:type='rearnote'><p>Rear note.</p></aside><aside id='f' role='doc-footnote'><p>Foot note.</p></aside><p id='plain'>Plain note.</p></body></html>",
        ),
    ] {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(content.as_bytes())?;
    }
    zip.finish()?;
    let book = read_epub(&path, &dir.path().join("assets"))?;
    assert_eq!(book.chapters.len(), 1);
    assert_eq!(book.footnotes.len(), 5);
    let placements: Vec<_> = book
        .footnotes
        .iter()
        .map(|note| (note.placement, note.blocks[0].runs()[0].text.as_str()))
        .collect();
    assert_eq!(
        placements,
        [
            (NotePlacement::Endnote, "End note."),
            (NotePlacement::Endnote, "End note."),
            (NotePlacement::Endnote, "Rear note."),
            (NotePlacement::Footnote, "Foot note."),
            (NotePlacement::Footnote, "Plain note.")
        ]
    );
    let paragraph = &book.chapters[0].blocks[1];
    let refs: Vec<_> = paragraph
        .runs()
        .iter()
        .filter_map(|run| run.footnote_ref.as_deref())
        .collect();
    assert!(
        refs.iter()
            .copied()
            .eq(book.footnotes.iter().map(|note| note.id.as_str()))
    );
    assert!(
        book.footnotes
            .iter()
            .all(|note| note.anchor_block.as_deref() == Some(paragraph.id()))
    );
    assert_ne!(refs[0], refs[1]);
    Ok(())
}

#[test]
fn note_placement_control() -> TestResult {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = dir.path().join("notes.html");
    let assets = dir.path().join("assets");
    fs::write(
        &path,
        "<article><p>Source <a role='doc-noteref' href='#end'>1</a> <a role='doc-noteref' href='#foot'>2</a></p><aside id='end' epub:type='endnote'>Afterword.</aside><aside id='foot' role='doc-footnote'>Footnote.</aside></article>",
    )?;
    let book = import_html_files(std::slice::from_ref(&path), &assets)?;
    let placements: Vec<_> = book
        .footnotes
        .iter()
        .map(|note| (note.placement, note.blocks[0].runs()[0].text.as_str()))
        .collect();
    assert_eq!(
        placements,
        [
            (NotePlacement::Endnote, "Afterword."),
            (NotePlacement::Footnote, "Footnote.")
        ]
    );
    fs::write(
        &path,
        "<article><p><a role='doc-noteref' href='#missing'>1</a></p></article>",
    )?;
    assert!(import_html_files(&[path], &assets).is_err());
    Ok(())
}
