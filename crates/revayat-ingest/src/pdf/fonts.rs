use std::{collections::BTreeSet, path::Path};

use hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, TransformExt,
    font::{Glyph, GlyphRun},
    hayro_cmap::BfString,
    interpret_page,
    kurbo::{BezPath, Rect},
};
use revayat_core::sha256_bytes;

use super::{MAX_PDF_BYTES, open, page_dimensions};
use crate::{IngestError, assets::read_file, error::invalid};

#[derive(Default)]
struct FontUsage {
    fonts: BTreeSet<String>,
    unknown: bool,
}

impl Device<'_> for FontUsage {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn pop_clip(&mut self) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn pop_transparency_group(&mut self) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, '_>, _: DrawProps<'_>, mode: &DrawMode) {
        if matches!(mode, DrawMode::Invisible) {
            return;
        }
        for glyph in run.glyphs() {
            if match glyph.as_unicode() {
                Some(BfString::Char(ch)) => ch.is_whitespace(),
                Some(BfString::String(ref text)) => text.chars().all(char::is_whitespace),
                None => false,
            } {
                continue;
            }
            let name = match &**glyph {
                Glyph::Outline(outline) => {
                    outline.font_data().and_then(|font| font.postscript_name)
                }
                Glyph::Type3(_) => None,
            };
            if let Some(name) = name {
                let family = name
                    .split_once('+')
                    .filter(|(prefix, _)| {
                        prefix.len() == 6 && prefix.bytes().all(|byte| byte.is_ascii_uppercase())
                    })
                    .map_or(name.as_str(), |(_, family)| family);
                if !self.fonts.contains(family) {
                    self.fonts.insert(family.to_owned());
                }
            } else {
                self.unknown = true;
            }
        }
    }
}

/// Inspect the font programs used by visible PDF glyphs, excluding unused resources and hidden text.
pub fn rendered_pdf_font_names(path: &Path, digest: &str) -> Result<BTreeSet<String>, IngestError> {
    let bytes = read_file(path, MAX_PDF_BYTES)?;
    if sha256_bytes(&bytes) != digest {
        return Err(invalid(
            "rendered fonts",
            "PDF digest differs from render evidence",
        ));
    }
    let pdf = open(bytes)?;
    let cache = InterpreterCache::new();
    let mut device = FontUsage::default();
    for page in pdf.pages().iter() {
        let (w, h) = page_dimensions(page)?;
        let mut context = Context::new(
            page.initial_transform(true).to_kurbo(),
            Rect::new(0.0, 0.0, f64::from(w), f64::from(h)),
            &cache,
            page.xref(),
            InterpreterSettings::default(),
        );
        interpret_page(page, &mut context, &mut device);
    }
    if device.unknown || device.fonts.is_empty() {
        return Err(invalid(
            "rendered fonts",
            format!(
                "a visible font could not be identified from its program (identified faces: {:?})",
                device.fonts
            ),
        ));
    }
    Ok(device.fonts)
}
