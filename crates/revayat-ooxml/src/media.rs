use std::{collections::BTreeMap, io::Cursor};

use image::{ImageFormat, ImageReader};
use revayat_core::sha256_bytes;
use roxmltree::Node;

use crate::{
    OoxmlError,
    opc::{A, PIC, Package, R, Relationship, W, WP, child, drawing_nodes},
};

#[cfg(test)]
thread_local! {
    static METADATA_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn image_info(
    bytes: &[u8],
) -> Result<(&'static str, &'static str, u32, u32), OoxmlError> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let (kind, ext) = match reader.format() {
        Some(ImageFormat::Png) => ("image/png", "png"),
        Some(ImageFormat::Jpeg) => ("image/jpeg", "jpg"),
        Some(ImageFormat::Gif) => ("image/gif", "gif"),
        Some(ImageFormat::Bmp) => ("image/bmp", "bmp"),
        Some(ImageFormat::Tiff) => ("image/tiff", "tiff"),
        Some(ImageFormat::WebP) => ("image/webp", "webp"),
        _ => {
            return Err(OoxmlError::Image(
                "unknown or unsupported raster encoding".into(),
            ));
        }
    };
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| OoxmlError::Image(e.to_string()))?;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 100_000_000 {
        return Err(OoxmlError::Limit("image dimensions".into()));
    }
    Ok((kind, ext, w, h))
}

pub(crate) struct Media<Bytes = Vec<u8>> {
    pub anchor: Option<String>,
    pub description: Option<String>,
    pub inline_geometry: bool,
    pub bytes: Bytes,
    pub sha256: String,
    pub media_type: &'static str,
    pub extension: &'static str,
    pub width_px: u32,
    pub height_px: u32,
    pub width_emu: u64,
    pub height_emu: u64,
}

#[derive(Clone)]
struct ImageMetadata {
    sha256: String,
    media_type: &'static str,
    extension: &'static str,
    width_px: u32,
    height_px: u32,
}

#[derive(Default)]
pub(crate) struct MediaMetadataCache(BTreeMap<String, ImageMetadata>);

pub(crate) fn resolve_drawing(
    pkg: &mut Package,
    rels: &BTreeMap<String, Relationship>,
    types: &BTreeMap<String, String>,
    n: Node<'_, '_>,
) -> Result<Vec<Media>, OoxmlError> {
    resolve_media(rels, n, |part| read_media(pkg, types, part))
}

impl MediaMetadataCache {
    pub(crate) fn resolve(
        &mut self,
        pkg: &mut Package,
        rels: &BTreeMap<String, Relationship>,
        types: &BTreeMap<String, String>,
        n: Node<'_, '_>,
    ) -> Result<Vec<Media<()>>, OoxmlError> {
        resolve_media(rels, n, |part| {
            if let Some(metadata) = self.0.get(part) {
                return Ok((metadata.clone(), ()));
            }
            let (metadata, _) = read_media(pkg, types, part)?;
            self.0.insert(part.to_owned(), metadata.clone());
            Ok((metadata, ()))
        })
    }
}

fn read_media(
    pkg: &mut Package,
    types: &BTreeMap<String, String>,
    part: &str,
) -> Result<(ImageMetadata, Vec<u8>), OoxmlError> {
    let bytes = pkg.read(part)?;
    #[cfg(test)]
    METADATA_READS.set(METADATA_READS.get() + 1);
    let (media_type, extension, width_px, height_px) = image_info(&bytes)?;
    if types.get(part).map(String::as_str) != Some(media_type) {
        return Err(OoxmlError::Image(format!("wrong content type for {part}")));
    }
    let metadata = ImageMetadata {
        sha256: sha256_bytes(&bytes),
        media_type,
        extension,
        width_px,
        height_px,
    };
    Ok((metadata, bytes))
}

/// Localized artwork is approved as a full rectangular image, not as a fill
/// inset into its drawing box, a tiled surface, or a shaped/clipped picture.
fn full_rectangular_fill(node: Node<'_, '_>) -> bool {
    let Some(picture) = node
        .descendants()
        .find(|part| part.has_tag_name((PIC, "pic")))
    else {
        return false;
    };
    let Some(shape) = child(picture, PIC, "spPr") else {
        return false;
    };
    let Some(fill) = child(picture, PIC, "blipFill") else {
        return false;
    };
    if child(shape, A, "prstGeom").and_then(|part| part.attribute("prst")) != Some("rect")
        || child(shape, A, "custGeom").is_some()
        || child(fill, A, "tile").is_some()
    {
        return false;
    }
    child(fill, A, "stretch")
        .and_then(|stretch| child(stretch, A, "fillRect"))
        .is_some_and(|rectangle| {
            ["l", "t", "r", "b"].into_iter().all(|side| {
                rectangle.attribute(side).is_none_or(|value| {
                    value.strip_suffix('%').unwrap_or(value).parse::<i32>() == Ok(0)
                })
            })
        })
}

fn resolve_media<Bytes>(
    rels: &BTreeMap<String, Relationship>,
    n: Node<'_, '_>,
    mut read: impl FnMut(&str) -> Result<(ImageMetadata, Bytes), OoxmlError>,
) -> Result<Vec<Media<Bytes>>, OoxmlError> {
    drawing_nodes(n)?
        .into_iter()
        .map(|(node, d)| {
            let rel = rels
                .get(d.id)
                .filter(|r| !r.external && r.kind == format!("{R}/image"))
                .ok_or_else(|| {
                    OoxmlError::Package(format!("missing embedded image relationship {}", d.id))
                })?;
            let (metadata, bytes) = read(&rel.target)?;
            let inline_geometry = node.has_tag_name((WP, "inline"))
                && full_rectangular_fill(node)
                && node
                    .descendants()
                    .find(|part| part.has_tag_name((A, "xfrm")))
                    .is_some_and(|transform| {
                        let offset = child(transform, A, "off");
                        let extent = child(transform, A, "ext");
                        ["x", "y"]
                            .into_iter()
                            .all(|axis| offset.and_then(|part| part.attribute(axis)) == Some("0"))
                            && [("cx", d.width_emu), ("cy", d.height_emu)].into_iter().all(
                                |(axis, emu)| {
                                    extent
                                        .and_then(|part| part.attribute(axis))
                                        .and_then(|value| value.parse().ok())
                                        == Some(emu)
                                },
                            )
                    });
            Ok(Media {
                anchor: node
                    .ancestors()
                    .find(|parent| parent.has_tag_name((W, "p")))
                    .and_then(|p| child(p, W, "bookmarkStart"))
                    .and_then(|marker| marker.attribute((W, "name")))
                    .map(str::to_owned),
                description: child(node, WP, "docPr")
                    .and_then(|properties| properties.attribute("descr"))
                    .map(str::to_owned),
                inline_geometry,
                sha256: metadata.sha256,
                bytes,
                media_type: metadata.media_type,
                extension: metadata.extension,
                width_px: metadata.width_px,
                height_px: metadata.height_px,
                width_emu: d.width_emu,
                height_emu: d.height_emu,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "media/reuse_tests.rs"]
mod reuse_tests;
