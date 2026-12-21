use std::io::Cursor;

use hayro_interpret::{CacheKey, Image, ImageData, ImageDrawProps, LumaData, kurbo::Rect};
use hayro_syntax::Filter;
use image::{DynamicImage, ImageBuffer, ImageFormat};
use revayat_core::{AssetRecord, sha256_bytes};

use crate::{
    IngestError,
    assets::{DerivationBasis, ImageDerivation, check_pixels, store_image},
    error::invalid,
};

use super::{Content, PageContent};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum Orientation {
    Upright,
    Clockwise,
    UpsideDown,
    Counterclockwise,
}

impl Orientation {
    fn from_transform(values: [f64; 6], width: u32, height: u32) -> Option<Self> {
        let [a, b, c, d, ..] = values;
        let width = f64::from(width);
        let height = f64::from(height);
        if (b * width).abs() < 0.001 && (c * height).abs() < 0.001 {
            if a > 0.0 && d > 0.0 {
                return Some(Self::Upright);
            }
            if a < 0.0 && d < 0.0 {
                return Some(Self::UpsideDown);
            }
        }
        if (a * width).abs() < 0.001 && (d * height).abs() < 0.001 {
            if b > 0.0 && c < 0.0 {
                return Some(Self::Clockwise);
            }
            if b < 0.0 && c > 0.0 {
                return Some(Self::Counterclockwise);
            }
        }
        None
    }
}

impl PageContent<'_, '_> {
    pub(super) fn collect_image(&mut self, img: Image<'_, '_>, props: ImageDrawProps<'_>) {
        let Image::Raster(image) = img else {
            self.native_raster_reliable = false;
            return;
        };
        let placed = props.transform.transform_rect_bbox(Rect::new(
            0.0,
            0.0,
            f64::from(image.width()),
            f64::from(image.height()),
        ));
        let transform = props.transform.as_coeffs();
        let orientation = Orientation::from_transform(transform, image.width(), image.height());
        self.native_raster_reliable &= self.image_bounds.as_ref().is_some_and(Vec::is_empty)
            && orientation == Some(Orientation::Upright)
            && (placed.x0 - self.area.x0).abs() < 0.001
            && (placed.y0 - self.area.y0).abs() < 0.001
            && (placed.x1 - self.area.x1).abs() < 0.001
            && (placed.y1 - self.area.y1).abs() < 0.001;
        let rect = placed.intersect(self.area);
        let finite = [placed.x0, placed.y0, placed.x1, placed.y1]
            .into_iter()
            .all(f64::is_finite);
        let clipped = [
            placed.x0 - rect.x0,
            placed.y0 - rect.y0,
            placed.x1 - rect.x1,
            placed.y1 - rect.y1,
        ]
        .into_iter()
        .any(|delta| delta.abs() >= 0.001);
        if finite && rect.area() == 0.0 {
            return;
        }
        if let Some(bounds) = &mut self.image_bounds {
            if !finite || bounds.len() == 256 {
                self.image_bounds = None;
                self.native_raster_reliable = false;
            } else if rect.area() > 0.0 && !bounds.contains(&rect) {
                bounds.push(rect);
            }
        }
        let Some(output) = self.image_output.as_deref_mut() else {
            return;
        };
        if self.error.is_some() {
            return;
        }
        let result = (|| {
            if output.derivations.is_none() && !self.native_raster_reliable {
                return Ok(None);
            }
            if !finite || self.clip_depth > 0 || clipped {
                return Err(invalid(
                    "PDF image",
                    "clipped PDF image placement requires a faithful visible-area derivative",
                ));
            }
            let orientation = orientation
                .ok_or_else(|| invalid("PDF image", "unsupported PDF image transform"))?;
            let key = (image.cache_key(), orientation);
            if let Some(asset) = output.seen.get(&key) {
                return Ok(Some(asset.clone()));
            }
            check_pixels(image.width(), image.height())?;
            let stream = image.stream();
            let dict = stream.dict();
            use hayro_syntax::object::dict::keys::{DECODE, MASK, SMASK};
            let original = orientation == Orientation::Upright
                && stream.filters().as_slice() == [Filter::DctDecode]
                && !dict.contains_key(DECODE)
                && !dict.contains_key(MASK)
                && !dict.contains_key(SMASK);
            let asset = if original {
                store_image(output.dir, &mut output.records, &stream.raw_data(), true)?
            } else {
                let mut pixels = None;
                image.with_rgba(|data, alpha| pixels = Some((data, alpha)), None);
                let (data, alpha) = pixels
                    .ok_or_else(|| invalid("PDF image", "image decoder returned no pixels"))?;
                store_image(
                    output.dir,
                    &mut output.records,
                    &lossless_png(data, alpha, orientation)?,
                    false,
                )?
            };
            output.seen.insert(key, asset.clone());
            Ok(Some(asset))
        })();
        match result {
            Ok(Some(asset)) => {
                if !asset.original_bytes_preserved
                    && let Some(records) = &mut output.derivations
                {
                    records.insert(ImageDerivation {
                        source_asset_sha256: sha256_bytes(&image.stream().raw_data()),
                        output_asset_sha256: asset.sha256.clone(),
                        display_emu: image_dimensions_emu(&asset, rect),
                        basis: DerivationBasis::DecodedPdfImage {
                            transform_bits: transform.map(f64::to_bits),
                        },
                    });
                }
                self.content.push(Content::Image(asset, rect));
            }
            Ok(None) => {}
            Err(error) => self.error = Some(error),
        }
    }
}

pub(super) fn lossless_png(
    data: ImageData,
    alpha: Option<LumaData>,
    orientation: Orientation,
) -> Result<Vec<u8>, IngestError> {
    let (width, height) = (data.width(), data.height());
    check_pixels(width, height)?;
    let alpha = alpha
        .map(|a| {
            if (a.width, a.height) != (width, height) {
                return Err(invalid("PDF image", "alpha and image dimensions differ"));
            }
            Ok(a.data)
        })
        .transpose()?;
    let img = match (data, alpha) {
        (ImageData::Rgb(rgb), None) => {
            ImageBuffer::from_raw(width, height, rgb.data).map(DynamicImage::ImageRgb8)
        }
        (ImageData::Luma(gray), None) => {
            ImageBuffer::from_raw(width, height, gray.data).map(DynamicImage::ImageLuma8)
        }
        (ImageData::Rgb(rgb), Some(alpha)) => {
            let values = rgb
                .data
                .as_chunks::<3>()
                .0
                .iter()
                .zip(alpha)
                .flat_map(|(p, a)| [p[0], p[1], p[2], a])
                .collect();
            ImageBuffer::from_raw(width, height, values).map(DynamicImage::ImageRgba8)
        }
        (ImageData::Luma(gray), Some(alpha)) => {
            let values = gray
                .data
                .into_iter()
                .zip(alpha)
                .flat_map(|(l, a)| [l, a])
                .collect();
            ImageBuffer::from_raw(width, height, values).map(DynamicImage::ImageLumaA8)
        }
    }
    .ok_or_else(|| invalid("PDF image", "pixel buffer does not match dimensions"))?;
    let img = match orientation {
        Orientation::Upright => img,
        Orientation::Clockwise => img.rotate90(),
        Orientation::UpsideDown => img.rotate180(),
        Orientation::Counterclockwise => img.rotate270(),
    };
    let mut png = Cursor::new(Vec::new());
    img.write_to(&mut png, ImageFormat::Png)?;
    Ok(png.into_inner())
}

pub(super) fn image_dimensions_emu(asset: &AssetRecord, rect: Rect) -> [u64; 2] {
    let emu = |extent: f64, pixels: u32| {
        if extent > 0.0 {
            (extent * 12_700.0).round().max(1.0) as u64
        } else {
            u64::from(pixels) * 9_525
        }
    };
    [
        emu(rect.width(), asset.width_px),
        emu(rect.height(), asset.height_px),
    ]
}
