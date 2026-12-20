use std::{
    collections::{BTreeMap, VecDeque},
    io::Cursor,
    path::Path,
};

use image::{ImageReader, Limits};
use revayat_core::sha256_bytes;
use serde::{Deserialize, Serialize};

use crate::{
    IngestError, OcrPage,
    assets::{MAX_IMAGE_BYTES, dimensions, read_file},
    error::invalid,
};

const GRID_LIMIT: u32 = 192;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RasterBasis {
    NativePdfImage,
    RenderedPdfPage,
    SourceImage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OcrLayout {
    pub page_number: u32,
    pub raster_basis: RasterBasis,
    pub raster_sha256: String,
    pub width_px: u32,
    pub height_px: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_image: Option<String>,
    pub regions: Vec<LayoutRegion>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutRegion {
    pub bbox_px: [u32; 4],
    pub content: SuggestedContent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SuggestedContent {
    OcrLine {
        token_indices: Vec<usize>,
        minimum_confidence: Option<f32>,
    },
    IllustrationCandidate,
}

pub fn scan_layout(
    raster: &Path,
    page: &OcrPage,
    raster_basis: RasterBasis,
) -> Result<OcrLayout, IngestError> {
    let bytes = read_file(raster, MAX_IMAGE_BYTES)?;
    let (format, width_px, height_px) = dimensions(&bytes)?;
    if page.page_number == 0 || (width_px, height_px) != (page.width_px, page.height_px) {
        return Err(invalid(
            "OCR layout",
            "recognition coordinates do not match the raster",
        ));
    }
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(width_px);
    limits.max_image_height = Some(height_px);
    limits.max_alloc = Some(384 * 1024 * 1024);
    reader.limits(limits);
    let pixels = reader.decode()?.to_luma_alpha8();
    let mut regions = text_regions(page)?;
    let mut ink = InkGrid::new(&pixels);
    for region in &regions {
        ink.mask(region.bbox_px);
    }
    regions.extend(ink.illustrations());
    // The order is an inspection aid. The approved page owns the final reading order.
    regions.sort_by_key(|region| (region.bbox_px[1], region.bbox_px[0]));
    Ok(OcrLayout {
        page_number: page.page_number,
        raster_basis,
        raster_sha256: sha256_bytes(&bytes),
        width_px,
        height_px,
        review_image: None,
        regions,
    })
}

fn text_regions(page: &OcrPage) -> Result<Vec<LayoutRegion>, IngestError> {
    let mut groups = BTreeMap::<_, ([u32; 4], Vec<usize>, Option<f32>)>::new();
    for (i, token) in page.tokens.iter().enumerate() {
        let [x, y, right, bottom] = token.bbox_px;
        if right <= x || bottom <= y || right > page.width_px || bottom > page.height_px {
            return Err(invalid(
                "OCR layout",
                "word lies outside the recognition raster",
            ));
        }
        let (rect, words, weakest) = groups
            .entry((
                token.block_number,
                token.paragraph_number,
                token.line_number,
            ))
            .or_insert(([x, y, right, bottom], Vec::new(), token.confidence));
        rect[0] = rect[0].min(x);
        rect[1] = rect[1].min(y);
        rect[2] = rect[2].max(right);
        rect[3] = rect[3].max(bottom);
        words.push(i);
        *weakest = match (*weakest, token.confidence) {
            (Some(a), Some(b)) => Some(a.min(b)),
            _ => None,
        };
    }
    Ok(groups
        .into_values()
        .map(
            |([x, y, right, bottom], token_indices, minimum_confidence)| LayoutRegion {
                bbox_px: [x, y, right - x, bottom - y],
                content: SuggestedContent::OcrLine {
                    token_indices,
                    minimum_confidence,
                },
            },
        )
        .collect())
}

struct InkGrid {
    width: u32,
    height: u32,
    step: u32,
    columns: u32,
    rows: u32,
    active: Vec<bool>,
}

impl InkGrid {
    fn new(pixels: &image::GrayAlphaImage) -> Self {
        let (width, height) = pixels.dimensions();
        let step = width.max(height).div_ceil(GRID_LIMIT);
        let (columns, rows) = (width.div_ceil(step), height.div_ceil(step));
        let mut active = Vec::with_capacity((columns * rows) as usize);
        for row in 0..rows {
            for col in 0..columns {
                let (left, top) = (col * step, row * step);
                let (right, bottom) = ((left + step).min(width), (top + step).min(height));
                let mut dark = 0;
                for y in top..bottom {
                    for x in left..right {
                        let [gray, alpha] = pixels.get_pixel(x, y).0;
                        dark += u32::from(u32::from(255 - gray) * u32::from(alpha) >= 65 * 255);
                    }
                }
                active.push(dark * 4 >= (right - left) * (bottom - top));
            }
        }
        Self {
            width,
            height,
            step,
            columns,
            rows,
            active,
        }
    }

    fn mask(&mut self, [x, y, w, h]: [u32; 4]) {
        let step = self.step;
        let left = (x / step).saturating_sub(1);
        let right = ((x + w).div_ceil(step) + 1).min(self.columns);
        let top = (y / step).saturating_sub(1);
        let bottom = ((y + h).div_ceil(step) + 1).min(self.rows);
        for row in top..bottom {
            let begin = (row * self.columns + left) as usize;
            let end = (row * self.columns + right) as usize;
            self.active[begin..end].fill(false);
        }
    }

    fn illustrations(mut self) -> Vec<LayoutRegion> {
        let mut regions = Vec::new();
        for index in 0..self.active.len() {
            if !std::mem::take(&mut self.active[index]) {
                continue;
            }
            let (x, y) = (index as u32 % self.columns, index as u32 / self.columns);
            let mut queue = VecDeque::from([(x, y)]);
            let (mut left, mut top, mut right, mut bottom, mut count) = (x, y, x, y, 0);
            while let Some((col, row)) = queue.pop_front() {
                left = left.min(col);
                top = top.min(row);
                right = right.max(col);
                bottom = bottom.max(row);
                count += 1;
                for j in row.saturating_sub(1)..=(row + 1).min(self.rows - 1) {
                    for i in col.saturating_sub(1)..=(col + 1).min(self.columns - 1) {
                        if std::mem::take(&mut self.active[(j * self.columns + i) as usize]) {
                            queue.push_back((i, j));
                        }
                    }
                }
            }
            let x = left * self.step;
            let y = top * self.step;
            let w = ((right + 1) * self.step).min(self.width) - x;
            let h = ((bottom + 1) * self.step).min(self.height) - y;
            if w >= self.width.div_ceil(10)
                && h >= self.height.div_ceil(18)
                && count * 5 >= (right - left + 1) * (bottom - top + 1)
            {
                regions.push(LayoutRegion {
                    bbox_px: [x, y, w, h],
                    content: SuggestedContent::IllustrationCandidate,
                });
            }
        }
        regions
    }
}
