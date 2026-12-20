use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use revayat_core::{Block, BookDocument, sha256_bytes};
use serde::Deserialize;

use crate::{
    IngestError, OcrLayout, OcrPage, RasterBasis,
    assets::{MAX_TEXT_BYTES, paragraph, plain_run, read_file, write_new},
    error::invalid,
    ocr_layout::SuggestedContent,
    pdf::{inspect_pdf_for_review, typeset_geometry},
    read_pdf,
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
    #[serde(default)]
    layout: Vec<OcrLayout>,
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
    ProseOnly {
        paragraphs: Vec<String>,
        #[serde(default)]
        rejected_illustration_candidates: bool,
    },
    Mixed {
        items: Vec<Region>,
        #[serde(default)]
        native_raster_sha256: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Region {
    Paragraph(String),
    Figure(ReviewedFigure),
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum ReviewedFigure {
    Bounds([u32; 4]),
    WithCaption { bbox_px: [u32; 4], caption: String },
}

fn mixed_page(
    work: &Path,
    page: u32,
    original: &[Block],
    items: Vec<Region>,
    expected_raster: Option<&str>,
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
    if expected_raster.is_some_and(|hash| hash != asset.sha256) {
        return Err(invalid(
            "OCR review",
            "reviewed native raster differs from the extracted page raster",
        ));
    }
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
    let mut seen = BTreeSet::new();
    for (i, item) in items.into_iter().enumerate() {
        let id = format!("p{page:04}-ocr-{i:04}");
        result.push(match item {
            Region::Paragraph(text) if !text.trim().is_empty() => {
                paragraph(id, vec![plain_run(text)])
            }
            Region::Figure(figure) => {
                let ([x, y, width, height], caption) = match figure {
                    ReviewedFigure::Bounds(bounds) => (bounds, Vec::new()),
                    ReviewedFigure::WithCaption { bbox_px, caption }
                        if !caption.trim().is_empty() =>
                    {
                        (bbox_px, vec![plain_run(caption)])
                    }
                    ReviewedFigure::WithCaption { .. } => {
                        return Err(invalid("OCR review", "empty illustration caption"));
                    }
                };
                if width == 0
                    || height == 0
                    || width > w
                    || height > h
                    || x > w - width
                    || y > h - height
                    || !seen.insert([x, y, width, height])
                {
                    return Err(invalid("OCR review", "invalid or duplicate figure bounds"));
                }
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
                    caption,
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

fn reviewed_native_hash<'a>(
    layout: Option<&'a OcrLayout>,
    supplied: Option<&'a str>,
) -> Result<Option<&'a str>, IngestError> {
    match layout.map(|layout| (layout.raster_basis, layout.raster_sha256.as_str())) {
        Some((RasterBasis::NativePdfImage, hash)) if supplied.is_none_or(|supplied| supplied == hash) => Ok(Some(hash)),
        Some((RasterBasis::NativePdfImage, _)) => Err(invalid("OCR review", "manual figure coordinates name a different native raster")),
        Some(_) => supplied.map(Some).ok_or_else(|| invalid("OCR review", "rendered OCR coordinates require the reviewed native raster SHA-256 for a mixed page")),
        None => Ok(supplied),
    }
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
    let has_layout = sidecar.schema == "revayat-novel/ocr-sidecar@2";
    if !(has_layout || sidecar.schema == "revayat-novel/ocr-sidecar@1" && sidecar.layout.is_empty())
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
    let (summary, native_rasters) = inspect_pdf_for_review(path)?;
    let scanned = &summary.scanned_pages;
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
    if has_layout
        && (sidecar.layout.len() != sidecar.pages.len()
            || sidecar
                .layout
                .iter()
                .zip(&sidecar.pages)
                .any(|(layout, page)| {
                    layout.page_number != page.page_number
                        || (layout.width_px, layout.height_px) != (page.width_px, page.height_px)
                        || layout.raster_basis == RasterBasis::SourceImage
                        || layout.raster_sha256.len() != 64
                        || !layout
                            .raster_sha256
                            .bytes()
                            .all(|byte| byte.is_ascii_hexdigit())
                }))
    {
        return Err(invalid(
            "OCR review",
            "layout evidence does not match the recognition pages",
        ));
    }
    let layouts: BTreeMap<_, _> = sidecar
        .layout
        .iter()
        .map(|layout| (layout.page_number, layout))
        .collect();
    let mut retained_assets = BTreeSet::new();
    let mut assets: BTreeMap<_, _> = book
        .assets
        .iter()
        .map(|a| (a.id.clone(), a.clone()))
        .collect();
    for chapter in &mut book.chapters {
        let provenance = chapter
            .provenance
            .as_mut()
            .ok_or_else(|| invalid("OCR review", "missing PDF page provenance"))?;
        let mut blocks = Vec::new();
        let spans = chapter
            .blocks
            .split(|block| matches!(block, Block::PageBreak { .. }));
        for (index, (page, original)) in provenance.pages.iter_mut().zip(spans).enumerate() {
            let number = page.page_number;
            if index > 0 {
                blocks.push(Block::PageBreak {
                    id: format!("p{number:04}-break"),
                });
            }
            let decision = decisions.remove(&number);
            let layout = layouts.get(&number).copied();
            if matches!(
                decision,
                Some(ReviewedContent::ProseOnly { .. } | ReviewedContent::Mixed { .. })
            ) {
                let geometry = summary
                    .pages
                    .get(number.saturating_sub(1) as usize)
                    .ok_or_else(|| invalid("OCR review", "missing source page geometry"))?;
                let geometry = typeset_geometry(geometry.width_pt, geometry.height_pt, true)?;
                if number == 1 {
                    book.page_geometry = geometry;
                }
                page.geometry = Some(geometry);
            }
            match decision {
                Some(ReviewedContent::ProseOnly {
                    paragraphs,
                    rejected_illustration_candidates,
                }) => {
                    if !rejected_illustration_candidates
                        && layout.is_some_and(|layout| {
                            layout.regions.iter().any(|region| {
                                region.content == SuggestedContent::IllustrationCandidate
                            })
                        })
                    {
                        return Err(invalid(
                            "OCR review",
                            "confirm the illustration suggestions on this page before accepting prose-only",
                        ));
                    }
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
                Some(ReviewedContent::Mixed {
                    items,
                    native_raster_sha256,
                }) => {
                    if !native_rasters.contains(&number) {
                        return Err(invalid(
                            "OCR review",
                            "mixed review requires one upright native raster filling the source page",
                        ));
                    }
                    let native_hash =
                        reviewed_native_hash(layout, native_raster_sha256.as_deref())?;
                    for block in
                        mixed_page(work, number, original, items, native_hash, &mut assets)?
                    {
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
