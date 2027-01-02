use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io::Cursor,
    path::{Path, PathBuf},
};

use hayro::{
    PixmapSettings, RenderCache, RenderSettings,
    vello_cpu::{Pixmap, peniko::ImageAlphaType},
};
use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, TransformExt,
    font::{Glyph, GlyphRun},
    hayro_cmap::BfString,
    interpret_page,
    kurbo::{BezPath, Point, Rect, Shape},
};
use hayro_syntax::{Pdf, page::Page};
use image::{DynamicImage, ImageDecoder, Limits, codecs::png::PngDecoder};
use revayat_core::{
    AssetRecord, Block, BookDocument, Chapter, ChapterProvenance, PageGeometry, PageProvenance,
    SourceFormat, TextRun, sha256_bytes,
};
use serde::{Deserialize, Serialize};

use crate::{
    IngestError,
    assets::{
        ImageDerivation, MAX_IMAGE_BYTES, check_pixels, paragraph, pdf_derivations_name, read_file,
        source_title, write_derivations, write_new,
    },
    error::invalid,
};

pub(crate) const MAX_PDF_BYTES: u64 = 512 * 1024 * 1024;
pub(crate) const MAX_PAGES: usize = 20_000;

#[cfg(test)]
#[path = "../tests/internal/pdf_contracts.rs"]
mod pdf_contracts;

#[path = "pdf_scan.rs"]
mod scan;
pub use scan::native_scan_rasters;

mod census;
use census::{image_union_area, inspect_with_rasters};
#[path = "pdf/fonts.rs"]
mod fonts;
mod navigation;
pub use fonts::rendered_pdf_font_names;
pub use navigation::{PdfBookmark, PdfDestination, PdfLink, PdfNavigation, read_pdf_navigation};
#[path = "pdf/image.rs"]
mod pdf_image;
use pdf_image::{Orientation, image_dimensions_emu};

pub(crate) const CENSUS_VERSION: u8 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfPageSummary {
    pub page_number: u32,
    pub width_pt: f32,
    pub height_pt: f32,
    pub text_coverage_ratio: f64,
    pub scanned: bool,
    pub typeset_text: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfSummary {
    pub page_count: usize,
    pub pages: Vec<PdfPageSummary>,
    pub text_coverage_ratio: f64,
    pub scanned_pages: Vec<u32>,
}

fn open(bytes: Vec<u8>) -> Result<Pdf, IngestError> {
    let pdf = Pdf::new(bytes).map_err(|e| invalid("PDF", format!("{e:?}")))?;
    if pdf.pages().is_empty() {
        return Err(invalid("PDF", "no pages"));
    }
    if pdf.pages().len() > MAX_PAGES {
        return Err(IngestError::Limit("PDF page count"));
    }
    Ok(pdf)
}

#[derive(Clone, Copy)]
struct Position {
    first: Point,
    last: Point,
    end: Point,
    size: f64,
    horizontal: bool,
}

impl Position {
    fn line_gap(self, other: Self) -> f64 {
        if self.horizontal {
            (self.first.y - other.first.y).abs()
        } else {
            (self.first.x - other.first.x).abs()
        }
    }

    fn text_gap(self, other: Self) -> f64 {
        if self.horizontal {
            (other.first.x - self.end.x) * (self.last.x - self.first.x).signum()
        } else {
            (other.first.y - self.end.y) * (self.last.y - self.first.y).signum()
        }
    }
}

struct TextLine {
    position: Position,
    runs: Vec<TextRun>,
    gaps: Vec<(usize, f64)>,
}

fn space_threshold(gaps: &[(usize, f64)], minimum: f64) -> f64 {
    // Repeated character spacing in tracked type should not turn every letter into a word.
    let mut tracking: Vec<_> = gaps
        .iter()
        .map(|(_, gap)| *gap)
        .filter(|gap| (0.0..=0.5).contains(gap))
        .collect();
    if tracking.len() < 3 {
        return minimum;
    }
    tracking.sort_by(f64::total_cmp);
    minimum.max(tracking[(tracking.len() - 1) / 2] + 0.18)
}

impl TextLine {
    fn take_runs(mut self) -> Vec<TextRun> {
        let threshold = space_threshold(&self.gaps, 0.18);
        for (index, gap) in self.gaps {
            if gap > threshold
                && !self.runs[index - 1].text.ends_with(char::is_whitespace)
                && !self.runs[index].text.starts_with(char::is_whitespace)
            {
                self.runs[index].text.insert(0, ' ');
            }
        }
        self.runs
    }
}

enum Content {
    Text(TextLine),
    Image(AssetRecord, Rect),
}

struct PageContent<'a, 'dir> {
    area: Rect,
    chars: usize,
    text_area: f64,
    image_area: f64,
    image_bounds: Option<Vec<Rect>>,
    clip_depth: usize,
    native_raster_reliable: bool,
    content: Vec<Content>,
    image_output: Option<&'a mut ImageOutput<'dir>>,
    error: Option<IngestError>,
}

struct ImageOutput<'a> {
    dir: &'a Path,
    records: BTreeMap<String, AssetRecord>,
    seen: HashMap<(u128, Orientation), AssetRecord>,
    derivations: Option<BTreeSet<ImageDerivation>>,
}

impl Device<'_> for PageContent<'_, '_> {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {
        self.native_raster_reliable = false;
    }
    fn push_clip_path(&mut self, _: &ClipPath) {
        self.native_raster_reliable = false;
        self.clip_depth += 1;
    }
    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'_>>,
        blend: BlendMode,
        _: bool,
        _: bool,
    ) {
        self.native_raster_reliable &=
            opacity == 1.0 && mask.is_none() && blend == BlendMode::Normal;
    }
    fn pop_clip(&mut self) {
        self.clip_depth = self.clip_depth.saturating_sub(1);
    }
    fn pop_transparency_group(&mut self) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: DrawProps<'_>, mode: &DrawMode) {
        self.native_raster_reliable = false;
        let mut text = String::new();
        let mut first: Option<Point> = None;
        let mut last = Point::ZERO;
        let mut end = Point::ZERO;
        let mut size = 0.0_f64;
        let mut glyph_area = 0.0;
        let mut gaps = Vec::new();
        let mut italic = false;
        let mut bold = matches!(mode, DrawMode::Stroke(_) | DrawMode::FillAndStroke(..));
        if let Some(glyph) = run.glyphs().first()
            && let Glyph::Outline(outline) = &**glyph
            && let Some(font) = outline.font_data()
        {
            bold |= font.weight.is_some_and(|weight| weight >= 600);
            italic = font.is_italic;
        }
        for glyph in run.glyphs() {
            let transform = props.transform * glyph.transform();
            let [a, b, c, d, _, _] = transform.as_coeffs();
            let pt = transform * Point::ZERO;
            let font_size = c.hypot(d) * 1000.0;
            if !font_size.is_finite() || !pt.x.is_finite() || !pt.y.is_finite() {
                continue;
            }
            let incline = (a * c + b * d).abs() / (a.hypot(b) * c.hypot(d));
            italic |= incline > 0.12;
            let advance = match &**glyph {
                Glyph::Outline(outline) => {
                    let outline_box = outline.outline().bounding_box();
                    glyph_area += transform
                        .transform_rect_bbox(outline_box)
                        .intersect(self.area)
                        .area();
                    f64::from(outline.advance_width().unwrap_or(500.0))
                }
                Glyph::Type3(_) => 500.0,
            };
            let current_end = transform * Point::new(advance, 0.0);
            if first.is_some() && font_size > 0.0 && !text.ends_with(char::is_whitespace) {
                let direction = pt - last;
                let gap = (pt - end).dot(direction) / direction.hypot() / font_size;
                if gap.is_finite() && gap >= 0.0 {
                    gaps.push((text.len(), gap));
                }
            }
            match glyph.as_unicode() {
                Some(BfString::Char(ch)) => text.push(ch),
                Some(BfString::String(value)) => text.push_str(&value),
                None => text.push(char::REPLACEMENT_CHARACTER),
            }
            first.get_or_insert(pt);
            last = pt;
            end = current_end;
            size = size.max(font_size);
        }
        let Some(first) = first else {
            return;
        };
        if text.trim().is_empty() {
            return;
        }
        let threshold = space_threshold(&gaps, 0.28);
        for (offset, gap) in gaps.into_iter().rev() {
            if gap > threshold && !text[offset..].starts_with(char::is_whitespace) {
                text.insert(offset, ' ');
            }
        }
        let horizontal = (last.x - first.x).abs() >= (last.y - first.y).abs();
        let position = Position {
            first,
            last,
            end,
            size,
            horizontal,
        };
        if let Some(Content::Text(line)) = self.content.last_mut()
            && line.position.first == first
            && line.position.last == last
            && let Some(prev) = line.runs.last_mut()
            && prev.text == text
        {
            prev.bold |= bold;
            return;
        }
        self.chars += text
            .chars()
            .filter(|c| !c.is_whitespace() && *c != char::REPLACEMENT_CHARACTER)
            .count();
        self.text_area += glyph_area;
        let style = TextRun {
            text,
            bold,
            italic,
            ..TextRun::default()
        };
        if let Some(Content::Text(line)) = self.content.last_mut()
            && line.position.horizontal == horizontal
            && line.position.line_gap(position) < line.position.size.min(size) * 0.35
            && (line.position.text_gap(position) > -size * 0.7)
            && line.position.text_gap(position) < size * 2.5
        {
            if size > 0.0
                && !style.text.starts_with(char::is_whitespace)
                && line
                    .runs
                    .last()
                    .is_some_and(|run| !run.text.ends_with(char::is_whitespace))
            {
                line.gaps
                    .push((line.runs.len(), line.position.text_gap(position) / size));
            }
            line.position.last = last;
            line.position.end = end;
            line.runs.push(style);
        } else {
            self.content.push(Content::Text(TextLine {
                position,
                runs: vec![style],
                gaps: Vec::new(),
            }));
        }
    }

    fn draw_image(&mut self, image: Image<'_, '_>, props: ImageDrawProps<'_>) {
        self.collect_image(image, props);
    }
}

fn page_dimensions(page: &Page<'_>) -> Result<(f32, f32), IngestError> {
    let (w, h) = page.render_dimensions();
    if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
        return Err(invalid(
            "PDF geometry",
            "page dimensions must be finite and positive",
        ));
    }
    Ok((w, h))
}

fn interpret<'a>(
    page: &Page<'a>,
    cache: &InterpreterCache<'a>,
    output: Option<&mut ImageOutput<'_>>,
) -> Result<(PageContent<'static, 'static>, f32, f32), IngestError> {
    let (w, h) = page_dimensions(page)?;
    let area = Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        area,
        cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut device = PageContent {
        area,
        chars: 0,
        text_area: 0.0,
        image_area: 0.0,
        image_bounds: Some(Vec::new()),
        clip_depth: 0,
        native_raster_reliable: true,
        content: Vec::new(),
        image_output: output,
        error: None,
    };
    interpret_page(page, &mut context, &mut device);
    if let Some(error) = device.error {
        return Err(error);
    }
    Ok((
        PageContent {
            area,
            chars: device.chars,
            text_area: device.text_area,
            image_area: device
                .image_bounds
                .as_deref()
                .map_or(area.area(), image_union_area),
            image_bounds: None,
            clip_depth: 0,
            native_raster_reliable: device.native_raster_reliable,
            content: device.content,
            image_output: None,
            error: None,
        },
        w,
        h,
    ))
}

pub fn inspect_pdf(path: &Path) -> Result<PdfSummary, IngestError> {
    let pdf = open(read_file(path, MAX_PDF_BYTES)?)?;
    inspect_pdf_document(&pdf)
}

pub(crate) fn inspect_pdf_for_review(
    path: &Path,
) -> Result<(PdfSummary, BTreeSet<u32>), IngestError> {
    let pdf = open(read_file(path, MAX_PDF_BYTES)?)?;
    inspect_with_rasters(&pdf)
}

pub(crate) fn inspect_pdf_document(pdf: &Pdf) -> Result<PdfSummary, IngestError> {
    inspect_with_rasters(pdf).map(|(summary, _)| summary)
}

fn uses_text_margins(content: &PageContent<'_, '_>) -> bool {
    content.chars > 0 && content.image_area < content.area.area() * 0.9
}

pub(crate) fn typeset_geometry(
    width: f32,
    height: f32,
    typeset_text: bool,
) -> Result<PageGeometry, IngestError> {
    let margin = if typeset_text {
        (f64::from(width.min(height)) * 0.06).min(36.0)
    } else {
        0.0
    };
    Ok(PageGeometry::from_points(
        width.into(),
        height.into(),
        [margin; 4],
    )?)
}

fn append_blocks(chapter: &mut Chapter, content: Vec<Content>, page: usize) {
    let mut sizes: Vec<_> = content
        .iter()
        .filter_map(|c| match c {
            Content::Text(line) => Some(line.position.size),
            _ => None,
        })
        .collect();
    sizes.sort_by(f64::total_cmp);
    let body_size = sizes.get(sizes.len() / 2).copied().unwrap_or(0.0);
    let mut prior: Option<Position> = None;
    for (n, item) in content.into_iter().enumerate() {
        let id = format!("p{page:04}-b{n:05}");
        match item {
            Content::Text(line) => {
                let is_heading = body_size > 0.0 && line.position.size > body_size * 1.25;
                let position = line.position;
                let line_runs = line.take_runs();
                if !is_heading
                    && let Some(Block::Paragraph { runs, .. }) = chapter.blocks.last_mut()
                    && prior.is_some_and(|previous| {
                        wraps_line(previous, position, body_size, runs, &line_runs)
                    })
                {
                    let mut line_runs = line_runs;
                    if let Some(first) = line_runs.first_mut()
                        && !first.text.starts_with(char::is_whitespace)
                    {
                        first.text.insert(0, ' ');
                    }
                    runs.extend(line_runs);
                } else {
                    chapter.blocks.push(if is_heading {
                        Block::Heading {
                            page_break_before: None,
                            id,
                            level: 2,
                            runs: line_runs,
                        }
                    } else {
                        paragraph(id, line_runs)
                    });
                }
                prior = (!is_heading).then_some(position);
            }
            Content::Image(asset, rect) => {
                let [width_emu, height_emu] = image_dimensions_emu(&asset, rect);
                chapter.blocks.push(Block::Image {
                    id,
                    asset_id: asset.id,
                    width_emu,
                    height_emu,
                    caption: Vec::new(),
                });
                prior = None;
            }
        }
    }
}

fn wraps_line(
    previous: Position,
    current: Position,
    size: f64,
    before: &[TextRun],
    after: &[TextRun],
) -> bool {
    if previous.horizontal != current.horizontal
        || (previous.first.x - current.first.x).abs() > size
    {
        return false;
    }
    let unfinished = before.last().is_some_and(|run| {
        !run.text
            .trim_end_matches([' ', '"', '\'', '”', '’', '»'])
            .ends_with(['.', '!', '?', '…', '؟'])
    });
    let continuation = after
        .first()
        .and_then(|run| run.text.trim_start().chars().next())
        .is_some_and(char::is_lowercase);
    let line_spacing = if unfinished && continuation {
        2.2
    } else {
        1.65
    };
    previous.line_gap(current) <= size * line_spacing
}

pub fn read_pdf(path: &Path, assets_dir: &Path) -> Result<BookDocument, IngestError> {
    let bytes = read_file(path, MAX_PDF_BYTES)?;
    let digest = sha256_bytes(&bytes);
    let structure = lopdf::Document::load_mem(&bytes)?;
    let pdf = open(bytes)?;
    let title = pdf
        .metadata()
        .title
        .as_ref()
        .and_then(|bytes| {
            lopdf::decode_text_string(&lopdf::Object::string_literal(bytes.to_vec())).ok()
        })
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| source_title(path));
    let mut book = BookDocument::new(SourceFormat::Pdf, &digest, &title, "und");
    let mut outline = BTreeMap::new();
    if let Ok(toc) = structure.get_toc() {
        for heading in toc.toc {
            outline.entry(heading.page).or_insert(heading.title);
        }
    }
    let cache = InterpreterCache::new();
    let mut images = ImageOutput {
        dir: assets_dir,
        records: BTreeMap::new(),
        seen: HashMap::new(),
        derivations: Some(BTreeSet::new()),
    };
    let mut chapter = Chapter {
        id: "ch0001".into(),
        index: 1,
        title,
        provenance: Some(ChapterProvenance {
            source_sha256: digest.clone(),
            ..Default::default()
        }),
        ..Chapter::default()
    };
    for (index, page) in pdf.pages().iter().enumerate() {
        let page_number = index + 1;
        if let Some(title) = outline.remove(&page_number) {
            if index > 0 {
                book.chapters.push(chapter);
                let index = (book.chapters.len() + 1) as u32;
                chapter = Chapter {
                    id: format!("ch{index:04}"),
                    index,
                    title,
                    provenance: Some(ChapterProvenance {
                        source_sha256: digest.clone(),
                        authored_navigation_title: true,
                        ..Default::default()
                    }),
                    ..Chapter::default()
                };
            } else {
                chapter.title = title;
                if let Some(source) = &mut chapter.provenance {
                    source.authored_navigation_title = true;
                }
            }
        }
        let (page_content, width, height) = interpret(page, &cache, Some(&mut images))?;
        let geometry = typeset_geometry(width, height, uses_text_margins(&page_content))?;
        if index == 0 {
            book.page_geometry = geometry;
        }
        let provenance = chapter
            .provenance
            .as_mut()
            .ok_or_else(|| invalid("PDF", "chapter provenance is missing"))?;
        if !provenance.pages.is_empty() {
            chapter.blocks.push(Block::PageBreak {
                id: format!("p{page_number:04}-break"),
            });
        }
        provenance.pages.push(PageProvenance {
            geometry: Some(geometry),
            page_number: page_number as u32,
            source_sha256: digest.clone(),
        });
        append_blocks(&mut chapter, page_content.content, page_number);
    }
    book.chapters.push(chapter);
    book.assets = images.records.into_values().collect();
    book.validate()?;
    if let Some(records) = images.derivations {
        write_derivations(
            &assets_dir.join(pdf_derivations_name(&digest)),
            &digest,
            &records,
        )?;
    }
    Ok(book)
}

pub fn render_pdf_pages(
    path: &Path,
    out_dir: &Path,
    dpi: f32,
) -> Result<Vec<PathBuf>, IngestError> {
    render_pdf_selection(path, out_dir, dpi, None)
}

pub fn render_pdf_selection(
    path: &Path,
    out_dir: &Path,
    dpi: f32,
    selection: Option<&BTreeSet<u32>>,
) -> Result<Vec<PathBuf>, IngestError> {
    validate_render_dpi(dpi)?;
    let pdf = open(read_file(path, MAX_PDF_BYTES)?)?;
    rasterize_pages(&pdf, dpi, selection, |number, pixels| {
        let output = out_dir.join(format!("page-{number:04}.png"));
        let png = pixels
            .into_png()
            .map_err(|e| invalid("PDF render", e.to_string()))?;
        write_new(
            &output,
            &crate::scan_clean::with_png_dpi(png, Some([f64::from(dpi); 2])),
        )?;
        Ok(output)
    })
}

/// Verify the ordered PNG pixels against the same PDF bytes and rendering settings.
pub fn verify_rendered_pdf_pages(
    path: &Path,
    sha256: &str,
    dpi: f32,
    pages: &[(PathBuf, &str)],
) -> Result<(), IngestError> {
    validate_render_dpi(dpi)?;
    let bytes = read_file(path, MAX_PDF_BYTES)?;
    if sha256_bytes(&bytes) != sha256 {
        return Err(invalid(
            "render proof",
            "rendered PDF digest differs from the evidence",
        ));
    }
    let pdf = open(bytes)?;
    if pdf.pages().len() != pages.len() {
        return Err(invalid(
            "render proof",
            "rendered PDF and review page counts differ",
        ));
    }
    rasterize_pages(&pdf, dpi, None, |number, expected| {
        let (path, digest) = &pages[number - 1];
        let bytes = read_file(path, MAX_IMAGE_BYTES)?;
        if sha256_bytes(&bytes) != *digest {
            return Err(invalid(
                "render proof",
                format!("raster digest differs on page {number}"),
            ));
        }
        let actual = decode_render_png(&bytes).map_err(|error| {
            invalid(
                "render proof",
                format!("invalid PNG on page {number}: {error}"),
            )
        })?;
        let size = (u32::from(expected.width()), u32::from(expected.height()));
        if actual.dimensions() != size
            || actual.into_raw() != expected.take_rgba8(ImageAlphaType::Alpha)
        {
            return Err(invalid(
                "render proof",
                format!("raster pixels differ from PDF page {number}"),
            ));
        }
        Ok(())
    })?;
    Ok(())
}

fn decode_render_png(bytes: &[u8]) -> Result<image::RgbaImage, IngestError> {
    if !bytes.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82") {
        return Err(invalid("review PNG", "missing terminal IEND chunk"));
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(u16::MAX.into());
    limits.max_image_height = Some(u16::MAX.into());
    let decoder = PngDecoder::with_limits(Cursor::new(bytes), limits)?;
    if decoder.is_apng()? {
        return Err(invalid("review PNG", "animated PNG is unsupported"));
    }
    let (width, height) = decoder.dimensions();
    check_pixels(width, height)?;
    Ok(DynamicImage::from_decoder(decoder)?.into_rgba8())
}

fn validate_render_dpi(dpi: f32) -> Result<(), IngestError> {
    if !dpi.is_finite() || dpi <= 0.0 {
        return Err(invalid("PDF render", "DPI must be finite and positive"));
    }
    Ok(())
}

fn rasterize_pages<T>(
    pdf: &Pdf,
    dpi: f32,
    selection: Option<&BTreeSet<u32>>,
    mut output: impl FnMut(usize, Pixmap) -> Result<T, IngestError>,
) -> Result<Vec<T>, IngestError> {
    let pages = || {
        pdf.pages()
            .iter()
            .enumerate()
            .filter(|(i, _)| selection.is_none_or(|numbers| numbers.contains(&((*i + 1) as u32))))
    };
    if selection.is_some_and(|numbers| numbers.len() != pages().count()) {
        return Err(invalid("PDF render", "requested page outside the source"));
    }
    let scale = dpi / 72.0;
    for (_, page) in pages() {
        let (w, h) = page_dimensions(page)?;
        let (w, h) = (w * scale, h * scale);
        if w > f32::from(u16::MAX) || h > f32::from(u16::MAX) {
            return Err(IngestError::Limit("PDF render dimension"));
        }
        check_pixels(w as u32, h as u32)?;
    }
    let cache = RenderCache::new();
    let settings = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: hayro::vello_cpu::color::palette::css::WHITE,
    };
    let interpret = InterpreterSettings::default();
    let render = RenderSettings::default();
    pages()
        .map(|(i, page)| {
            output(
                i + 1,
                hayro::render(page, &cache, &interpret, &render, &settings),
            )
        })
        .collect()
}
