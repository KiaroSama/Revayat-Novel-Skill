use std::{collections::BTreeSet, error::Error, fs, path::Path};

use image::{Rgb, RgbImage};
use lopdf::{Document, Object, Stream, dictionary};
use revayat_core::{Block, sha256_bytes, sha256_file};
use revayat_ingest::{
    OcrPage, OcrToken, RasterBasis, native_scan_rasters, read_pdf, read_pdf_with_reviewed_ocr,
    render_pdf_pages, scan_layout, verify_reviewed_ocr_page,
};
use serde_json::json;

const FIGURE: [u32; 4] = [32, 35, 108, 31];

#[test]
fn ocr_size_case() -> Result<(), Box<dyn Error>> {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    for text in ["white", "café"] {
        let payload = json!({"text": text});
        let length = serde_json::to_vec_pretty(&payload)?.len() as u64;
        let path = tmp.path().join(format!("{text}.json"));
        let err = revayat_ingest::publish_ocr_sidecar(&path, &payload, length - 1);
        assert!(matches!(err, Err(revayat_ingest::IngestError::Limit(_))));
        assert!(!path.exists());
    }
    Ok(())
}

#[test]
fn ocr_size_control() -> Result<(), Box<dyn Error>> {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = tmp.path().join("ocr_sidecar.json");
    let payload = json!({"text": "café"});
    let bytes = serde_json::to_vec_pretty(&payload)?;
    revayat_ingest::publish_ocr_sidecar(&path, &payload, bytes.len() as u64)?;
    let longer = json!({"text": "café!"});
    assert!(revayat_ingest::publish_ocr_sidecar(&path, &longer, bytes.len() as u64).is_err());
    assert_eq!(fs::read(&path)?, bytes);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes)?,
        payload
    );
    Ok(())
}

fn scan_fixture(path: &Path, image: &RgbImage, rotation: i32) -> Result<(), Box<dyn Error>> {
    let contents = format!(
        "q\n{} 0 0 {} 0 0 cm\n/Scan Do\nQ\n",
        image.width(),
        image.height()
    );
    picture_fixture(path, image, rotation, contents, None)
}

fn picture_fixture(
    path: &Path,
    image: &RgbImage,
    rotation: i32,
    contents: String,
    jpeg: Option<&[u8]>,
) -> Result<(), Box<dyn Error>> {
    let mut document = Document::with_version("1.5");
    let pages = document.new_object_id();
    let mut raster_dict = dictionary! {
        "Type" => "XObject", "Subtype" => "Image", "Width" => image.width(), "Height" => image.height(),
        "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
    };
    if jpeg.is_some() {
        raster_dict.set("Filter", "DCTDecode");
    }
    let raster = document.add_object(Stream::new(
        raster_dict,
        jpeg.unwrap_or(image.as_raw()).to_vec(),
    ));
    let contents = document.add_object(Stream::new(dictionary! {}, contents.into_bytes()));
    let page = document.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => contents, "Rotate" => rotation,
        "Resources" => dictionary! { "XObject" => dictionary! { "Scan" => raster } },
        "MediaBox" => vec![0.into(), 0.into(), Object::Integer(i64::from(image.width())), Object::Integer(i64::from(image.height()))],
    });
    document.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page)], "Count" => 1 }
            .into(),
    );
    let root = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    document.trailer.set("Root", root);
    document.save(path)?;
    Ok(())
}

fn corner_picture() -> RgbImage {
    let colours = [
        Rgb([255, 0, 0]),
        Rgb([0, 255, 0]),
        Rgb([0, 0, 255]),
        Rgb([255, 255, 0]),
        Rgb([255, 0, 255]),
        Rgb([0, 255, 255]),
    ];
    RgbImage::from_fn(3, 2, |x, y| colours[(y * 3 + x) as usize])
}

#[test]
fn pdf_transform_case() -> Result<(), Box<dyn Error>> {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let picture = corner_picture();
    let rotated = tmp.path().join("rotated.pdf");
    scan_fixture(&rotated, &picture, 90)?;
    let expected = render_pdf_pages(&rotated, &tmp.path().join("reference"), 72.0)?;
    let rendered = image::open(&expected[0])?.to_rgb8();
    let assets = tmp.path().join("rotated-assets");
    let book = read_pdf(&rotated, &assets)?;
    assert_eq!(book.assets.len(), 1);
    assert!(!book.assets[0].original_bytes_preserved);
    assert_eq!(
        image::open(assets.join(&book.assets[0].rel_path))?.to_rgb8(),
        rendered
    );
    assert!(matches!(
        &book.chapters[0].blocks[0],
        Block::Image {
            width_emu: 25_400,
            height_emu: 38_100,
            ..
        }
    ));

    for (x, reject) in [(-1, true), (4, false)] {
        let source = tmp.path().join(format!("offset-{x}.pdf"));
        picture_fixture(
            &source,
            &picture,
            0,
            format!("q 3 0 0 2 {x} 0 cm /Scan Do Q"),
            None,
        )?;
        let result = read_pdf(&source, &tmp.path().join(format!("offset-{x}")));
        if reject {
            assert!(result.is_err_and(|error| error.to_string().contains("clipped PDF image")));
        } else {
            let book = result?;
            assert!(book.assets.is_empty());
            assert!(book.chapters.iter().all(|chapter| {
                chapter
                    .blocks
                    .iter()
                    .all(|block| !matches!(block, Block::Image { .. }))
            }));
        }
    }
    Ok(())
}

#[test]
fn pdf_transform_control() -> Result<(), Box<dyn Error>> {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let source = tmp.path().join("original.pdf");
    let assets = tmp.path().join("assets");
    let picture = corner_picture();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut jpeg).encode_image(&picture)?;
    picture_fixture(
        &source,
        &picture,
        0,
        "q 3 0 0 2 0 0 cm /Scan Do Q".into(),
        Some(&jpeg),
    )?;
    let book = read_pdf(&source, &assets)?;
    let asset = &book.assets[0];
    assert!(asset.original_bytes_preserved);
    assert_eq!(fs::read(assets.join(&asset.rel_path))?, jpeg);
    Ok(())
}

fn scanned_page() -> (RgbImage, OcrPage) {
    let image = RgbImage::from_fn(180, 120, |x, y| {
        if (32..140).contains(&x) && (35..66).contains(&y) {
            Rgb([30 + (x % 30) as u8, 60, 210])
        } else if (10..85).contains(&x) && ((15..23).contains(&y) || (92..101).contains(&y)) {
            Rgb([16; 3])
        } else {
            Rgb([255; 3])
        }
    });
    let token = |text: &str, line, word, conf: Option<f32>, bbox_px| OcrToken {
        text: text.into(),
        confidence: conf,
        uncertain: conf.is_none_or(|value| value < 85.0),
        low_confidence: conf.is_none_or(|value| value < 60.0),
        block_number: 1,
        paragraph_number: line,
        line_number: line,
        word_number: word,
        bbox_px,
    };
    let ocr = OcrPage {
        page_number: 1,
        width_px: image.width(),
        height_px: image.height(),
        tokens: vec![
            token("First", 1, 1, Some(97.0), [10, 15, 40, 23]),
            token("paragraph", 1, 2, None, [43, 15, 85, 23]),
            token("Last paragraph", 2, 1, Some(41.0), [10, 92, 85, 101]),
        ],
    };
    (image, ocr)
}

#[test]
fn mixed_page_candidates_support_explicit_reviewed_native_crops() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("mixed.pdf");
    let (source, ocr) = scanned_page();
    scan_fixture(&path, &source, 0)?;
    let source_bytes = fs::read(&path)?;
    let source_sha256 = sha256_bytes(&source_bytes);
    let rasters = native_scan_rasters(&path, &BTreeSet::from([1]), &dir.path().join("native"))?;
    let raster = rasters
        .get(&1)
        .ok_or("no native raster for a full-page scan")?;
    assert_eq!(image::open(raster)?.to_rgb8(), source);
    let layout = scan_layout(raster, &ocr, RasterBasis::NativePdfImage)?;
    assert_eq!(layout.raster_sha256, sha256_file(raster)?);
    assert_eq!(layout.regions.len(), 3, "{layout:?}");
    assert_eq!(layout.regions[1].bbox_px, FIGURE);
    let encoded = serde_json::to_value(&layout)?;
    assert_eq!(
        encoded["regions"][0]["content"]["token_indices"],
        json!([0, 1])
    );
    assert!(encoded["regions"][0]["content"]["minimum_confidence"].is_null());
    assert_eq!(
        encoded["regions"][1]["content"]["kind"],
        "illustration_candidate"
    );
    assert_eq!(encoded["regions"][2]["content"]["minimum_confidence"], 41.0);

    let sidecar = dir.path().join("sidecar.json");
    let review = dir.path().join("review.json");
    let work = dir.path().join("work");
    let evidence = serde_json::to_vec(&json!({
        "schema":"revayat-novel/ocr-sidecar@2", "recognition":"tesseract-tsv", "language":"eng",
        "source_sha256":source_sha256, "raster_dpi":200, "pages":[ocr], "layout":[layout],
    }))?;
    fs::write(&sidecar, &evidence)?;
    let write_decision = |content: serde_json::Value| -> Result<(), Box<dyn Error>> {
        fs::write(
            &review,
            serde_json::to_vec(&json!({
                "source_sha256":source_sha256, "ocr_sidecar_sha256":sha256_bytes(&evidence),
                "pages":[{"page_number":1,"content":content}],
            }))?,
        )?;
        Ok(())
    };
    write_decision(
        json!({"role":"prose_only","paragraphs":["First paragraph", "Last paragraph"]}),
    )?;
    assert!(read_pdf_with_reviewed_ocr(&path, &work, &sidecar, &review).is_err());
    let items = json!([
        {"paragraph":"First paragraph"},
        {"figure":{"bbox_px":FIGURE,"caption":"Reviewed caption"}},
        {"paragraph":"Last paragraph"},
    ]);
    write_decision(json!({"role":"mixed", "native_raster_sha256":"different", "items":items}))?;
    assert!(read_pdf_with_reviewed_ocr(&path, &work, &sidecar, &review).is_err());
    assert!(!work.join("ocr_review.json").exists());
    write_decision(json!({"role":"mixed", "items":items}))?;
    let book = read_pdf_with_reviewed_ocr(&path, &work, &sidecar, &review)?;
    let [
        Block::Paragraph { runs: first, .. },
        Block::Image {
            asset_id,
            width_emu,
            height_emu,
            caption,
            ..
        },
        Block::Paragraph { runs: last, .. },
    ] = book.chapters[0].blocks.as_slice()
    else {
        return Err("reviewed order was not retained".into());
    };
    assert_eq!(first[0].text, "First paragraph");
    assert_eq!(last[0].text, "Last paragraph");
    assert_eq!(caption[0].text, "Reviewed caption");
    assert_eq!((*width_emu, *height_emu), (1_371_600, 393_700));
    let crop = book
        .assets
        .iter()
        .find(|asset| &asset.id == asset_id)
        .ok_or("missing cropped asset")?;
    assert_eq!((crop.width_px, crop.height_px), (108, 31));
    assert!(!crop.original_bytes_preserved);
    let crop_path = work.join("assets").join(&crop.rel_path);
    assert_eq!(
        image::open(&crop_path)?.to_rgb8(),
        image::imageops::crop_imm(&source, 32, 35, 108, 31).to_image()
    );
    assert_eq!(sha256_file(&crop_path)?, crop.sha256);
    assert!(book.page_geometry.margin_top_twips > 0);
    assert_eq!(
        verify_reviewed_ocr_page(&work, &source_sha256, 1, true)?,
        sha256_file(&review)?
    );
    assert_eq!(fs::read(path)?, source_bytes);
    Ok(())
}

#[test]
fn rotated_scan_refuses_mixed_crop_even_with_correct_asset_hash() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("rotated.pdf");
    scan_fixture(&path, &scanned_page().0, 90)?;
    let found = native_scan_rasters(&path, &BTreeSet::from([1]), &dir.path().join("native"))?;
    assert!(found.is_empty());

    let work = dir.path().join("work");
    let book = read_pdf(&path, &work.join("assets"))?;
    let rendered = render_pdf_pages(&path, &dir.path().join("rendered"), 72.0)?;
    let (width_px, height_px) = image::image_dimensions(&rendered[0])?;
    let page = OcrPage {
        page_number: 1,
        width_px,
        height_px,
        tokens: Vec::new(),
    };
    let layout = scan_layout(&rendered[0], &page, RasterBasis::RenderedPdfPage)?;
    let sidecar = dir.path().join("sidecar.json");
    let review = dir.path().join("review.json");
    let evidence = serde_json::to_vec(&json!({
        "schema":"revayat-novel/ocr-sidecar@2", "recognition":"tesseract-tsv", "language":"eng",
        "source_sha256":book.source_sha256, "raster_dpi":72, "pages":[page], "layout":[layout],
    }))?;
    fs::write(&sidecar, &evidence)?;
    fs::write(
        &review,
        serde_json::to_vec(&json!({
            "source_sha256":book.source_sha256, "ocr_sidecar_sha256":sha256_bytes(&evidence),
            "pages":[{"page_number":1,"content":{
                "role":"mixed", "native_raster_sha256":book.assets[0].sha256,
                "items":[{"paragraph":"Reviewed text"}, {"figure":FIGURE}],
            }}],
        }))?,
    )?;
    let error = read_pdf_with_reviewed_ocr(&path, &work, &sidecar, &review)
        .err()
        .ok_or("expected mixed crop refusal for rotation")?;
    assert!(error.to_string().contains("upright native raster"));
    assert!(!work.join("ocr_review.json").exists());
    Ok(())
}
