use std::path::PathBuf;

use image::{GrayImage, Luma, Rgba, RgbaImage};
use revayat_core::{
    AssetRecord, Block, Chapter, SourceFormat, published_digest, sha256_bytes, sha256_file,
};
use serde_json::json;

use super::*;
use crate::stages::{EvidenceFile, RenderPage};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn profile(work: &Path) -> Result<IllustrationProfile, Box<dyn std::error::Error>> {
    let assets = work.join("assets");
    let art = work.join("illustrations");
    fs::create_dir(&assets)?;
    fs::create_dir(&art)?;
    let original = assets.join("source.png");
    let edited = art.join("edited.png");
    let mask = art.join("mask.png");
    let mut pixels =
        RgbaImage::from_fn(16, 16, |x, y| Rgba([140 + x as u8, 40, 60, 100 + y as u8]));
    pixels.save(&original)?;
    let mut allowed = GrayImage::new(16, 16);
    for i in 4..12 {
        pixels.put_pixel(i, i, Rgba([40, 50, 200, 100 + i as u8]));
        allowed.put_pixel(i, i, Luma([255]));
    }
    pixels.save(&edited)?;
    allowed.save(&mask)?;
    let mut book = BookDocument::new(SourceFormat::Html, sha256_bytes(b"sample"), "Sample", "und");
    let original_sha256 = sha256_file(&original)?;
    book.assets.push(AssetRecord {
        id: "sample".into(),
        media_type: "image/png".into(),
        sha256: original_sha256.clone(),
        width_px: 16,
        height_px: 16,
        rel_path: "source.png".into(),
        original_bytes_preserved: true,
    });
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "Sample".into(),
        blocks: vec![Block::Image {
            id: "lettering".into(),
            asset_id: "sample".into(),
            width_emu: 10000,
            height_emu: 10000,
            caption: vec![],
        }],
        ..Chapter::default()
    });
    fs::write(
        work.join("illustration-profile.json"),
        serde_json::to_vec(&json!({
            "schema":"revayat-novel/illustration-profile@1", "book_revision":published_digest(&book)?,
            "placements":[{"block_id":"lettering","asset_id":"sample","original_sha256":original_sha256,"dimensions_px":[16,16],"display_emu":[10000,10000],"edited_png":"edited.png","edited_sha256":sha256_file(&edited)?,"mask_png":"mask.png","mask_sha256":sha256_file(&mask)?,"translated_text":"Sample title","accessible_description":"Translucent title band","reviewer":"Artwork editor"}]
        }))?,
    )?;
    Ok(load_illustration_profile(work, &book)?)
}

#[test]
fn illustration_review_requires_complete_current_render_and_lettering_evidence() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = tmp.path();
    let profile = profile(work)?;
    let file = |path: &str, hash: &str| EvidenceFile {
        path: PathBuf::from(path),
        sha256: sha256_bytes(hash.as_bytes()),
    };
    let pdf = file("sample.pdf", "pdf");
    let current = RenderEvidence {
        schema: crate::stages::RENDER_EVIDENCE_SCHEMA.into(),
        dpi: 72.0,
        document: file("sample.docx", "published"),
        pdf,
        pages: vec![RenderPage {
            number: 1,
            path: "page-0001.png".into(),
            sha256: sha256_bytes(b"verified page"),
        }],
    };
    let review_path = work.join(ILLUSTRATION_REVIEW_FILENAME);
    let mut template =
        serde_json::to_value(IllustrationRenderReview::template(&profile, &current))?;
    let save = |review: &serde_json::Value| -> TestResult {
        fs::write(&review_path, serde_json::to_vec(review)?)?;
        Ok(())
    };
    save(&template)?;
    assert!(check_illustration_review(work, &profile, &current).is_err());
    template["reviewer"] = "Render reviewer".into();
    let claims = [
        "lettering_verified",
        "surrounding_art_verified",
        "no_clipping_or_seams",
        "geometry_verified",
        "descriptions_verified",
    ];
    for claim in claims {
        template[claim] = true.into();
    }
    save(&template)?;
    check_illustration_review(work, &profile, &current)?;
    for claim in claims {
        let mut partial = template.clone();
        partial[claim] = false.into();
        save(&partial)?;
        assert!(
            check_illustration_review(work, &profile, &current).is_err(),
            "{claim}"
        );
    }
    for field in ["placements", "reviewed_pages"] {
        let mut partial = template.clone();
        partial[field] = json!([]);
        save(&partial)?;
        assert!(
            check_illustration_review(work, &profile, &current).is_err(),
            "{field}"
        );
    }
    save(&template)?;
    let mut rebuilt = current.clone();
    rebuilt.document = file("sample.docx", "rebuilt");
    assert!(check_illustration_review(work, &profile, &rebuilt).is_err());
    let mut rerendered = current;
    rerendered.pdf = file("sample.pdf", "rerendered");
    assert!(check_illustration_review(work, &profile, &rerendered).is_err());
    Ok(())
}
