use super::*;
use std::io::Write;
use zip::{ZipWriter, write::SimpleFileOptions};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn chapter_references_can_resolve_sibling_assets_but_not_escape_package() -> TestResult {
    assert_eq!(
        locator("OPS/Text/one.xhtml", "../Images/cover%20draft.png#part")?,
        ("OPS/Images/cover draft.png".into(), "part".into())
    );
    assert_eq!(
        locator("OPS/Text/one.xhtml", "./next.xhtml")?,
        ("OPS/Text/next.xhtml".into(), String::new())
    );
    assert!(matches!(
        archive_path("book.opf", "/chapter.xhtml"),
        Err(IngestError::UnsafePath(_))
    ));
    assert!(matches!(
        archive_path("book.opf", "../chapter.xhtml"),
        Err(IngestError::UnsafePath(_))
    ));
    assert!(matches!(
        archive_path("book.opf", "folder//chapter.xhtml"),
        Err(IngestError::UnsafePath(_))
    ));
    Ok(())
}

#[test]
fn directory_and_oversized_members_are_not_inflated_as_files() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("bounds.epub");
    let mut writer = ZipWriter::new(File::create(&path)?);
    writer.add_directory("content/", SimpleFileOptions::default())?;
    writer.start_file("content/text.xhtml", SimpleFileOptions::default())?;
    writer.write_all(b"text")?;
    writer.finish()?;
    let mut package = open(&path)?;
    assert!(matches!(
        member(&mut package, "content/", 10),
        Err(IngestError::Limit("EPUB member size"))
    ));
    assert!(matches!(
        member(&mut package, "content/text.xhtml", 3),
        Err(IngestError::Limit("EPUB member size"))
    ));
    assert_eq!(member(&mut package, "content/text.xhtml", 4)?, b"text");
    assert!(matches!(
        open(&dir.path().join("absent.epub")),
        Err(IngestError::Io { action: "open", .. })
    ));
    Ok(())
}

#[test]
fn damaged_member_does_not_reach_the_document_parser() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("checksum.epub");
    let mut writer = ZipWriter::new(File::create(&path)?);
    let body = b"<html><body>Checksum-specific test content</body></html>";
    writer.start_file(
        "chapter.xhtml",
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )?;
    writer.write_all(body)?;
    writer.finish()?;
    let mut archive = std::fs::read(&path)?;
    let offset = archive
        .windows(body.len())
        .position(|window| window == body)
        .ok_or("fixture body not present")?;
    archive[offset + 5] ^= 1;
    std::fs::write(&path, archive)?;
    let mut package = open(&path)?;
    assert!(matches!(
        xml_bytes(&mut package, "chapter.xhtml"),
        Err(IngestError::Io {
            action: "extract EPUB member",
            ..
        })
    ));
    Ok(())
}

fn cover_fixture(
    path: &Path,
    metadata: &str,
    properties: &str,
    body: &str,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(2, 3).write_to(&mut png, image::ImageFormat::Png)?;
    let bytes = png.into_inner();
    let mut writer = ZipWriter::new(File::create(path)?);
    let opf = format!(
        r#"<package><metadata>{metadata}</metadata><manifest>
        <item id="text" href="Text/chapter.xhtml" media-type="application/xhtml+xml"/>
        <item id="art" href="Images/cover%20art.png" media-type="image/png" properties="{properties}"/>
        <item id="alias" href="Images/alias.png" media-type="image/png"/>
        </manifest><spine><itemref idref="text"/></spine></package>"#
    );
    let html = format!("<html><body><h1>Original chapter</h1>{body}</body></html>");
    for (name, content) in [
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>"#,
        ),
        ("OPS/book.opf", &opf),
        ("OPS/Text/chapter.xhtml", &html),
    ] {
        writer.start_file(name, SimpleFileOptions::default())?;
        writer.write_all(content.as_bytes())?;
    }
    for name in ["OPS/Images/cover art.png", "OPS/Images/alias.png"] {
        writer.start_file(name, SimpleFileOptions::default())?;
        writer.write_all(&bytes)?;
    }
    writer.finish()?;
    Ok(bytes)
}

#[test]
fn declared_cover_outside_spine_keeps_original_bytes_and_cover_provenance() -> TestResult {
    for (metadata, properties) in [
        ("", "cover-image"),
        (r#"<meta name="cover" content="art"/>"#, ""),
        (r#"<meta name="cover" content="alias"/>"#, "cover-image"),
    ] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("cover.epub");
        let bytes = cover_fixture(&path, metadata, properties, "<p>Story.</p>")?;
        let assets_dir = dir.path().join("assets");
        let book = read_epub(&path, &assets_dir)?;
        assert_eq!(book.chapters.len(), 2);
        let cover = &book.chapters[0];
        assert_eq!(cover.id, "epub-front-cover");
        assert_eq!(cover.index, 0);
        let provenance = cover
            .provenance
            .as_ref()
            .ok_or("missing cover provenance")?;
        assert_eq!(
            provenance.source_locator.as_deref(),
            Some("OPS/Images/cover art.png")
        );
        assert_eq!(provenance.source_sha256, sha256_bytes(&bytes));
        assert!(!provenance.authored_navigation_title);
        assert_eq!(book.chapters[1].id, "ch0001");
        assert_eq!(book.chapters[1].index, 1);
        assert_eq!(book.assets.len(), 1);
        let asset = &book.assets[0];
        assert!(asset.original_bytes_preserved);
        assert_eq!((asset.width_px, asset.height_px), (2, 3));
        assert_eq!(asset.sha256, sha256_bytes(&bytes));
        assert_eq!(std::fs::read(assets_dir.join(&asset.rel_path))?, bytes);
        assert!(matches!(
            cover.blocks.as_slice(),
            [Block::Image { id, asset_id, width_emu: 19_050, height_emu: 28_575, caption }]
                if id == "epub-front-cover-image" && asset_id == &asset.id && caption.is_empty()
        ));
        assert_eq!(BookDocument::from_json(book.to_json()?)?, book);
    }
    Ok(())
}

#[test]
fn cover_already_in_authored_body_is_not_duplicated_or_reordered() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("in-body.epub");
    cover_fixture(
        &path,
        "",
        "cover-image",
        r#"<table><tr><td><img src="../Images/alias.png" alt="Authored caption"/></td></tr></table>"#,
    )?;
    let book = read_epub(&path, &dir.path().join("assets"))?;
    assert_eq!(book.chapters.len(), 1);
    assert_eq!(book.chapters[0].id, "ch0001");
    assert_eq!(book.assets.len(), 1);
    assert!(has_image(&book.chapters[0].blocks, &book.assets[0].id));
    Ok(())
}

#[test]
fn image_named_cover_without_declaration_is_not_promoted() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("unmarked.epub");
    cover_fixture(&path, "", "", "<p>Story.</p>")?;
    let book = read_epub(&path, &dir.path().join("assets"))?;
    assert_eq!(book.chapters.len(), 1);
    assert!(book.assets.is_empty());
    Ok(())
}

#[test]
fn broken_cover_declarations_do_not_silently_disappear() -> TestResult {
    let dir = tempfile::tempdir()?;
    for metadata in [
        r#"<meta name="cover" content="missing"/>"#,
        r#"<meta name="cover" content="text"/>"#,
        r#"<meta name="cover" content="art"/><meta name="cover" content="alias"/>"#,
    ] {
        let path = dir.path().join("broken.epub");
        cover_fixture(&path, metadata, "", "<p>Story.</p>")?;
        assert!(read_epub(&path, &dir.path().join("assets")).is_err());
    }
    Ok(())
}
