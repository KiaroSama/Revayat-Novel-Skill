use std::{fs, io::Write, path::Path};

use image::{Rgb, RgbImage};
use revayat_core::{Block, BookDocument, sha256_bytes};
use revayat_ingest::{import_html_files, read_epub};
use zip::{ZipWriter, write::SimpleFileOptions};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const BODY: &str = "<html><body><p><img src='cover.png'/><img src='wide.png'/><img src='tall.png'/><img src='small.png'/></p><p><img src='cover.png' width='1200'/><img src='cover.png' height='1800'/><img src='cover.png' width='1200' height='1800'/></p></body></html>";

fn assets(root: &Path) -> TestResult {
    for (name, width, height) in [
        ("cover.png", 1200, 1800),
        ("wide.png", 1800, 1200),
        ("tall.png", 200, 2000),
        ("small.png", 4, 2),
    ] {
        RgbImage::from_pixel(width, height, Rgb([12, 34, 56])).save(root.join(name))?;
    }
    Ok(())
}

fn epub(root: &Path) -> TestResult {
    let mut zip = ZipWriter::new(fs::File::create(root.join("book.epub"))?);
    for (name, body) in [
        (
            "META-INF/container.xml",
            r#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#,
        ),
        (
            "book.opf",
            r#"<package><manifest>
            <item id="chapter" href="chapter.xhtml" media-type="application/xhtml+xml"/>
            <item id="cover" href="cover.png" media-type="image/png"/>
            <item id="wide" href="wide.png" media-type="image/png"/>
            <item id="tall" href="tall.png" media-type="image/png"/>
            <item id="small" href="small.png" media-type="image/png"/>
            </manifest><spine><itemref idref="chapter"/></spine></package>"#,
        ),
        ("chapter.xhtml", BODY),
    ] {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(body.as_bytes())?;
    }
    for name in ["cover.png", "wide.png", "tall.png", "small.png"] {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(&fs::read(root.join(name))?)?;
    }
    zip.finish()?;
    Ok(())
}

fn assert_layout(book: &BookDocument, root: &Path, output_assets: &Path) -> TestResult {
    let output: Vec<_> = book.chapters[0]
        .blocks
        .iter()
        .filter_map(|block| match block {
            Block::Image {
                width_emu,
                height_emu,
                ..
            } => Some((*width_emu, *height_emu)),
            _ => None,
        })
        .collect();
    assert_eq!(
        output,
        [
            (4_517_390, 6_776_085),
            (4_517_390, 3_011_593),
            (688_530, 6_885_305),
            (38_100, 19_050),
            (11_430_000, 17_145_000),
            (11_430_000, 17_145_000),
            (11_430_000, 17_145_000),
        ]
    );
    let g = book.page_geometry;
    assert_eq!((g.width_twips, g.height_twips), (9354, 13323));
    assert_eq!(book.assets.len(), 4);
    for name in ["cover.png", "wide.png", "tall.png", "small.png"] {
        let bytes = fs::read(root.join(name))?;
        let hash = sha256_bytes(&bytes);
        let asset = book
            .assets
            .iter()
            .find(|asset| asset.sha256 == hash)
            .ok_or("asset identity missing")?;
        assert!(asset.original_bytes_preserved);
        let expected_rel = std::path::Path::new(&asset.rel_path);
        assert!(
            !expected_rel.is_absolute()
                && expected_rel
                    .components()
                    .all(|component| matches!(component, std::path::Component::Normal(_)))
        );
        let mut stack = vec![output_assets.to_path_buf()];
        let mut found = None;
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(dir)? {
                let entry_path = entry?.path();
                if entry_path.is_dir() {
                    stack.push(entry_path);
                } else if entry_path.strip_prefix(output_assets).ok() == Some(expected_rel) {
                    found = Some(entry_path);
                }
            }
        }
        let path = found.ok_or("asset file missing under output_assets")?;
        assert_eq!(fs::read(path)?, bytes);
    }
    Ok(())
}

#[test]
fn epub_unsized_images_fit_default_body_without_changing_authored_sizes() -> TestResult {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let root = dir.path();
    assets(root)?;
    epub(root)?;
    let output = root.join("assets");
    let book = read_epub(&root.join("book.epub"), &output)?;
    assert_layout(&book, root, &output)
}

#[test]
fn saved_html_unsized_images_fit_default_body_without_changing_authored_sizes() -> TestResult {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let root = dir.path();
    assets(root)?;
    let chapter = root.join("chapter.html");
    fs::write(&chapter, BODY)?;
    let output = root.join("assets");
    let book = import_html_files(&[chapter], &output)?;
    assert_layout(&book, root, &output)
}
