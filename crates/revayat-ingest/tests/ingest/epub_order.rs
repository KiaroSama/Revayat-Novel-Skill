use super::*;

fn check_order(linear: &str) -> TestResult {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = dir.path().join("book.epub");
    let mut zip = ZipWriter::new(fs::File::create(&path)?);
    let opf = format!(
        r#"<package><manifest>
        <item id="first" href="a.xhtml" media-type="application/xhtml+xml"/>
        <item id="aux" href="notes.xhtml" media-type="application/xhtml+xml"/>
        <item id="last" href="z.xhtml" media-type="application/xhtml+xml"/>
        </manifest><spine><itemref idref="first"{linear}/><itemref idref="aux" linear="no"/><itemref idref="last"/></spine></package>"#
    );
    for (name, content) in [
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#,
        ),
        ("book.opf", &opf),
        (
            "a.xhtml",
            "<html><body><h1>First</h1><p>Start <a role='doc-noteref' href='notes.xhtml#n1'>1</a>.</p></body></html>",
        ),
        (
            "notes.xhtml",
            "<html><body><h1>Notes</h1><aside id='n1' role='doc-endnote'><p>Original note.</p></aside><p>Supplemental text.</p></body></html>",
        ),
        (
            "z.xhtml",
            "<html><body><h1>Last</h1><p>End.</p></body></html>",
        ),
    ] {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(content.as_bytes())?;
    }
    zip.finish()?;
    let book = read_epub(&path, &dir.path().join("assets"))?;
    let chapters: Vec<_> = book
        .chapters
        .iter()
        .map(|chapter| (chapter.id.as_str(), chapter.title.as_str(), chapter.index))
        .collect();
    assert_eq!(chapters, [("ch0001", "First", 1), ("ch0002", "Last", 2)]);
    assert_eq!(book.footnotes.len(), 1);
    assert_eq!(book.footnotes[0].blocks[0].runs()[0].text, "Original note.");
    assert!(
        book.chapters[0].blocks[1]
            .runs()
            .iter()
            .any(|run| run.footnote_ref.as_deref() == Some(book.footnotes[0].id.as_str()))
    );
    Ok(())
}

#[test]
fn epub_order_case() -> TestResult {
    check_order("")
}

#[test]
fn epub_order_control() -> TestResult {
    check_order(" linear='yes'")
}
