use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Cursor, Read, Write},
    path::Path,
};

use image::{ImageFormat, ImageReader};
use revayat_core::{AssetRecord, Block, PageGeometry, TextRun, sha256_bytes};
use serde::Serialize;

use crate::{
    IngestError,
    error::{invalid, io},
};

pub(crate) const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const MAX_PIXELS: u64 = 40_000_000;
pub(crate) const MAX_TEXT_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const OCR_DERIVATIONS: &str = "ocr-derivations.json";

pub(crate) fn pdf_derivations_name(source_sha256: &str) -> String {
    format!("pdf-derivations-{source_sha256}.json")
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct ImageDerivation {
    pub source_asset_sha256: String,
    pub output_asset_sha256: String,
    pub display_emu: [u64; 2],
    pub basis: DerivationBasis,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum DerivationBasis {
    DecodedPdfImage {
        transform_bits: [u64; 6],
    },
    NativePdfCrop {
        bounds_px: [u32; 4],
        review_sha256: String,
    },
}

pub(crate) fn write_derivations(
    path: &Path,
    source_sha256: &str,
    records: &std::collections::BTreeSet<ImageDerivation>,
) -> Result<(), IngestError> {
    if !records.is_empty() {
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema": "revayat-novel/image-derivations@1",
            "source_sha256": source_sha256,
            "records": records,
        }))?;
        if bytes.len() as u64 > MAX_TEXT_BYTES {
            return Err(IngestError::Limit("image derivation evidence size"));
        }
        write_new(path, &bytes)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/internal/asset_contracts.rs"]
mod asset_contracts;

pub(crate) fn read_file(path: &Path, limit: u64) -> Result<Vec<u8>, IngestError> {
    // Opening a FIFO can wait indefinitely before handle metadata is available.
    // Preserve ordinary symlink resolution, then check the opened handle as well.
    if !fs::metadata(path)
        .map_err(|e| io("open", path, e))?
        .is_file()
    {
        return Err(IngestError::UnsafePath(path.display().to_string()));
    }
    let file = File::open(path).map_err(|e| io("open", path, e))?;
    if !file
        .metadata()
        .map_err(|e| io("inspect", path, e))?
        .is_file()
    {
        return Err(IngestError::UnsafePath(path.display().to_string()));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| io("read", path, e))?;
    if bytes.len() as u64 > limit {
        return Err(IngestError::Limit("file size"));
    }
    Ok(bytes)
}

pub fn read_utf8_text(path: &Path) -> Result<String, IngestError> {
    String::from_utf8(read_file(path, MAX_TEXT_BYTES)?)
        .map_err(|error| invalid("UTF-8 text", error.utf8_error().to_string()))
}

/// Publish new source material or confirm identical bytes from a previous attempt.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), IngestError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| io("create", parent, e))?;
    let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(|e| io("stage", parent, e))?;
    temp.write_all(bytes).map_err(|e| io("write", path, e))?;
    match temp.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(e)
            if e.error.kind() == std::io::ErrorKind::AlreadyExists
                && fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
                && read_file(path, bytes.len() as u64).is_ok_and(|existing| existing == bytes) =>
        {
            Ok(())
        }
        Err(e) => Err(io("publish without overwriting", path, e.error)),
    }
}

pub(crate) fn check_pixels(width: u32, height: u32) -> Result<(), IngestError> {
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(IngestError::Limit("raster pixel area"));
    }
    Ok(())
}

pub(crate) fn dimensions(bytes: &[u8]) -> Result<(ImageFormat, u32, u32), IngestError> {
    let format = image::guess_format(bytes)?;
    let (w, h) = ImageReader::with_format(Cursor::new(bytes), format).into_dimensions()?;
    check_pixels(w, h)?;
    Ok((format, w, h))
}

pub(crate) fn store_image(
    dir: &Path,
    records: &mut BTreeMap<String, AssetRecord>,
    bytes: &[u8],
    original: bool,
) -> Result<AssetRecord, IngestError> {
    let (format, width_px, height_px) = dimensions(bytes)?;
    let ext = match format {
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Png => "png",
        ImageFormat::Gif => "gif",
        ImageFormat::WebP => "webp",
        ImageFormat::Tiff => "tiff",
        ImageFormat::Bmp => "bmp",
        _ => return Err(invalid("image", "unsupported asset format")),
    };
    let hash = sha256_bytes(bytes);
    let id = format!("image-{hash}");
    if let Some(record) = records.get_mut(&id) {
        record.original_bytes_preserved &= original;
        return Ok(record.clone());
    }
    let rel_path = format!("{id}.{ext}");
    write_new(&dir.join(&rel_path), bytes)?;
    let record = AssetRecord {
        id: id.clone(),
        media_type: format.to_mime_type().into(),
        sha256: hash,
        width_px,
        height_px,
        rel_path,
        original_bytes_preserved: original,
    };
    records.insert(id, record.clone());
    Ok(record)
}

/// Default placement for pageless books: preserve the raster, but constrain
/// its display rectangle to the default body. Authored dimensions and fixed
/// source pages use `natural_image_block` before their own placement logic.
pub(crate) fn image_block(id: String, asset: AssetRecord, alt: &str) -> Block {
    let (w, h) = (u64::from(asset.width_px), u64::from(asset.height_px));
    let mut block = natural_image_block(id, asset, alt);
    let page = PageGeometry::default();
    const EMU_PER_TWIP: u64 = 635;
    let max_width = u64::from(page.width_twips - page.margin_inner_twips - page.margin_outer_twips)
        * EMU_PER_TWIP;
    let max_height =
        u64::from(page.height_twips - page.margin_top_twips - page.margin_bottom_twips)
            * EMU_PER_TWIP;
    if let Block::Image {
        width_emu,
        height_emu,
        ..
    } = &mut block
        && w > 0
        && h > 0
        && (*width_emu > max_width || *height_emu > max_height)
    {
        (*width_emu, *height_emu) = if w * max_height >= h * max_width {
            (max_width, (h * max_width / w).max(1))
        } else {
            ((w * max_height / h).max(1), max_height)
        };
    }
    block
}

pub(crate) fn natural_image_block(id: String, asset: AssetRecord, alt: &str) -> Block {
    Block::Image {
        id,
        asset_id: asset.id,
        width_emu: u64::from(asset.width_px) * 9_525,
        height_emu: u64::from(asset.height_px) * 9_525,
        caption: (!alt.trim().is_empty())
            .then(|| plain_run(alt))
            .into_iter()
            .collect(),
    }
}

pub(crate) fn plain_run(text: impl Into<String>) -> TextRun {
    TextRun {
        text: text.into(),
        ..TextRun::default()
    }
}

pub(crate) fn paragraph(id: String, runs: Vec<TextRun>) -> Block {
    let rtl = runs.iter().any(|r| revayat_core::has_persian(&r.text));
    Block::Paragraph {
        page_break_before: None,
        id,
        runs,
        style: None,
        align: None,
        rtl,
    }
}

pub(crate) fn source_title(path: &Path) -> String {
    path.file_stem()
        .and_then(|p| p.to_str())
        .unwrap_or("Untitled")
        .to_owned()
}

pub(crate) fn canonical_local(
    root: &Path,
    candidate: &Path,
) -> Result<std::path::PathBuf, IngestError> {
    let candidate = candidate
        .canonicalize()
        .map_err(|e| io("resolve", candidate, e))?;
    if !candidate.starts_with(root) {
        return Err(IngestError::UnsafePath(candidate.display().to_string()));
    }
    Ok(candidate)
}

pub(crate) fn uri_part(value: &str) -> Result<String, IngestError> {
    fn hex(b: u8) -> Option<u8> {
        (b as char).to_digit(16).map(|n| n as u8)
    }
    let mut input = value.bytes();
    let mut result = Vec::with_capacity(value.len());
    while let Some(b) = input.next() {
        let b = if b == b'%' {
            let a = input.next().and_then(hex);
            let b = input.next().and_then(hex);
            let (Some(a), Some(b)) = (a, b) else {
                return Err(IngestError::UnsafePath(value.into()));
            };
            a * 16 + b
        } else {
            b
        };
        if matches!(b, b'/' | b'\\' | b':') || b.is_ascii_control() {
            return Err(IngestError::UnsafePath(value.into()));
        }
        result.push(b);
    }
    String::from_utf8(result).map_err(|_| IngestError::UnsafePath(value.into()))
}
