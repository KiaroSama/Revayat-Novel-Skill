use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use revayat_core::{Block, BookDocument, sha256_bytes};
use serde::{Deserialize, Serialize};

use crate::{
    IngestError, OcrLayout, OcrPage, PDF_SOURCE_FILENAME, PdfSourcePage, RasterBasis,
    assets::{
        DerivationBasis, ImageDerivation, MAX_TEXT_BYTES, OCR_DERIVATIONS, paragraph,
        pdf_derivations_name, plain_run, read_file, write_derivations, write_new,
    },
    error::{invalid, io},
    ocr_layout::SuggestedContent,
    pdf::{inspect_pdf_for_review, typeset_geometry},
    read_pdf, stage_pdf_source,
};

pub const MAX_OCR_BYTES: u64 = 128 * 1024 * 1024;
pub const OCR_ADOPTION_FILENAME: &str = "ocr_adoption.json";

struct OcrByteLimit<W> {
    output: W,
    remaining: u64,
    exceeded: bool,
}

impl<W: Write> Write for OcrByteLimit<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            self.exceeded = true;
            return Err(std::io::Error::other("OCR evidence byte budget exhausted"));
        }
        let written = self.output.write(bytes)?;
        self.remaining -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.output.flush()
    }
}

impl<W: Write> OcrByteLimit<W> {
    fn finish(&self, result: Result<(), serde_json::Error>) -> Result<(), IngestError> {
        if self.exceeded {
            return Err(IngestError::Limit(
                "OCR sidecar size (reduce the source scope)",
            ));
        }
        Ok(result?)
    }
}

pub fn charge_ocr_sidecar(remaining: &mut u64, value: &impl Serialize) -> Result<(), IngestError> {
    let mut bounded = OcrByteLimit {
        output: std::io::sink(),
        remaining: *remaining,
        exceeded: false,
    };
    let result = serde_json::to_writer(&mut bounded, value);
    bounded.finish(result)?;
    *remaining = bounded.remaining;
    Ok(())
}

pub fn publish_ocr_sidecar(
    path: &Path,
    sidecar: &impl Serialize,
    limit: u64,
) -> Result<(), IngestError> {
    let mut bounded = OcrByteLimit {
        output: Vec::new(),
        remaining: limit.min(MAX_OCR_BYTES),
        exceeded: false,
    };
    let result = serde_json::to_writer_pretty(&mut bounded, sidecar);
    bounded.finish(result)?;
    write_new(path, &bounded.output)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct AdoptionReceipt {
    version: u8,
    source_sha256: String,
    sidecar_sha256: String,
    review_sha256: String,
    pages: BTreeMap<u32, String>,
}

fn blocks_sha256<'a>(blocks: impl Iterator<Item = &'a Block>) -> Result<String, IngestError> {
    Ok(sha256_bytes(&serde_json::to_vec(
        &blocks.collect::<Vec<_>>(),
    )?))
}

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
    (expected_raster, review_sha256): (Option<&str>, &str),
    assets: &mut BTreeMap<String, revayat_core::AssetRecord>,
    derivations: &mut BTreeSet<ImageDerivation>,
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
    let source_asset_sha256 = asset.sha256.clone();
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
                let display_emu = [
                    width_emu * u64::from(width) / u64::from(w),
                    height_emu * u64::from(height) / u64::from(h),
                ];
                derivations.insert(ImageDerivation {
                    source_asset_sha256: source_asset_sha256.clone(),
                    output_asset_sha256: crop.sha256,
                    display_emu,
                    basis: DerivationBasis::NativePdfCrop {
                        bounds_px: [x, y, width, height],
                        review_sha256: review_sha256.into(),
                    },
                });
                Block::Image {
                    id,
                    asset_id: crop.id,
                    width_emu: display_emu[0],
                    height_emu: display_emu[1],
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
    let (summary, native_rasters) = inspect_pdf_for_review(path)?;
    let mut receipt = AdoptionReceipt {
        version: 1,
        source_sha256: book.source_sha256.clone(),
        sidecar_sha256: sha256_bytes(&sidecar_bytes),
        review_sha256: sha256_bytes(&review_bytes),
        pages: BTreeMap::new(),
    };
    validate_review(
        &sidecar,
        &review,
        &receipt.source_sha256,
        &receipt.sidecar_sha256,
        &summary.scanned_pages,
    )?;
    let mut decisions: BTreeMap<_, _> = review
        .pages
        .into_iter()
        .map(|page| (page.page_number, page.content))
        .collect();
    let layouts: BTreeMap<_, _> = sidecar
        .layout
        .iter()
        .map(|layout| (layout.page_number, layout))
        .collect();
    let mut retained_assets = BTreeSet::new();
    let mut derivations = BTreeSet::new();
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
            let reviewed = decision.is_some();
            let first_block = blocks.len();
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
                    for block in mixed_page(
                        work,
                        number,
                        original,
                        items,
                        (native_hash, &receipt.review_sha256),
                        &mut assets,
                        &mut derivations,
                    )? {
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
            if reviewed {
                receipt
                    .pages
                    .insert(number, blocks_sha256(blocks[first_block..].iter())?);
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
    if !decisions.is_empty() {
        return Err(invalid("OCR review", "reviewed page has no source blocks"));
    }
    write_new(&work.join("ocr_sidecar.json"), &sidecar_bytes)?;
    write_new(&work.join("ocr_review.json"), &review_bytes)?;
    write_new(
        &work.join(OCR_ADOPTION_FILENAME),
        &serde_json::to_vec(&receipt)?,
    )?;
    write_derivations(
        &work.join("assets").join(OCR_DERIVATIONS),
        &receipt.source_sha256,
        &derivations,
    )?;
    Ok(book)
}

pub fn verify_pdf_derivations<'a>(
    work: &Path,
    book: &'a BookDocument,
) -> Result<BTreeSet<&'a str>, IngestError> {
    let source = work.join(PDF_SOURCE_FILENAME);
    if !fs::symlink_metadata(&source).is_ok_and(|metadata| metadata.file_type().is_file()) {
        return Err(invalid(
            "PDF",
            "retained source is unavailable for image derivation verification",
        ));
    }
    let staging = tempfile::tempdir_in(work)
        .map_err(|error| io("stage image derivation verification in", work, error))?;
    let scratch = staging.path();
    stage_pdf_source(&source, scratch, &book.source_sha256)?;
    let staged_pdf = scratch.join(PDF_SOURCE_FILENAME);
    let adoption = work.join(OCR_ADOPTION_FILENAME);
    let expected = if adoption.exists() {
        let replay = read_pdf_with_reviewed_ocr(
            &staged_pdf,
            scratch,
            &work.join("ocr_sidecar.json"),
            &work.join("ocr_review.json"),
        )?;
        compare_derivation_evidence(&adoption, &scratch.join(OCR_ADOPTION_FILENAME))?;
        replay
    } else {
        read_pdf(&staged_pdf, &scratch.join("assets"))?
    };
    for name in [
        pdf_derivations_name(&book.source_sha256).as_str(),
        OCR_DERIVATIONS,
    ] {
        let proof = scratch.join("assets").join(name);
        if proof.is_file() || work.join("assets").join(name).exists() {
            compare_derivation_evidence(&work.join("assets").join(name), &proof)?;
        }
    }
    let expected_assets: BTreeMap<_, _> = expected
        .assets
        .iter()
        .map(|asset| (asset.id.as_str(), asset))
        .collect();
    let original_placements = image_placements(&expected);
    let live_placements = image_placements(book);
    Ok(book
        .assets
        .iter()
        .filter(|asset| {
            let id = asset.id.as_str();
            !asset.original_bytes_preserved
                && expected_assets.get(id).copied() == Some(asset)
                && live_placements
                    .get(id)
                    .is_some_and(|placements| Some(placements) == original_placements.get(id))
        })
        .map(|asset| asset.id.as_str())
        .collect())
}

fn compare_derivation_evidence(live: &Path, replay: &Path) -> Result<(), IngestError> {
    if read_file(live, MAX_TEXT_BYTES)? != read_file(replay, MAX_TEXT_BYTES)? {
        return Err(invalid(
            "PDF",
            "image derivation evidence does not match the verified source",
        ));
    }
    Ok(())
}

fn image_placements(book: &BookDocument) -> BTreeMap<&str, Vec<(&str, u64, u64)>> {
    let mut placements = BTreeMap::<_, Vec<_>>::new();
    for block in book.chapters.iter().flat_map(|chapter| &chapter.blocks) {
        if let Block::Image {
            id,
            asset_id,
            width_emu,
            height_emu,
            ..
        } = block
        {
            placements.entry(asset_id.as_str()).or_default().push((
                id.as_str(),
                *width_emu,
                *height_emu,
            ));
        }
    }
    placements
}

fn validate_review(
    sidecar: &Sidecar,
    review: &Review,
    source_sha256: &str,
    sidecar_sha256: &str,
    scanned: &[u32],
) -> Result<(), IngestError> {
    let has_layout = sidecar.schema == "revayat-novel/ocr-sidecar@2";
    if !(has_layout || sidecar.schema == "revayat-novel/ocr-sidecar@1" && sidecar.layout.is_empty())
        || sidecar.recognition != "tesseract-tsv"
        || sidecar.language.trim().is_empty()
        || !sidecar.raster_dpi.is_finite()
        || sidecar.raster_dpi <= 0.0
        || sidecar.source_sha256 != source_sha256
        || review.source_sha256 != source_sha256
        || review.ocr_sidecar_sha256 != sidecar_sha256
    {
        return Err(invalid(
            "OCR review",
            "source or recognition identity differs",
        ));
    }
    let reviewed: BTreeSet<_> = review.pages.iter().map(|page| page.page_number).collect();
    if reviewed.len() != review.pages.len()
        || !scanned
            .iter()
            .copied()
            .eq(sidecar.pages.iter().map(|page| page.page_number))
        || !scanned.iter().copied().eq(reviewed)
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
    Ok(())
}

pub fn verify_reviewed_ocr_page(
    work: &Path,
    book_sha256: &str,
    page_number: u32,
    adopted_transcript: bool,
) -> Result<String, IngestError> {
    let package = OcrReviewIndex::load(work, book_sha256, page_number)?;
    Ok(package.page_digest(page_number, adopted_transcript)?.into())
}

pub fn verify_ocr_source_page(
    work: &Path,
    subset: &BookDocument,
    page_number: u32,
    adopted_transcript: bool,
) -> Result<String, IngestError> {
    let package = OcrReviewIndex::load(work, &subset.source_sha256, page_number)?;
    Ok(package
        .source_page_digest(subset, page_number, adopted_transcript)?
        .into())
}

/// A validated OCR package for a single page-workflow operation.
pub struct OcrReviewIndex {
    source_sha256: String,
    review_sha256: String,
    adoption_path: PathBuf,
    adoption: Option<AdoptionReceipt>,
    decisions: BTreeMap<u32, bool>,
}

fn verify_decision(
    decisions: &BTreeMap<u32, bool>,
    page_number: u32,
    adopted_transcript: bool,
) -> Result<(), IngestError> {
    let adopted = decisions.get(&page_number).ok_or_else(|| {
        invalid(
            "OCR review",
            format!("unresolved scanned page {page_number}"),
        )
    })?;
    if *adopted != adopted_transcript {
        return Err(invalid(
            "OCR review",
            format!("stale scanned page {page_number} review"),
        ));
    }
    Ok(())
}

impl OcrReviewIndex {
    pub fn load(work: &Path, book_sha256: &str, page_number: u32) -> Result<Self, IngestError> {
        let review_bytes = read_file(&work.join("ocr_review.json"), MAX_TEXT_BYTES)?;
        let sidecar_bytes = read_file(&work.join("ocr_sidecar.json"), MAX_OCR_BYTES)?;
        let approval: Review = serde_json::from_slice(&review_bytes)?;
        let sidecar_sha256 = sha256_bytes(&sidecar_bytes);
        let review_sha256 = sha256_bytes(&review_bytes);
        let decisions: BTreeMap<_, _> = approval
            .pages
            .iter()
            .map(|page| {
                (
                    page.page_number,
                    !matches!(page.content, ReviewedContent::Plate),
                )
            })
            .collect();
        if approval.source_sha256 != book_sha256
            || approval.ocr_sidecar_sha256 != sidecar_sha256
            || decisions.len() != approval.pages.len()
        {
            return Err(invalid(
                "OCR review",
                format!("stale scanned page {page_number} review"),
            ));
        }
        let adoption_path = work.join(OCR_ADOPTION_FILENAME);
        let adoption = match fs::symlink_metadata(&adoption_path) {
            Ok(metadata) if metadata.file_type().is_file() => {
                let receipt: AdoptionReceipt =
                    serde_json::from_slice(&read_file(&adoption_path, MAX_TEXT_BYTES)?)?;
                if receipt.version != 1
                    || receipt.source_sha256 != book_sha256
                    || receipt.sidecar_sha256 != sidecar_sha256
                    || receipt.review_sha256 != review_sha256
                {
                    return Err(invalid(
                        "OCR review",
                        format!("stale OCR adoption receipt on page {page_number}"),
                    ));
                }
                Some(receipt)
            }
            Ok(_) => {
                return Err(invalid(
                    "OCR review",
                    "adoption receipt must be a regular file",
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let scanned: Vec<_> =
                    PdfSourcePage::census(&work.join(PDF_SOURCE_FILENAME), book_sha256)?
                        .into_iter()
                        .filter(|source| source.scanned)
                        .map(|source| source.page_number)
                        .collect();
                let sidecar: Sidecar = serde_json::from_slice(&sidecar_bytes)?;
                validate_review(&sidecar, &approval, book_sha256, &sidecar_sha256, &scanned)?;
                None
            }
            Err(error) => return Err(io("read OCR adoption receipt", &adoption_path, error)),
        };
        Ok(Self {
            source_sha256: approval.source_sha256,
            review_sha256,
            adoption_path,
            adoption,
            decisions,
        })
    }

    pub fn page_digest(
        &self,
        page_number: u32,
        adopted_transcript: bool,
    ) -> Result<&str, IngestError> {
        verify_decision(&self.decisions, page_number, adopted_transcript)?;
        match &self.adoption {
            Some(receipt) if !receipt.pages.contains_key(&page_number) => Err(invalid(
                "OCR review",
                format!("stale OCR adoption receipt on page {page_number}"),
            )),
            None if adopted_transcript => Err(io(
                "read OCR adoption receipt",
                &self.adoption_path,
                std::io::ErrorKind::NotFound.into(),
            )),
            _ => Ok(&self.review_sha256),
        }
    }

    pub fn source_page_digest(
        &self,
        subset: &BookDocument,
        page_number: u32,
        adopted_transcript: bool,
    ) -> Result<&str, IngestError> {
        let digest = self.page_digest(page_number, adopted_transcript)?;
        if self.source_sha256 != subset.source_sha256 {
            return Err(invalid(
                "OCR review",
                format!("stale scanned page {page_number} review"),
            ));
        }
        if let Some(adoption) = &self.adoption {
            let blocks = subset.chapters.iter().flat_map(|chapter| &chapter.blocks);
            if adoption.pages.get(&page_number) != Some(&blocks_sha256(blocks)?) {
                return Err(invalid(
                    "OCR review",
                    format!("adopted source blocks changed on page {page_number}"),
                ));
            }
        }
        Ok(digest)
    }
}
