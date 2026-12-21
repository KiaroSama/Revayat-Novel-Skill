use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn repeated_fixture(assets: &Path) -> Result<(BookDocument, Vec<u8>), Box<dyn std::error::Error>> {
    let (mut book, original) = fixture(assets)?;
    let second = assets.join("second.png");
    RgbImage::from_pixel(13, 7, Rgb([20, 10, 30])).save_with_format(&second, ImageFormat::Png)?;
    let mut asset = book.assets[0].clone();
    asset.id = "second".into();
    asset.rel_path = "second.png".into();
    asset.sha256 = sha256_bytes(&fs::read(second)?);
    book.assets.push(asset);
    for (id, asset_id, width_emu, height_emu) in [
        ("second-placement", "asset1", 260_000, 140_000),
        ("distinct", "second", 390_000, 210_000),
    ] {
        book.chapters[0].blocks.push(Block::Image {
            id: id.into(),
            asset_id: asset_id.into(),
            width_emu,
            height_emu,
            caption: vec![],
        });
    }
    Ok((book, original))
}

#[test]
fn image_reuse_case() -> TestResult {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (book, _) = repeated_fixture(&assets)?;
    let good = temp.path().join("good.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    let xml = Package::open(&good)?.xml("word/document.xml")?;
    let parsed = roxmltree::Document::parse(&xml)?;
    let drawings = revayat_ooxml::drawing_extents(parsed.root_element())?;
    assert_eq!(drawings.len(), 3);
    assert_eq!(drawings[0].id, drawings[1].id);
    assert_ne!(drawings[1].id, drawings[2].id);
    let second_embed = format!(r#"r:embed="{}""#, drawings[1].id);
    let distinct_embed = format!(r#"r:embed="{}""#, drawings[2].id);
    let damaged = temp.path().join("damaged.docx");
    for (old, new) in [
        (second_embed, distinct_embed),
        (r#"cx="260000""#.into(), r#"cx="260001""#.into()),
    ] {
        rewrite_part(&good, &damaged, "word/document.xml", |xml| {
            xml.replace(&old, &new)
        })?;
        assert!(
            check_docx(&damaged, Some(&book))?
                .findings
                .iter()
                .any(|finding| finding.code == "image-integrity")
        );
    }
    Ok(())
}

#[test]
fn image_reuse_control() -> TestResult {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (book, original) = repeated_fixture(&assets)?;
    let good = temp.path().join("good.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    assert!(check_docx(&good, Some(&book))?.summary(None).ok);
    let out = temp.path().join("extracted");
    let extracted = read_docx(&good, &out)?;
    let placements: Vec<_> = extracted
        .chapters
        .iter()
        .flat_map(|chapter| &chapter.blocks)
        .filter_map(|block| {
            if let Block::Image {
                asset_id,
                width_emu,
                height_emu,
                ..
            } = block
            {
                Some((asset_id, *width_emu, *height_emu))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(placements.len(), 3);
    assert_eq!(placements[0].0, placements[1].0);
    assert_ne!(placements[1].0, placements[2].0);
    assert_eq!(
        placements
            .iter()
            .map(|placement| (placement.1, placement.2))
            .collect::<Vec<_>>(),
        [(130_000, 70_000), (260_000, 140_000), (390_000, 210_000)]
    );
    let image = extracted
        .assets
        .iter()
        .find(|asset| &asset.id == placements[0].0)
        .ok_or("missing original asset")?;
    assert_eq!(fs::read(out.join(&image.rel_path))?, original);
    Ok(())
}
