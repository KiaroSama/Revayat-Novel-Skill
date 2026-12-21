use image::{ImageFormat, Rgb, RgbImage};
use revayat_core::{AssetRecord, Block, BookDocument, Chapter, SourceFormat, sha256_bytes};
use std::fs;

use super::*;

#[test]
fn image_reuse_metadata_count() -> Result<(), Box<dyn std::error::Error>> {
    let root = tempfile::tempdir()?;
    let image = root.path().join("first.png");
    RgbImage::from_pixel(6, 4, Rgb([30, 70, 150])).save_with_format(&image, ImageFormat::Png)?;
    let bytes = fs::read(&image)?;
    let mut book = BookDocument::new(
        SourceFormat::Docx,
        sha256_bytes(b"source"),
        "Synthetic edition",
        "en",
    );
    book.assets.push(AssetRecord {
        id: "image".into(),
        sha256: sha256_bytes(&bytes),
        media_type: "image/png".into(),
        width_px: 6,
        height_px: 4,
        rel_path: "first.png".into(),
        original_bytes_preserved: true,
    });
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "Sample".into(),
        blocks: (1..=5)
            .map(|index| Block::Image {
                id: format!("placement{index}"),
                asset_id: "image".into(),
                width_emu: index * 10_000,
                height_emu: index * 5_000,
                caption: Vec::new(),
            })
            .collect(),
        ..Default::default()
    });
    let docx = root.path().join("edition.docx");
    crate::build_docx(
        &book,
        &docx,
        &crate::BuildOptions {
            assets_dir: root.path().into(),
            ..Default::default()
        },
    )?;
    METADATA_READS.set(0);
    assert!(crate::check_docx(&docx, Some(&book))?.summary(None).ok);
    assert_eq!(METADATA_READS.get(), 1);
    Ok(())
}
