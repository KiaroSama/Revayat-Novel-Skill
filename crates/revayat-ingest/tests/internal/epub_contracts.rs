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
