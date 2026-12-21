use std::collections::BTreeSet;

use hayro_interpret::{InterpreterCache, kurbo::Rect};
use hayro_syntax::Pdf;

use super::{IngestError, PdfPageSummary, PdfSummary, interpret, uses_text_margins};

pub(super) fn image_union_area(bounds: &[Rect]) -> f64 {
    let mut xs: Vec<_> = bounds.iter().flat_map(|rect| [rect.x0, rect.x1]).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    let mut intervals = Vec::with_capacity(bounds.len());
    let mut area = 0.0;
    for span in xs.windows(2) {
        let (left, right) = (span[0], span[1]);
        intervals.clear();
        intervals.extend(
            bounds
                .iter()
                .filter(|rect| rect.x0 <= left && rect.x1 >= right)
                .map(|rect| (rect.y0, rect.y1)),
        );
        intervals.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut end = f64::NEG_INFINITY;
        for &(top, bottom) in &intervals {
            if bottom > end {
                area += (right - left) * (bottom - top.max(end));
                end = bottom;
            }
        }
    }
    area
}

pub(super) fn inspect_with_rasters(pdf: &Pdf) -> Result<(PdfSummary, BTreeSet<u32>), IngestError> {
    let cache = InterpreterCache::new();
    let mut pages = Vec::new();
    let mut scanned_pages = Vec::new();
    let mut native_rasters = BTreeSet::new();
    let (mut text_area, mut document_area) = (0.0, 0.0);
    for (index, page) in pdf.pages().iter().enumerate() {
        let (content, width_pt, height_pt) = interpret(page, &cache, None)?;
        let area = content.area.area();
        let page_number = (index + 1) as u32;
        let scanned = content.chars < 60 && content.image_area >= area * 0.5;
        if scanned {
            scanned_pages.push(page_number);
            if content.native_raster_reliable {
                native_rasters.insert(page_number);
            }
        }
        let visible_text_area = content.text_area.min(area);
        text_area += visible_text_area;
        document_area += area;
        pages.push(PdfPageSummary {
            page_number,
            width_pt,
            height_pt,
            text_coverage_ratio: visible_text_area / area,
            scanned,
            typeset_text: uses_text_margins(&content),
        });
    }
    Ok((
        PdfSummary {
            page_count: pages.len(),
            pages,
            text_coverage_ratio: text_area / document_area,
            scanned_pages,
        },
        native_rasters,
    ))
}
