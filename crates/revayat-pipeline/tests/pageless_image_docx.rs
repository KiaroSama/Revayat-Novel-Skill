use std::fs;

use image::{Rgb, RgbImage};
use revayat_core::Block;
use revayat_ingest::import_html_files;
use revayat_ooxml::{BuildOptions, build_docx, read_docx};

#[test]
fn fitted_cover_survives_actual_docx_roundtrip_without_losing_raster_bytes()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let root = dir.path();
    let cover = root.join("cover.png");
    RgbImage::from_pixel(1200, 1800, Rgb([12, 34, 56])).save(&cover)?;
    let source = root.join("chapter.html");
    fs::write(&source, "<article><img src='cover.png'/></article>")?;
    let assets = root.join("assets");
    let book = import_html_files(&[source], &assets)?;
    let docx = root.join("book.docx");
    build_docx(
        &book,
        &docx,
        &BuildOptions {
            assets_dir: assets,
            toc: false,
            page_numbers: false,
            ..Default::default()
        },
    )?;
    let roundtrip_assets = root.join("roundtrip");
    let imported = read_docx(&docx, &roundtrip_assets)?;
    let image = imported
        .chapters
        .iter()
        .flat_map(|chapter| &chapter.blocks)
        .find(|block| matches!(block, Block::Image { .. }))
        .ok_or("DOCX image missing")?;
    assert!(matches!(
        image,
        Block::Image {
            width_emu: 4_517_390,
            height_emu: 6_776_085,
            ..
        }
    ));
    assert_eq!(imported.assets.len(), 1);
    assert_eq!(
        fs::read(roundtrip_assets.join(&imported.assets[0].rel_path))?,
        fs::read(&cover)?
    );
    assert_eq!(imported.page_geometry, book.page_geometry);
    Ok(())
}
