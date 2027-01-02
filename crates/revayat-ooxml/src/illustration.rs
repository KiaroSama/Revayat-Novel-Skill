use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Cursor, Read},
    path::Path,
};

use image::{
    ColorType, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits,
    codecs::png::PngDecoder, metadata::Orientation,
};
use revayat_core::{Block, BookDocument, is_safe_filename, published_digest, sha256_bytes};
use serde::{Deserialize, Serialize};

use crate::{OoxmlError, opc::MAX_PART};

pub const ILLUSTRATION_PROFILE_FILENAME: &str = "illustration-profile.json";
pub const ILLUSTRATION_PROFILE_PART: &str = "customXml/revayat-illustration-profile.xml";
pub const ILLUSTRATIONS_DIR: &str = "illustrations";
const MAX_PROFILE_BYTES: u64 = 1024 * 1024;
const MAX_PIXELS: u64 = 16_000_000;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IllustrationApproval {
    schema: String,
    book_revision: String,
    placements: Vec<Approval>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    block_id: String,
    asset_id: String,
    original_sha256: String,
    dimensions_px: [u32; 2],
    display_emu: [u64; 2],
    edited_png: String,
    edited_sha256: String,
    mask_png: String,
    mask_sha256: String,
    translated_text: String,
    accessible_description: String,
    reviewer: String,
}

pub struct IllustrationProfile {
    digest: String,
    revision: String,
    pub(crate) entries: BTreeMap<String, Illustration>,
}

pub(crate) struct Illustration {
    pub(crate) target: String,
    pub(crate) sha256: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) description: String,
    pub(crate) original_file: String,
    pub(crate) original_sha256: String,
}

impl IllustrationProfile {
    pub fn load(
        work: &Path,
        book: &BookDocument,
        decode: impl FnOnce(&[u8]) -> Result<IllustrationApproval, OoxmlError>,
    ) -> Result<Self, OoxmlError> {
        let profile_file = work.join(ILLUSTRATION_PROFILE_FILENAME);
        let bytes = read_bounded(&profile_file, MAX_PROFILE_BYTES)
            .map_err(|error| invalid(format!("read {ILLUSTRATION_PROFILE_FILENAME}: {error}")))?;
        let profile = decode(&bytes)?;
        if profile.schema != "revayat-novel/illustration-profile@1" || profile.placements.is_empty()
        {
            return Err(invalid("expected a nonempty version 1 approval profile"));
        }
        let digest = sha256_bytes(&bytes);
        let mut verified = Self {
            digest,
            revision: profile.book_revision,
            entries: BTreeMap::new(),
        };
        verified.validate_revision(book)?;
        let files = work.join(ILLUSTRATIONS_DIR);
        if !fs::symlink_metadata(&files)?.file_type().is_dir() {
            return Err(invalid(
                "approval files require a real illustrations directory",
            ));
        }
        let assets: BTreeMap<_, _> = book
            .assets
            .iter()
            .map(|asset| (asset.id.as_str(), asset))
            .collect();
        let mut drawings = BTreeMap::new();
        for blocks in book
            .chapters
            .iter()
            .map(|chapter| chapter.blocks.as_slice())
            .chain(book.footnotes.iter().map(|note| note.blocks.as_slice()))
        {
            indexed_drawings(blocks, &mut drawings);
        }
        let mut edited_total = 0usize;
        for approval in profile.placements {
            let Some(&Block::Image {
                asset_id,
                width_emu,
                height_emu,
                ..
            }) = drawings.get(approval.block_id.as_str())
            else {
                return Err(invalid("placement does not name a current image block"));
            };
            let asset = assets
                .get(asset_id.as_str())
                .ok_or_else(|| invalid("placement asset is missing"))?;
            if asset_id != &approval.asset_id
                || asset.sha256 != approval.original_sha256
                || [asset.width_px, asset.height_px] != approval.dimensions_px
                || [*width_emu, *height_emu] != approval.display_emu
                || !is_safe_filename(&asset.rel_path)
                || !is_safe_filename(&approval.edited_png)
                || !is_safe_filename(&approval.mask_png)
                || verified.entries.contains_key(&approval.block_id)
                || ![
                    &approval.accessible_description,
                    &approval.translated_text,
                    &approval.reviewer,
                ]
                .into_iter()
                .all(|text| {
                    !text.trim().is_empty()
                        && text.len() <= 4096
                        && !text.chars().any(char::is_control)
                })
            {
                return Err(invalid(
                    "approval must name one current placement, source digest, geometry, lettering, accessible description and reviewer",
                ));
            }
            let [width, height] = approval.dimensions_px;
            if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
                return Err(invalid("placement exceeds the illustration pixel limit"));
            }
            let original = read_bounded(&work.join("assets").join(&asset.rel_path), MAX_PART)?;
            let edited = read_bounded(&files.join(&approval.edited_png), MAX_PART)?;
            let mask = read_bounded(&files.join(&approval.mask_png), MAX_PART)?;
            if sha256_bytes(&original) != approval.original_sha256
                || sha256_bytes(&edited) != approval.edited_sha256
                || sha256_bytes(&mask) != approval.mask_sha256
            {
                return Err(invalid(
                    "original, derivative or mask bytes differ from approval",
                ));
            }
            edited_total += edited.len();
            if edited_total > 128 * 1024 * 1024 {
                return Err(invalid(
                    "approved derivatives exceed the cumulative byte limit",
                ));
            }
            compare_pixels(&original, &edited, &mask, approval.dimensions_px)?;
            verified.entries.insert(
                approval.block_id,
                Illustration {
                    target: format!("media/revayat-illustration-{}.png", approval.edited_sha256),
                    sha256: approval.edited_sha256,
                    bytes: edited,
                    description: approval.accessible_description,
                    original_file: asset.rel_path.clone(),
                    original_sha256: approval.original_sha256,
                },
            );
        }
        Ok(verified)
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }

    pub fn placement_ids(&self) -> BTreeSet<&str> {
        self.entries.keys().map(String::as_str).collect()
    }

    pub(crate) fn validate_revision(&self, book: &BookDocument) -> Result<(), OoxmlError> {
        if published_digest(book)? != self.revision {
            return Err(invalid("approval does not match the current book revision"));
        }
        Ok(())
    }

    pub(crate) fn stamp(&self) -> String {
        format!(
            r#"<illustrationProfile xmlns="urn:revayat-novel:illustration-profile:v1" sha256="{}"/>"#,
            self.digest
        )
    }
}

fn indexed_drawings<'a>(blocks: &'a [Block], out: &mut BTreeMap<&'a str, &'a Block>) {
    for block in blocks {
        if let Block::Image { id, .. } = block {
            out.insert(id, block);
        } else if let Block::Table { rows, .. } = block {
            for cell in rows.iter().flat_map(|row| &row.cells) {
                indexed_drawings(&cell.blocks, out);
            }
        }
    }
}

fn invalid(detail: impl AsRef<str>) -> OoxmlError {
    OoxmlError::Image(format!("illustration profile: {}", detail.as_ref()))
}

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, OoxmlError> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() > limit {
        return Err(invalid(
            "input must be a regular file within the byte limit",
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid("input exceeds the byte limit"));
    }
    Ok(bytes)
}

fn decoded(
    mut decoder: impl ImageDecoder,
    dimensions: [u32; 2],
) -> Result<(DynamicImage, Option<Vec<u8>>), OoxmlError> {
    let [w, h] = dimensions;
    if decoder.dimensions() != (w, h)
        || !matches!(
            decoder.color_type(),
            ColorType::L8 | ColorType::La8 | ColorType::Rgb8 | ColorType::Rgba8
        )
        || decoder.orientation().map_err(decode_error)? != Orientation::NoTransforms
    {
        return Err(invalid(
            "expected native dimensions, eight-bit channels and upright samples",
        ));
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(w);
    limits.max_image_height = Some(h);
    limits.max_alloc = Some(MAX_PIXELS * 8);
    decoder.set_limits(limits).map_err(decode_error)?;
    let profile = decoder.icc_profile().map_err(decode_error)?;
    Ok((
        DynamicImage::from_decoder(decoder).map_err(decode_error)?,
        profile,
    ))
}

fn decode_error(error: image::ImageError) -> OoxmlError {
    invalid(format!("could not decode image: {error}"))
}

fn png(bytes: &[u8]) -> Result<PngDecoder<Cursor<&[u8]>>, OoxmlError> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_PIXELS as u32);
    limits.max_image_height = Some(MAX_PIXELS as u32);
    limits.max_alloc = Some(MAX_PIXELS * 8);
    let decoder = PngDecoder::with_limits(Cursor::new(bytes), limits).map_err(decode_error)?;
    if decoder.is_apng().map_err(decode_error)? {
        return Err(invalid(
            "animated PNG cannot serve as a source, derivative or mask",
        ));
    }
    Ok(decoder)
}

fn compare_pixels(
    original: &[u8],
    edited: &[u8],
    mask: &[u8],
    dimensions: [u32; 2],
) -> Result<(), OoxmlError> {
    let reader = ImageReader::new(Cursor::new(original)).with_guessed_format()?;
    let (source, source_profile, source_gamma) = match reader.format() {
        Some(ImageFormat::Png) => {
            let decoder = png(original)?;
            let gamma = decoder.gamma_value().map_err(decode_error)?;
            let (image, profile) = decoded(decoder, dimensions)?;
            (image, profile, gamma)
        }
        Some(ImageFormat::Jpeg | ImageFormat::Bmp) => {
            let (image, profile) =
                decoded(reader.into_decoder().map_err(decode_error)?, dimensions)?;
            (image, profile, None)
        }
        _ => {
            return Err(invalid(
                "localization requires a single-frame PNG, JPEG or BMP source",
            ));
        }
    };
    let derivative = png(edited)?;
    let gamma = derivative.gamma_value().map_err(decode_error)?;
    let (edited, profile) = decoded(derivative, dimensions)?;
    if source_profile != profile || source_gamma != gamma {
        return Err(invalid(
            "derivative color profile or gamma differs from the source",
        ));
    }
    let mask = png(mask)?;
    if mask.color_type() != ColorType::L8 {
        return Err(invalid("mask must be an eight-bit grayscale PNG"));
    }
    let (mask, _) = decoded(mask, dimensions)?;
    let mask = mask.into_luma8();
    let source = source.into_rgba8();
    let edited = edited.into_rgba8();
    let mut differs = false;
    for (index, ((original, edited), allowed)) in source
        .pixels()
        .zip(edited.pixels())
        .zip(mask.as_raw())
        .enumerate()
    {
        if !matches!(allowed, 0 | 255) {
            return Err(invalid("mask pixels must be exactly black or white"));
        }
        if original != edited {
            if *allowed == 0 {
                let width = dimensions[0] as usize;
                return Err(invalid(format!(
                    "pixel outside the approved mask changed at ({}, {})",
                    index % width,
                    index / width
                )));
            }
            differs = true;
        }
    }
    // Pixel preservation is vacuous if every source pixel is approved for
    // alteration. Require some protected artwork on this placement.
    if !mask.as_raw().contains(&0) {
        return Err(invalid("mask must contain protected pixels"));
    }
    if !differs {
        return Err(invalid("derivative contains no approved lettering edit"));
    }
    Ok(())
}

pub(crate) fn check_package(
    package: &mut crate::Package,
    rels: &BTreeMap<String, crate::Relationship>,
    main: &str,
    illustrations: Option<&IllustrationProfile>,
    report: &mut revayat_core::Report,
) -> Result<(), OoxmlError> {
    use crate::opc::R;
    let problem = |report: &mut revayat_core::Report, code: &str, part: &str, detail: &str| {
        report.add(revayat_core::Severity::Error, code, part, detail);
    };
    match (illustrations, package.contains(ILLUSTRATION_PROFILE_PART)) {
        (None, true) => problem(
            report,
            "illustration-profile-required",
            main,
            "approved illustration evidence is required for this edition",
        ),
        (Some(illustrations), stamped) => {
            let related = rels.values().any(|rel| {
                !rel.external
                    && rel.target == ILLUSTRATION_PROFILE_PART
                    && rel.kind == format!("{R}/customXml")
            });
            if !stamped
                || !related
                || package.xml(ILLUSTRATION_PROFILE_PART)? != illustrations.stamp()
            {
                problem(
                    report,
                    "illustration-profile-stamp",
                    main,
                    "DOCX illustration profile differs from approved evidence",
                );
            }
            let mut originals = BTreeSet::new();
            for image in illustrations.entries.values() {
                if !originals.insert(&image.original_file) {
                    continue;
                }
                let part = format!("word/media/{}", image.original_file);
                if !package.contains(&part)
                    || revayat_core::sha256_bytes(&package.read(&part)?) != image.original_sha256
                {
                    problem(
                        report,
                        "illustration-original",
                        &part,
                        "retained original media differs from the approved source",
                    );
                }
            }
        }
        (None, false) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use image::{GrayImage, Luma, Rgba, RgbaImage};

    use super::*;

    fn png_bytes(image: DynamicImage) -> Result<Vec<u8>, image::ImageError> {
        let mut output = Cursor::new(Vec::new());
        image.write_to(&mut output, ImageFormat::Png)?;
        Ok(output.into_inner())
    }

    fn write_approved_fixture(
        work: &Path,
    ) -> Result<(BookDocument, IllustrationProfile), Box<dyn std::error::Error>> {
        let source = png_bytes(RgbaImage::from_pixel(2, 1, Rgba([90, 40, 30, 230])).into())?;
        let mut edited = RgbaImage::from_pixel(2, 1, Rgba([90, 40, 30, 230]));
        edited.put_pixel(1, 0, Rgba([15, 30, 60, 230]));
        let edited = png_bytes(edited.into())?;
        let hash = sha256_bytes(&source);
        fs::write(work.join("source.png"), &source)?;
        let mut book = BookDocument::new(
            revayat_core::SourceFormat::Html,
            sha256_bytes(b"synthetic"),
            "Sample",
            "en",
        );
        book.assets.push(revayat_core::AssetRecord {
            id: "source".into(),
            media_type: "image/png".into(),
            sha256: hash.clone(),
            width_px: 2,
            height_px: 1,
            rel_path: "source.png".into(),
            original_bytes_preserved: true,
        });
        book.chapters.push(revayat_core::Chapter {
            id: "chapter".into(),
            index: 1,
            title: "Sample".into(),
            blocks: vec![Block::Image {
                id: "picture".into(),
                asset_id: "source".into(),
                width_emu: 20000,
                height_emu: 10000,
                caption: vec![],
            }],
            ..Default::default()
        });
        let profile = IllustrationProfile {
            digest: sha256_bytes(b"approved profile"),
            revision: published_digest(&book)?,
            entries: BTreeMap::from([(
                "picture".into(),
                Illustration {
                    target: "media/edited.png".into(),
                    sha256: sha256_bytes(&edited),
                    bytes: edited,
                    description: "Sample lettering".into(),
                    original_file: "source.png".into(),
                    original_sha256: hash,
                },
            )]),
        };
        let docx = work.join("approved.docx");
        crate::BuildOptions {
            assets_dir: work.into(),
            ..Default::default()
        }
        .build_with_profiles(&book, &docx, None, Some(&profile), |_| Ok(()))?;
        Ok((book, profile))
    }

    #[test]
    fn illustration_profile_qa_refuses_a_stripped_stamp() -> Result<(), Box<dyn std::error::Error>>
    {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = tmp.path();
        let (book, profile) = write_approved_fixture(work)?;
        let docx = work.join("approved.docx");
        let valid = crate::check_docx_with_profiles(&docx, Some(&book), None, Some(&profile))?;
        assert!(valid.summary(None).ok);
        let stripped = work.join("stripped.docx");
        let mut output = zip::ZipWriter::new(File::create(&stripped)?);
        let mut package = crate::Package::open(&docx)?;
        for part in package
            .names()
            .filter(|name| *name != ILLUSTRATION_PROFILE_PART)
            .map(str::to_owned)
            .collect::<Vec<_>>()
        {
            let data = if matches!(
                part.as_str(),
                "[Content_Types].xml" | "word/_rels/document.xml.rels"
            ) {
                package
                    .xml(&part)?
                    .split_inclusive('>')
                    .filter(|tag| !tag.contains("revayat-illustration-profile.xml"))
                    .collect::<String>()
                    .into_bytes()
            } else {
                package.read(&part)?
            };
            crate::opc::write_part(&mut output, &part, data)?;
        }
        output.finish()?;
        let result = crate::check_docx_with_profiles(&stripped, Some(&book), None, Some(&profile))?;
        assert!(!result.summary(None).ok);
        assert!(
            result
                .findings
                .iter()
                .any(|finding| finding.code == "illustration-profile-stamp")
        );
        Ok(())
    }

    #[test]
    fn illustration_profile_qa_requires_rectangular_full_picture_fill()
    -> Result<(), Box<dyn std::error::Error>> {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = tmp.path();
        let (book, profile) = write_approved_fixture(work)?;
        let approved = work.join("approved.docx");
        let valid =
            crate::check_docx_with_profiles(&approved, Some(&book), None, Some(&profile))?;
        assert!(valid.summary(None).ok);
        for (file, before, after, accepted) in [
            (
                "zero-offset.docx",
                "<a:fillRect/>",
                r#"<a:fillRect l="0" t="0%"/>"#,
                true,
            ),
            (
                "inset.docx",
                "<a:fillRect/>",
                r#"<a:fillRect r="25000"/>"#,
                false,
            ),
            (
                "outset.docx",
                "<a:fillRect/>",
                r#"<a:fillRect l="-10000"/>"#,
                false,
            ),
            ("ellipse.docx", r#"prst="rect""#, r#"prst="ellipse""#, false),
            (
                "tiled.docx",
                "<a:stretch><a:fillRect/></a:stretch>",
                "<a:tile/>",
                false,
            ),
        ] {
            let changed = work.join(file);
            let mut package = crate::Package::open(&approved)?;
            let mut output = zip::ZipWriter::new(File::create(&changed)?);
            for part in package.names().map(str::to_owned).collect::<Vec<_>>() {
                let data = if part == "word/document.xml" {
                    let xml = package.xml(&part)?;
                    assert_eq!(xml.matches(before).count(), 1, "{file}");
                    xml.replacen(before, after, 1).into_bytes()
                } else {
                    package.read(&part)?
                };
                crate::opc::write_part(&mut output, &part, data)?;
            }
            output.finish()?;
            let result =
                crate::check_docx_with_profiles(&changed, Some(&book), None, Some(&profile))?;
            assert_eq!(result.summary(None).ok, accepted, "{file}");
            assert_eq!(
                result
                    .findings
                    .iter()
                    .any(|finding| finding.code == "image-integrity"),
                !accepted,
                "{file}"
            );
        }
        Ok(())
    }

    #[test]
    fn illustration_profile_keeps_textured_paper_and_alpha_outside_lettering()
    -> Result<(), Box<dyn std::error::Error>> {
        let original = RgbaImage::from_fn(20, 12, |x, y| {
            let texture = ((3 * x + 7 * y) % 13) as u8;
            Rgba([218 + texture, 202 + texture, 188 + texture, 225])
        });
        let mut derivative = original.clone();
        let mut mask = GrayImage::new(20, 12);
        for x in 3..15 {
            derivative.put_pixel(x, 6, Rgba([28, 39, 50, 225]));
            mask.put_pixel(x, 6, Luma([255]));
        }
        let source = png_bytes(original.into())?;
        let approved_mask = png_bytes(mask.clone().into())?;
        compare_pixels(
            &source,
            &png_bytes(derivative.clone().into())?,
            &approved_mask,
            [20, 12],
        )?;
        derivative.get_pixel_mut(18, 6)[3] = 224;
        assert!(
            compare_pixels(
                &source,
                &png_bytes(derivative.clone().into())?,
                &approved_mask,
                [20, 12]
            )
            .is_err_and(|error| error.to_string().contains("(18, 6)"))
        );
        mask.put_pixel(2, 2, Luma([128]));
        assert!(
            compare_pixels(
                &source,
                &png_bytes(derivative.into())?,
                &png_bytes(mask.into())?,
                [20, 12]
            )
            .is_err_and(|error| error.to_string().contains("exactly black or white"))
        );
        Ok(())
    }
}
