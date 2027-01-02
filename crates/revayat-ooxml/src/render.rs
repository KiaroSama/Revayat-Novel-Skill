use std::{collections::BTreeMap, fmt::Write as _};

use revayat_core::{Block, NotePlacement, TableRow, TextRun, isolate_persian_line};

use crate::{
    OoxmlError,
    fonts::FONT_RUN,
    lists::Numbering,
    opc::{PR, R, escape, note_tag},
    profile::{FontProfile, FontRole, ProfileRun},
};

#[derive(Default)]
pub(crate) struct Relationships(Vec<(String, String, bool)>);

impl Relationships {
    pub fn add(&mut self, kind: &str, target: &str, external: bool) -> String {
        let id = self
            .0
            .iter()
            .position(|(k, t, e)| k == kind && t == target && *e == external)
            .map_or_else(
                || {
                    self.0.push((kind.into(), target.into(), external));
                    self.0.len()
                },
                |i| i + 1,
            );
        format!("rId{id}")
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn xml(&self) -> String {
        let mut out = format!(r#"<Relationships xmlns="{PR}">"#);
        for (i, (kind, target, external)) in self.0.iter().enumerate() {
            let mode = if *external {
                r#" TargetMode="External""#
            } else {
                ""
            };
            let _ = write!(
                out,
                r#"<Relationship Id="rId{}" Type="{R}/{kind}" Target="{}"{mode}/>"#,
                i + 1,
                escape(target)
            );
        }
        out.push_str("</Relationships>");
        out
    }
}

pub(crate) struct Renderer<'a> {
    assets: &'a BTreeMap<&'a str, String>,
    notes: &'a BTreeMap<&'a str, (usize, NotePlacement)>,
    drawing_id: usize,
    bookmark_id: usize,
    anchors: BTreeMap<&'a str, String>,
    pub(crate) numbering: Numbering,
    profile: Option<&'a FontProfile>,
    illustrations: Option<&'a crate::IllustrationProfile>,
}

impl<'a> Renderer<'a> {
    pub fn new(
        assets: &'a BTreeMap<&'a str, String>,
        notes: &'a BTreeMap<&'a str, (usize, NotePlacement)>,
        profile: Option<&'a FontProfile>,
        illustrations: Option<&'a crate::IllustrationProfile>,
    ) -> Self {
        Self {
            assets,
            notes,
            drawing_id: 0,
            bookmark_id: 0,
            anchors: BTreeMap::new(),
            numbering: Numbering::default(),
            profile,
            illustrations,
        }
    }

    pub fn set_anchors(&mut self, blocks: &'a [Block]) {
        for block in blocks {
            match block {
                Block::Heading { id, .. }
                | Block::Paragraph { id, .. }
                | Block::Image { id, .. }
                | Block::PageBreak { id }
                | Block::SceneBreak { id } => {
                    self.anchors.insert(id, bookmark(id));
                }
                Block::Table { rows, .. } => {
                    for cell in rows.iter().flat_map(|r| &r.cells) {
                        self.set_anchors(&cell.blocks);
                    }
                }
            }
        }
    }

    pub fn blocks(
        &mut self,
        out: &mut String,
        blocks: &[Block],
        rels: &mut Relationships,
    ) -> Result<(), OoxmlError> {
        for block in blocks {
            let role = self.profile.map(|profile| profile.block_role(block));
            match block {
                Block::Paragraph {
                    id, runs, style, ..
                } => {
                    let text = self.runs_with_role(runs, rels, role)?;
                    let mut properties = page_break_property(block.page_break_before()).to_owned();
                    if let Some(name) = style.as_deref() {
                        properties.push_str(&self.numbering.properties(name));
                    }
                    let text = self.bookmarked(id, &text);
                    out.push_str(&self.aligned(&text, style.as_deref(), &properties, role));
                }
                Block::Heading {
                    id, level, runs, ..
                } => {
                    let text = self.runs_with_role(runs, rels, role)?;
                    let text = self.bookmarked(id, &text);
                    out.push_str(&self.aligned(
                        &text,
                        Some(&format!("Heading{level}")),
                        page_break_property(block.page_break_before()),
                        role,
                    ));
                }
                Block::Table { rows, .. } => self.table(out, rows, rels)?,
                Block::Image {
                    id,
                    asset_id,
                    width_emu,
                    height_emu,
                    caption,
                } => {
                    let target = self
                        .assets
                        .get(asset_id.as_str())
                        .ok_or_else(|| OoxmlError::Image(format!("missing asset {asset_id}")))?;
                    let illustration = self
                        .illustrations
                        .and_then(|profile| profile.entries.get(id));
                    let rel = rels.add(
                        "image",
                        illustration.map_or(target, |entry| &entry.target),
                        false,
                    );
                    self.drawing_id += 1;
                    let properties = if caption.is_empty() {
                        ""
                    } else {
                        "<w:keepNext/>"
                    };
                    out.push_str(&styled_paragraph(
                        &self.bookmarked(
                            id,
                            &drawing(
                                self.drawing_id,
                                &rel,
                                *width_emu,
                                *height_emu,
                                illustration.map(|entry| entry.description.as_str()),
                            ),
                        ),
                        None,
                        properties,
                        "start",
                    ));
                    if !caption.is_empty() {
                        out.push_str(&self.aligned(
                            &self.runs_with_role(caption, rels, role)?,
                            Some("Caption"),
                            "",
                            role,
                        ));
                    }
                }
                Block::PageBreak { id } => out.push_str(&paragraph(
                    &self.bookmarked(id, r#"<w:r><w:br w:type="page"/></w:r>"#),
                    None,
                )),
                Block::SceneBreak { id } => out.push_str(&paragraph(
                    &self.bookmarked(id, "<w:r><w:t>***</w:t></w:r>"),
                    Some("RevayatSceneBreak"),
                )),
            }
        }
        Ok(())
    }

    pub(crate) fn bookmarked(&mut self, id: &str, text: &str) -> String {
        self.bookmark_id += 1;
        let index = self.bookmark_id;
        let name = bookmark(id);
        format!(
            r#"<w:bookmarkStart w:id="{index}" w:name="{name}"/>{text}<w:bookmarkEnd w:id="{index}"/>"#
        )
    }

    pub(crate) fn runs(
        &self,
        runs: &[TextRun],
        rels: &mut Relationships,
    ) -> Result<String, OoxmlError> {
        self.runs_with_role(runs, rels, None)
    }

    pub(crate) fn runs_with_role(
        &self,
        runs: &[TextRun],
        rels: &mut Relationships,
        role: Option<FontRole>,
    ) -> Result<String, OoxmlError> {
        let mut result = String::new();
        let mut line = Vec::new();
        let lines: Vec<_> = runs
            .iter()
            .map(|run| {
                if run.text.contains('\r') {
                    std::borrow::Cow::Owned(run.text.replace("\r\n", "\n").replace('\r', "\n"))
                } else {
                    std::borrow::Cow::Borrowed(run.text.as_str())
                }
            })
            .collect();
        for (run, normalized) in runs.iter().zip(&lines) {
            for (i, text) in normalized.split('\n').enumerate() {
                if i > 0 {
                    self.line(&mut result, &line, rels, role)?;
                    line.clear();
                    result.push_str("<w:r><w:br/></w:r>");
                }
                if !text.is_empty() || (run.footnote_ref.is_some() && i == 0) {
                    line.push((run, text, i == 0));
                }
            }
        }
        self.line(&mut result, &line, rels, role)?;
        Ok(result)
    }

    fn line(
        &self,
        out: &mut String,
        items: &[(&TextRun, &str, bool)],
        rels: &mut Relationships,
        role: Option<FontRole>,
    ) -> Result<(), OoxmlError> {
        let joined: String = items.iter().map(|(_, t, _)| *t).collect();
        let isolated = isolate_persian_line(&joined);
        let already = isolated == joined;
        if !already {
            let inner = isolated
                .strip_prefix("\u{200f}\u{2067}")
                .and_then(|s| s.strip_suffix('\u{2069}'));
            if inner != Some(joined.as_str()) {
                return Err(OoxmlError::Package(
                    "cannot isolate malformed bidi controls without changing the text".into(),
                ));
            }
            out.push_str(&literal_run("\u{200f}\u{2067}"));
        }
        for group in items.chunk_by(|left, right| left.0.hyperlink == right.0.hyperlink) {
            let link = group[0].0.hyperlink.as_deref();
            if let Some(link) = link {
                if let Some(name) = link.strip_prefix('#') {
                    let anchor = self
                        .anchors
                        .get(name)
                        .ok_or_else(|| OoxmlError::Package(format!("missing bookmark {name}")))?;
                    let _ = write!(out, r#"<w:hyperlink w:anchor="{}">"#, escape(anchor));
                } else {
                    if !safe_hyperlink(link) {
                        return Err(OoxmlError::Unsupported(
                            "unsupported external hyperlink".into(),
                        ));
                    }
                    let id = rels.add("hyperlink", link, true);
                    let _ = write!(out, r#"<w:hyperlink r:id="{id}">"#);
                }
            }
            for (run, text, include_note) in group {
                let font = self
                    .profile
                    .zip(role)
                    .map(|(profile, role)| profile.run(role, run));
                self.run(out, run, text, *include_note, font)?;
            }
            if link.is_some() {
                out.push_str("</w:hyperlink>");
            }
        }
        if !already {
            out.push_str(&literal_run("\u{2069}"));
        }
        Ok(())
    }

    fn run(
        &self,
        out: &mut String,
        run: &TextRun,
        text: &str,
        include_note: bool,
        font: Option<ProfileRun>,
    ) -> Result<(), OoxmlError> {
        out.push_str("<w:r><w:rPr>");
        if run.verbatim {
            out.push_str(r#"<w:rStyle w:val="RevayatVerbatim"/>"#);
        }
        if let Some(font) = font {
            let name = font.family();
            let size = font.half_points;
            let bold = u8::from(font.bold());
            let italic = u8::from(font.italic);
            let _ = write!(
                out,
                r#"<w:rFonts w:ascii="{name}" w:hAnsi="{name}" w:cs="{name}" w:eastAsia="{name}"/><w:b w:val="{bold}"/><w:bCs w:val="{bold}"/><w:i w:val="{italic}"/><w:iCs w:val="{italic}"/>"#
            );
            let _ = write!(out, r#"<w:sz w:val="{size}"/><w:szCs w:val="{size}"/>"#);
        } else {
            out.push_str(FONT_RUN);
        }
        if font.is_none() && run.bold {
            out.push_str("<w:b/><w:bCs/>");
        }
        if font.is_none() && run.italic {
            out.push_str("<w:i/><w:iCs/>");
        }
        if run.strikethrough {
            out.push_str("<w:strike/>");
        }
        if run.underline {
            out.push_str(r#"<w:u w:val="single"/>"#);
        }
        if run.superscript || run.subscript {
            let val = if run.superscript {
                "superscript"
            } else {
                "subscript"
            };
            let _ = write!(out, r#"<w:vertAlign w:val="{val}"/>"#);
        }
        if revayat_core::has_persian(text) || text.chars().all(|c| !c.is_alphabetic()) {
            out.push_str("<w:rtl/>");
        }
        if let Some(lang) = &run.lang {
            let _ = write!(out, r#"<w:lang w:val="{}"/>"#, escape(lang));
        }
        out.push_str("</w:rPr>");
        for (i, part) in text.split('\t').enumerate() {
            if i > 0 {
                out.push_str("<w:tab/>");
            }
            if !part.is_empty() {
                let _ = write!(out, r#"<w:t xml:space="preserve">{}</w:t>"#, escape(part));
            }
        }
        if include_note && let Some(note) = &run.footnote_ref {
            let (id, placement) = self
                .notes
                .get(note.as_str())
                .ok_or_else(|| OoxmlError::Package(format!("missing note {note}")))?;
            let tag = note_tag(*placement);
            let _ = write!(out, r#"<w:{tag}Reference w:id="{id}"/>"#);
        }
        out.push_str("</w:r>");
        Ok(())
    }

    pub(crate) fn aligned(
        &self,
        payload: &str,
        style: Option<&str>,
        properties: &str,
        role: Option<FontRole>,
    ) -> String {
        let alignment = self
            .profile
            .zip(role)
            .map_or("start", |(profile, role)| profile.alignment(role));
        styled_paragraph(payload, style, properties, alignment)
    }

    fn table(
        &mut self,
        out: &mut String,
        rows: &[TableRow],
        rels: &mut Relationships,
    ) -> Result<(), OoxmlError> {
        out.push_str(r#"<w:tbl><w:tblPr><w:bidiVisual/><w:tblW w:w="0" w:type="auto"/></w:tblPr><w:tblGrid>"#);
        let grid = out.len();
        out.push_str("</w:tblGrid>");
        let mut count = 0;
        let mut active: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
        for row in rows {
            out.push_str("<w:tr>");
            if row.header || row.grid_before > 0 || row.grid_after > 0 || row.cant_split.is_some() {
                out.push_str("<w:trPr>");
                for (tag, value) in [
                    ("gridBefore", row.grid_before),
                    ("gridAfter", row.grid_after),
                ] {
                    if value > 0 {
                        let _ = write!(out, r#"<w:{tag} w:val="{value}"/>"#);
                    }
                }
                if let Some(value) = row.cant_split {
                    let _ = write!(out, r#"<w:cantSplit w:val="{value}"/>"#);
                }
                if row.header {
                    out.push_str("<w:tblHeader/>");
                }
                out.push_str("</w:trPr>");
            }
            let mut column = row.grid_before;
            if active.range(..column).next().is_some() {
                return Err(OoxmlError::Package(
                    "row grid offset overlaps an active vertical span".into(),
                ));
            }
            let mut cell_iter = row.cells.iter().peekable();
            let mut next = BTreeMap::new();
            while cell_iter.peek().is_some() || active.range(column..).next().is_some() {
                if let Some((span, remaining)) = active.get(&column) {
                    cell_start(out, *span, Some("continue"));
                    out.push_str("<w:p/></w:tc>");
                    if *remaining > 1 {
                        next.insert(column, (*span, *remaining - 1));
                    }
                    column += span;
                    continue;
                }
                let cell = cell_iter
                    .next()
                    .ok_or_else(|| OoxmlError::Package("invalid table row span position".into()))?;
                let span = cell.grid_span.unwrap_or(1);
                let vertical = cell.row_span.unwrap_or(1);
                let end = column.saturating_add(span);
                if end > 256 || active.range(column..end).next().is_some() {
                    return Err(OoxmlError::Package(
                        "overlapping or oversized table spans".into(),
                    ));
                }
                cell_start(out, span, (vertical > 1).then_some("restart"));
                if vertical > 1 {
                    next.insert(column, (span, vertical - 1));
                }
                self.blocks(out, &cell.blocks, rels)?;
                if !matches!(
                    cell.blocks.last(),
                    Some(Block::Paragraph { .. } | Block::Heading { .. })
                ) {
                    out.push_str("<w:p/>");
                }
                out.push_str("</w:tc>");
                column = end;
            }
            let end = column.saturating_add(row.grid_after);
            if column == row.grid_before || end > 256 {
                return Err(OoxmlError::Limit("empty or oversized table row".into()));
            }
            count = count.max(end);
            out.push_str("</w:tr>");
            active = next;
        }
        if !active.is_empty() {
            return Err(OoxmlError::Package("unfinished vertical table span".into()));
        }
        out.insert_str(grid, &r#"<w:gridCol w:w="1440"/>"#.repeat(count as usize));
        out.push_str("</w:tbl>");
        Ok(())
    }
}

fn cell_start(out: &mut String, span: u32, vertical: Option<&str>) {
    out.push_str("<w:tc><w:tcPr>");
    if span > 1 {
        let _ = write!(out, r#"<w:gridSpan w:val="{span}"/>"#);
    }
    if let Some(val) = vertical {
        let _ = write!(out, r#"<w:vMerge w:val="{val}"/>"#);
    }
    out.push_str("</w:tcPr>");
}

pub(crate) fn safe_hyperlink(value: &str) -> bool {
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|p| value.starts_with(p) && value.len() > p.len())
        && !value.chars().any(char::is_control)
}

pub(crate) fn bookmark(id: &str) -> String {
    format!(
        "Revayat_{}",
        &revayat_core::sha256_bytes(id.as_bytes())[..30]
    )
}

fn literal_run(text: &str) -> String {
    format!(
        r#"<w:r><w:rPr>{FONT_RUN}<w:rtl/></w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#,
        escape(text)
    )
}

pub(crate) fn paragraph(payload: &str, style: Option<&str>) -> String {
    styled_paragraph(payload, style, "", "start")
}

fn page_break_property(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => r#"<w:pageBreakBefore w:val="1"/>"#,
        Some(false) => r#"<w:pageBreakBefore w:val="0"/>"#,
        None => "",
    }
}

fn styled_paragraph(
    payload: &str,
    style: Option<&str>,
    properties: &str,
    alignment: &str,
) -> String {
    let style = style.map_or_else(String::new, |name| {
        format!(r#"<w:pStyle w:val="{}"/>"#, escape(name))
    });
    format!(
        r#"<w:p><w:pPr>{style}{properties}<w:bidi/><w:jc w:val="{alignment}"/></w:pPr>{payload}</w:p>"#
    )
}

fn drawing(id: usize, rel: &str, w: u64, h: u64, description: Option<&str>) -> String {
    let description =
        description.map_or_else(String::new, |text| format!(r#" descr="{}""#, escape(text)));
    format!(
        r#"<w:r><w:drawing><wp:inline><wp:extent cx="{w}" cy="{h}"/><wp:docPr id="{id}" name="Image {id}"{description}/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="Image {id}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{rel}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
    )
}
