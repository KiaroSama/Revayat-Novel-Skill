use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use revayat_core::{Block, BookDocument, sha256_bytes};
use serde::Deserialize;

use crate::{
    IngestError, OcrPage,
    assets::{MAX_TEXT_BYTES, paragraph, plain_run, read_file, write_new},
    error::invalid,
    inspect_pdf, read_pdf,
};

const MAX_OCR_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sidecar {
    schema: String,
    recognition: String,
    source_sha256: String,
    language: String,
    raster_dpi: f32,
    pages: Vec<OcrPage>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    source_sha256: String,
    ocr_sidecar_sha256: String,
    pages: Vec<ReviewPage>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewPage {
    page_number: u32,
    content: ReviewedContent,
}

#[derive(Deserialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
enum ReviewedContent {
    Plate,
    ProseOnly { paragraphs: Vec<String> },
    Mixed { items: Vec<Region> },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Region {
    Paragraph(String),
    Figure([u32; 4]),
}

fn mixed_page(
    work: &Path,
    page: u32,
    original: &[Block],
    items: Vec<Region>,
    assets: &mut BTreeMap<String, revayat_core::AssetRecord>,
) -> Result<Vec<Block>, IngestError> {
    let [
        Block::Image {
            asset_id,
            width_emu,
            height_emu,
            ..
        },
    ] = original
    else {
        return Err(invalid(
            "OCR review",
            "mixed review requires one native page raster",
        ));
    };
    let asset = assets
        .get(asset_id)
        .ok_or_else(|| invalid("OCR review", "missing page raster"))?;
    let dir = work.join("assets");
    let bytes = read_file(&dir.join(&asset.rel_path), crate::assets::MAX_IMAGE_BYTES)?;
    if sha256_bytes(&bytes) != asset.sha256 {
        return Err(invalid("OCR review", "page raster changed"));
    }
    let (format, w, h) = crate::assets::dimensions(&bytes)?;
    let raster = image::load_from_memory_with_format(&bytes, format)?;
    let mut remaining = u64::from(w) * u64::from(h);
    let mut result = Vec::new();
    let mut figures = 0;
    for (i, item) in items.into_iter().enumerate() {
        let id = format!("p{page:04}-ocr-{i:04}");
        result.push(match item {
            Region::Paragraph(text) if !text.trim().is_empty() => {
                paragraph(id, vec![plain_run(text)])
            }
            Region::Figure([x, y, width, height])
                if width > 0
                    && height > 0
                    && width <= w
                    && height <= h
                    && x <= w - width
                    && y <= h - height =>
            {
                remaining = remaining
                    .checked_sub(u64::from(width) * u64::from(height))
                    .ok_or_else(|| invalid("OCR review", "figure area exceeds page"))?;
                figures += 1;
                let mut png = std::io::Cursor::new(Vec::new());
                raster
                    .crop_imm(x, y, width, height)
                    .write_to(&mut png, image::ImageFormat::Png)?;
                let crop = crate::assets::store_image(&dir, assets, png.get_ref(), false)?;
                Block::Image {
                    id,
                    asset_id: crop.id,
                    width_emu: width_emu * u64::from(width) / u64::from(w),
                    height_emu: height_emu * u64::from(height) / u64::from(h),
                    caption: Vec::new(),
                }
            }
            _ => return Err(invalid("OCR review", "invalid transcript or figure bounds")),
        });
    }
    if figures == 0 || figures == result.len() {
        return Err(invalid(
            "OCR review",
            "mixed content needs text and figures",
        ));
    }
    Ok(result)
}

pub fn read_pdf_with_reviewed_ocr(
    path: &Path,
    work: &Path,
    sidecar_path: &Path,
    review_path: &Path,
) -> Result<BookDocument, IngestError> {
    let sidecar_bytes = read_file(sidecar_path, MAX_OCR_BYTES)?;
    let sidecar: Sidecar = serde_json::from_slice(&sidecar_bytes)?;
    let review_bytes = read_file(review_path, MAX_TEXT_BYTES)?;
    let review: Review = serde_json::from_slice(&review_bytes)?;
    let mut book = read_pdf(path, &work.join("assets"))?;
    if sidecar.schema != "revayat-novel/ocr-sidecar@1"
        || sidecar.recognition != "tesseract-tsv"
        || sidecar.language.trim().is_empty()
        || !sidecar.raster_dpi.is_finite()
        || sidecar.raster_dpi <= 0.0
        || sidecar.source_sha256 != book.source_sha256
        || review.source_sha256 != book.source_sha256
        || review.ocr_sidecar_sha256 != sha256_bytes(&sidecar_bytes)
    {
        return Err(invalid(
            "OCR review",
            "source or recognition identity differs",
        ));
    }
    let scanned = inspect_pdf(path)?.scanned_pages;
    let mut decisions = BTreeMap::new();
    for page in review.pages {
        if decisions.insert(page.page_number, page.content).is_some() {
            return Err(invalid("OCR review", "duplicate reviewed page"));
        }
    }
    if !scanned
        .iter()
        .copied()
        .eq(sidecar.pages.iter().map(|page| page.page_number))
        || !scanned.iter().copied().eq(decisions.keys().copied())
    {
        return Err(invalid(
            "OCR review",
            "every scanned page requires one current decision",
        ));
    }
    let mut retained_assets = BTreeSet::new();
    let mut assets: BTreeMap<_, _> = book
        .assets
        .iter()
        .map(|a| (a.id.clone(), a.clone()))
        .collect();
    for chapter in &mut book.chapters {
        let provenance = chapter
            .provenance
            .as_ref()
            .ok_or_else(|| invalid("OCR review", "missing PDF page provenance"))?;
        let mut blocks = Vec::new();
        let spans = chapter
            .blocks
            .split(|block| matches!(block, Block::PageBreak { .. }));
        for (index, (page, original)) in provenance.pages.iter().zip(spans).enumerate() {
            let number = page.page_number;
            if index > 0 {
                blocks.push(Block::PageBreak {
                    id: format!("p{number:04}-break"),
                });
            }
            match decisions.remove(&number) {
                Some(ReviewedContent::ProseOnly { paragraphs }) => {
                    if paragraphs.is_empty() || paragraphs.iter().any(|text| text.trim().is_empty())
                    {
                        return Err(invalid(
                            "OCR review",
                            format!("empty transcript on page {number}"),
                        ));
                    }
                    for (i, text) in paragraphs.into_iter().enumerate() {
                        blocks.push(paragraph(
                            format!("p{number:04}-ocr-{i:04}"),
                            vec![plain_run(text)],
                        ));
                    }
                }
                Some(ReviewedContent::Mixed { items }) => {
                    for block in mixed_page(work, number, original, items, &mut assets)? {
                        if let Block::Image { asset_id, .. } = &block {
                            retained_assets.insert(asset_id.clone());
                        }
                        blocks.push(block);
                    }
                }
                Some(ReviewedContent::Plate) | None => {
                    for block in original {
                        if let Block::Image { asset_id, .. } = block {
                            retained_assets.insert(asset_id.clone());
                        }
                        blocks.push(block.clone());
                    }
                }
            }
        }
        chapter.blocks = blocks;
    }
    book.assets.extend(
        assets
            .into_values()
            .filter(|asset| {
                retained_assets.contains(&asset.id)
                    && !book.assets.iter().any(|old| old.id == asset.id)
            })
            .collect::<Vec<_>>(),
    );
    book.assets
        .retain(|asset| retained_assets.contains(&asset.id));
    book.validate()?;
    write_new(&work.join("ocr_sidecar.json"), &sidecar_bytes)?;
    write_new(&work.join("ocr_review.json"), &review_bytes)?;
    Ok(book)
}

pub fn verify_reviewed_ocr_page(
    work: &Path,
    book_sha256: &str,
    page_number: u32,
    adopted_transcript: bool,
) -> Result<String, IngestError> {
    let sidecar = work.join("ocr_sidecar.json");
    let review_bytes = read_file(&work.join("ocr_review.json"), MAX_TEXT_BYTES)?;
    let approval: Review = serde_json::from_slice(&review_bytes)?;
    let sidecar_sha256 = revayat_core::sha256_file(sidecar)?;
    let mut decisions = approval
        .pages
        .iter()
        .filter(|page| page.page_number == page_number);
    let decision = decisions.next().ok_or_else(|| {
        invalid(
            "OCR review",
            format!("unresolved scanned page {page_number}"),
        )
    })?;
    if approval.source_sha256 != book_sha256
        || approval.ocr_sidecar_sha256 != sidecar_sha256
        || decisions.next().is_some()
        || matches!(decision.content, ReviewedContent::Plate) == adopted_transcript
    {
        return Err(invalid(
            "OCR review",
            format!("stale scanned page {page_number} review"),
        ));
    }
    Ok(sha256_bytes(&review_bytes))
}
