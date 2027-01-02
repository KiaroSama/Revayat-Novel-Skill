use std::collections::{BTreeMap, HashSet};

use revayat_core::{Block, ListLabel, ListStyle, NotePlacement, TableCell, TableRow, TextRun};
use scraper::{ElementRef, Node};

use crate::{IngestError, assets::paragraph};

pub(crate) fn selector(css: &str) -> Result<scraper::Selector, IngestError> {
    scraper::Selector::parse(css).map_err(|e| crate::error::invalid("HTML selector", e.to_string()))
}

pub(crate) fn text(element: ElementRef<'_>) -> String {
    element
        .text()
        .collect::<String>()
        .split_ascii_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn has_role(element: ElementRef<'_>, roles: &[&str]) -> bool {
    ["epub:type", "type", "role"]
        .iter()
        .filter_map(|name| element.attr(name))
        .any(|value| {
            value
                .split_ascii_whitespace()
                .any(|v| roles.contains(&v.strip_prefix("doc-").unwrap_or(v)))
        })
}

pub(crate) fn is_note(element: ElementRef<'_>) -> bool {
    note_placement(element).is_some()
}

pub(crate) fn note_placement(element: ElementRef<'_>) -> Option<NotePlacement> {
    if has_role(element, &["endnote", "rearnote"]) {
        Some(NotePlacement::Endnote)
    } else if has_role(element, &["footnote"]) {
        Some(NotePlacement::Footnote)
    } else {
        None
    }
}

pub(crate) fn is_note_ref(element: ElementRef<'_>) -> bool {
    has_role(element, &["noteref"])
        || element.attr("href").is_some_and(|href| href.contains('#'))
            && element
                .parent()
                .and_then(ElementRef::wrap)
                .is_some_and(|parent| matches!(parent.value().name(), "sup" | "sub"))
}

fn excluded(element: ElementRef<'_>, web: bool) -> bool {
    if matches!(
        element.value().name(),
        "script" | "style" | "template" | "noscript" | "nav" | "form" | "button"
    ) || element.attr("hidden").is_some()
        || element.attr("aria-hidden") == Some("true")
    {
        return true;
    }
    web && ((matches!(element.value().name(), "footer" | "aside") && !is_note(element))
        || element
            .value()
            .classes()
            .chain(element.attr("id"))
            .any(|c| {
                matches!(
                    c.to_ascii_lowercase().as_str(),
                    "ad" | "ads"
                        | "advert"
                        | "advertisement"
                        | "advertisements"
                        | "sidebar"
                        | "social-share"
                        | "chapter-nav"
                )
            }))
}

pub(crate) fn visible(element: ElementRef<'_>, web: bool) -> bool {
    !excluded(element, web)
        && !element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(|ancestor| excluded(ancestor, web))
}

fn html_name(element: ElementRef<'_>) -> &str {
    element
        .value()
        .name()
        .rsplit(':')
        .next()
        .unwrap_or_default()
}

fn verbatim(name: &str) -> bool {
    matches!(name, "pre" | "code" | "kbd" | "samp" | "tt")
}

fn unsupported(name: &str) -> bool {
    matches!(
        name,
        "math" | "svg" | "iframe" | "object" | "embed" | "audio" | "video" | "canvas"
    )
}

fn image_dimension(element: ElementRef<'_>, attr: &str) -> Result<Option<u64>, IngestError> {
    let Some(value) = element.attr(attr).map(str::trim) else {
        return Ok(None);
    };
    let value = value.strip_suffix("px").unwrap_or(value);
    let pixels = value
        .parse::<u64>()
        .ok()
        .filter(|pixels| (1..=16_384).contains(pixels));
    pixels.map(Some).ok_or_else(|| {
        crate::error::invalid(
            "HTML image size",
            format!("{attr} must be a positive integer pixel size up to 16384"),
        )
    })
}

fn place_image(element: ElementRef<'_>, image: &mut Block) -> Result<(), IngestError> {
    const EMU_PER_PX: u64 = 9_525;
    let Block::Image {
        width_emu,
        height_emu,
        ..
    } = image
    else {
        return Ok(());
    };
    let (width, height) = (
        image_dimension(element, "width")?,
        image_dimension(element, "height")?,
    );
    let (w, h) = match (width, height) {
        (None, None) => return Ok(()),
        (Some(w), Some(h)) => (w * EMU_PER_PX, h * EMU_PER_PX),
        (Some(w), None) => (
            w * EMU_PER_PX,
            (w * *height_emu).div_ceil(*width_emu / EMU_PER_PX),
        ),
        (None, Some(h)) => (
            (h * *width_emu).div_ceil(*height_emu / EMU_PER_PX),
            h * EMU_PER_PX,
        ),
    };
    if w.max(h) > 16_384 * EMU_PER_PX {
        return Err(crate::error::invalid(
            "HTML image size",
            "unbounded proportional placement",
        ));
    }
    (*width_emu, *height_emu) = (w, h);
    Ok(())
}

fn literal_text(element: ElementRef<'_>) -> Result<String, IngestError> {
    let mut text = String::new();
    for node in element.descendants().skip(1) {
        if let Node::Text(value) = node.value() {
            text.push_str(value);
        } else if let Some(child) = ElementRef::wrap(node) {
            let name = html_name(child);
            if unsupported(name)
                || matches!(
                    name,
                    "img" | "picture" | "figure" | "table" | "ol" | "ul" | "dl"
                )
                || is_note(child)
                || is_note_ref(child)
            {
                return Err(crate::error::invalid(
                    "HTML",
                    format!("unsupported {name} in literal"),
                ));
            }
            if name == "br" {
                text.push('\n');
            }
        }
    }
    Ok(text)
}

fn heading(name: &str) -> Option<u8> {
    match name {
        "h1" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "h5" => Some(5),
        "h6" => Some(6),
        _ => None,
    }
}

fn block_container(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "section"
            | "article"
            | "main"
            | "header"
            | "blockquote"
            | "pre"
            | "li"
            | "ul"
            | "ol"
            | "dl"
            | "dt"
            | "dd"
            | "figure"
            | "figcaption"
            | "address"
            | "details"
            | "summary"
            | "aside"
    )
}

fn block_style(name: &str) -> Option<&'static str> {
    match name {
        "blockquote" => Some("Quote"),
        "caption" | "figcaption" => Some("Caption"),
        _ => None,
    }
}

fn list_number(value: Option<&str>, default: i32) -> Result<i32, IngestError> {
    value.map_or(Ok(default), |value| {
        value
            .trim()
            .parse()
            .map_err(|_| crate::error::invalid("HTML", "invalid list ordinal"))
    })
}

fn run_style(element: ElementRef<'_>, mut run: TextRun) -> TextRun {
    run.verbatim |= verbatim(html_name(element));
    match element.value().name() {
        "strong" | "b" => run.bold = true,
        "em" | "i" | "cite" => run.italic = true,
        "u" => run.underline = true,
        "s" | "strike" | "del" => run.strikethrough = true,
        "sup" => run.superscript = true,
        "sub" => run.subscript = true,
        "a" if !has_role(element, &["backlink"]) => {
            run.hyperlink = element.attr("href").map(str::to_owned);
            if is_note_ref(element) {
                run.footnote_ref = Some(String::new());
            }
        }
        _ => {}
    }
    if let Some(lang) = element.attr("lang").or_else(|| element.attr("xml:lang")) {
        run.lang = Some(lang.to_owned());
    }
    for (key, value) in element
        .attr("style")
        .unwrap_or("")
        .split(';')
        .filter_map(|pair| pair.split_once(':'))
    {
        match (key.trim(), value.trim()) {
            ("font-weight", "bold" | "bolder" | "600" | "700" | "800" | "900") => run.bold = true,
            ("font-style", "italic" | "oblique") => run.italic = true,
            ("text-decoration" | "text-decoration-line", value) => {
                run.underline |= value.split_ascii_whitespace().any(|v| v == "underline");
                run.strikethrough |= value.split_ascii_whitespace().any(|v| v == "line-through");
            }
            _ => {}
        }
    }
    run
}

#[derive(Default)]
struct Runs {
    runs: Vec<TextRun>,
    pending_space: bool,
    anchors: Vec<String>,
    list: Option<ListStyle>,
    paragraph_style: Option<&'static str>,
}

impl Runs {
    fn mark(&mut self, element: ElementRef<'_>) {
        if let Some(id) = element.attr("id").filter(|id| !id.is_empty()) {
            self.anchors.push(id.into());
        }
    }

    fn text(&mut self, text: &str, style: &TextRun, pre: bool) {
        let mut value = String::new();
        if pre || style.verbatim {
            if self.pending_space && !self.runs.is_empty() && !text.starts_with(char::is_whitespace)
            {
                self.runs.push(TextRun {
                    text: " ".into(),
                    ..TextRun::default()
                });
            }
            self.pending_space = false;
            value.push_str(text);
        } else {
            for ch in text.chars() {
                if ch.is_ascii_whitespace() {
                    self.pending_space = true;
                } else {
                    if self.pending_space
                        && (!value.is_empty()
                            || self
                                .runs
                                .last()
                                .is_some_and(|run| !run.text.ends_with('\n')))
                    {
                        value.push(' ');
                    }
                    self.pending_space = false;
                    value.push(ch);
                }
            }
        }
        if !value.is_empty() {
            let mut run = style.clone();
            run.text = value;
            self.runs.push(run);
        }
    }
}

struct Dom<'a, F> {
    prefix: &'a str,
    counter: usize,
    web: bool,
    note_ids: &'a HashSet<String>,
    anchors: Anchors,
    image: F,
}

#[derive(Default)]
pub(crate) struct Anchors(BTreeMap<String, Option<String>>);

impl Anchors {
    fn attach(&mut self, pending: &mut Runs, id: &str) {
        for key in pending.anchors.drain(..) {
            self.0
                .entry(key)
                .and_modify(|existing| *existing = None)
                .or_insert_with(|| Some(id.into()));
        }
    }

    pub(crate) fn link(&self, fragment: &str) -> Result<String, IngestError> {
        match self.0.get(fragment) {
            Some(Some(id)) => Ok(format!("#{id}")),
            Some(None) => Err(crate::error::invalid(
                "HTML link",
                "ambiguous fragment target",
            )),
            None => Err(crate::error::invalid(
                "HTML link",
                "fragment target is missing from the extracted chapter",
            )),
        }
    }

    pub(crate) fn contains(&self, fragment: &str) -> bool {
        self.0.contains_key(fragment)
    }
}

impl<F: FnMut(&str, &str, String, bool) -> Result<Option<Block>, IngestError>> Dom<'_, F> {
    fn id(&mut self) -> String {
        self.counter += 1;
        format!("{}-b{:05}", self.prefix, self.counter)
    }

    fn flush(&mut self, out: &mut Vec<Block>, pending: &mut Runs, level: Option<u8>) {
        pending.pending_space = false;
        let runs = std::mem::take(&mut pending.runs);
        if runs
            .iter()
            .all(|run| run.text.trim().is_empty() && !run.verbatim && run.footnote_ref.is_none())
        {
            return;
        }
        let id = self.id();
        self.anchors.attach(pending, &id);
        out.push(if let Some(level) = level {
            Block::Heading {
                id,
                level,
                runs,
                page_break_before: None,
            }
        } else {
            let mut result = paragraph(id, runs);
            if let Block::Paragraph { style, .. } = &mut result {
                *style = pending
                    .list
                    .map(ListStyle::paragraph_style)
                    .or_else(|| pending.paragraph_style.map(str::to_owned));
            }
            if let Some(list) = &mut pending.list {
                list.label = ListLabel::Continuation;
            }
            result
        });
    }

    fn flow(&mut self, root: ElementRef<'_>, depth: usize) -> Result<Vec<Block>, IngestError> {
        let mut out = Vec::new();
        let mut pending = Runs {
            paragraph_style: block_style(html_name(root)),
            ..Runs::default()
        };
        self.walk(
            root,
            &run_style(root, TextRun::default()),
            &mut pending,
            &mut out,
            depth,
            (heading(root.value().name()), root.value().name() == "pre"),
        )?;
        self.flush(&mut out, &mut pending, heading(root.value().name()));
        Ok(out)
    }

    fn table(&mut self, table: ElementRef<'_>, depth: usize) -> Result<Option<Block>, IngestError> {
        let web = self.web;
        let mut rows = Vec::new();
        for child in table.child_elements().filter(|&el| !excluded(el, web)) {
            let is_group = matches!(child.value().name(), "thead" | "tbody" | "tfoot");
            let candidates: Vec<_> = if is_group {
                child.child_elements().collect()
            } else {
                vec![child]
            };
            for row in candidates
                .into_iter()
                .filter(|&el| el.value().name() == "tr" && !excluded(el, web))
            {
                let mut out = TableRow {
                    header: child.value().name() == "thead",
                    ..TableRow::default()
                };
                for cell in row
                    .child_elements()
                    .filter(|&el| matches!(el.value().name(), "td" | "th") && !excluded(el, web))
                {
                    out.header |= cell.value().name() == "th";
                    let span = |attribute| {
                        cell.attr(attribute)
                            .and_then(|n| n.parse::<u32>().ok())
                            .filter(|&n| n > 1)
                    };
                    out.cells.push(TableCell {
                        grid_span: span("colspan"),
                        row_span: span("rowspan"),
                        blocks: self.flow(cell, depth + 1)?,
                    });
                }
                if !out.cells.is_empty() {
                    rows.push(out);
                }
            }
        }
        Ok((!rows.is_empty()).then(|| Block::Table {
            id: self.id(),
            rows,
        }))
    }

    fn walk(
        &mut self,
        root: ElementRef<'_>,
        style: &TextRun,
        pending: &mut Runs,
        out: &mut Vec<Block>,
        depth: usize,
        (level, pre): (Option<u8>, bool),
    ) -> Result<(), IngestError> {
        if depth > 96 {
            return Err(IngestError::Limit("HTML nesting depth"));
        }
        pending.mark(root);
        let ordered = html_name(root) == "ol";
        let list_level = if ordered || html_name(root) == "ul" {
            let level = 1 + root
                .ancestors()
                .filter_map(ElementRef::wrap)
                .filter(|&el| matches!(html_name(el), "ol" | "ul"))
                .count();
            if level > 9 || ordered && root.attr("type").is_some_and(|kind| kind != "1") {
                return Err(crate::error::invalid(
                    "HTML",
                    "unsupported list depth or numbering type",
                ));
            }
            Some(level as u8)
        } else {
            None
        };
        let reversed = ordered && root.attr("reversed").is_some();
        let mut ordinal = if ordered {
            let default = if reversed {
                i32::try_from(
                    root.child_elements()
                        .filter(|&el| html_name(el) == "li")
                        .count(),
                )
                .map_err(|_| IngestError::Limit("HTML list length"))?
            } else {
                1
            };
            list_number(root.attr("start"), default)?
        } else {
            0
        };
        for node in root.children() {
            if let Node::Text(txt) = node.value() {
                pending.text(txt, style, pre);
                continue;
            }
            let Some(el) = ElementRef::wrap(node) else {
                continue;
            };
            if !excluded(el, self.web) && is_note(el) && el.attr("id").is_none() {
                return Err(crate::error::invalid("HTML", "note body has no ID"));
            }
            if excluded(el, self.web)
                || is_note(el)
                || has_role(el, &["backlink"])
                || el.attr("id").is_some_and(|id| self.note_ids.contains(id))
            {
                continue;
            }
            let name = html_name(el);
            if unsupported(name) {
                return Err(crate::error::invalid(
                    "HTML",
                    format!("unsupported {name} content"),
                ));
            }
            if name == "a" && is_note_ref(el) {
                pending.mark(el);
                let mut marker = run_style(el, style.clone());
                marker.text = el.text().collect();
                pending.runs.push(marker);
                continue;
            }
            if verbatim(name) {
                if name == "pre" {
                    self.flush(out, pending, level);
                }
                pending.mark(el);
                let literal = run_style(el, style.clone());
                pending.text(&literal_text(el)?, &literal, false);
                if name == "pre" {
                    self.flush(out, pending, level);
                }
                continue;
            }
            match name {
                "li" if list_level.is_some() => {
                    self.flush(out, pending, level);
                    let label = if ordered {
                        ordinal = list_number(el.attr("value"), ordinal)?;
                        let position = ordinal;
                        ordinal = ordinal
                            .checked_add(if reversed { -1 } else { 1 })
                            .ok_or(IngestError::Limit("HTML list ordinal"))?;
                        ListLabel::Number(position)
                    } else {
                        ListLabel::Bullet
                    };
                    let previous = pending.list.replace(ListStyle {
                        level: list_level.unwrap_or(1),
                        label,
                    });
                    self.walk(
                        el,
                        &run_style(el, style.clone()),
                        pending,
                        out,
                        depth + 1,
                        (level, pre),
                    )?;
                    self.flush(out, pending, level);
                    pending.list = previous;
                }
                "img" => {
                    let alt = el.attr("alt").unwrap_or("");
                    if let Some(src) = el.attr("src").filter(|s| !s.trim().is_empty()) {
                        let id = self.id();
                        let authored_size =
                            el.attr("width").is_some() || el.attr("height").is_some();
                        if let Some(mut image) = (self.image)(src, alt, id, authored_size)? {
                            place_image(el, &mut image)?;
                            self.flush(out, pending, level);
                            pending.mark(el);
                            self.anchors.attach(pending, image.id());
                            out.push(image);
                            continue;
                        }
                    }
                    pending.mark(el);
                    pending.text(alt, style, pre);
                }
                "br" => {
                    pending.mark(el);
                    pending.pending_space = false;
                    pending.text("\n", style, true);
                }
                "hr" => {
                    self.flush(out, pending, level);
                    let id = self.id();
                    pending.mark(el);
                    self.anchors.attach(pending, &id);
                    out.push(Block::SceneBreak { id });
                }
                "table" => {
                    self.flush(out, pending, level);
                    pending.mark(el);
                    let first = out.len();
                    let web = self.web;
                    for caption in el
                        .child_elements()
                        .filter(|&c| c.value().name() == "caption" && !excluded(c, web))
                    {
                        out.extend(self.flow(caption, depth + 1)?);
                    }
                    out.extend(self.table(el, depth + 1)?);
                    if let Some(id) = first_bookmark(&out[first..]) {
                        self.anchors.attach(pending, id);
                    }
                }
                name if heading(name).is_some() || block_container(name) => {
                    self.flush(out, pending, level);
                    let previous_style = pending.paragraph_style;
                    pending.paragraph_style = block_style(name).or(previous_style);
                    let next_level = heading(name).or(level);
                    self.walk(
                        el,
                        &run_style(el, style.clone()),
                        pending,
                        out,
                        depth + 1,
                        (next_level, pre || name == "pre"),
                    )?;
                    self.flush(out, pending, next_level);
                    pending.paragraph_style = previous_style;
                }
                _ => self.walk(
                    el,
                    &run_style(el, style.clone()),
                    pending,
                    out,
                    depth + 1,
                    (level, pre),
                )?,
            }
        }
        Ok(())
    }
}

pub(crate) fn blocks(
    root: ElementRef<'_>,
    prefix: &str,
    web: bool,
    image: impl FnMut(&str, &str, String, bool) -> Result<Option<Block>, IngestError>,
) -> Result<Vec<Block>, IngestError> {
    blocks_with_anchors(root, prefix, web, &HashSet::new(), image).map(|(blocks, _)| blocks)
}

pub(crate) fn blocks_with_anchors(
    root: ElementRef<'_>,
    prefix: &str,
    web: bool,
    note_ids: &HashSet<String>,
    image: impl FnMut(&str, &str, String, bool) -> Result<Option<Block>, IngestError>,
) -> Result<(Vec<Block>, Anchors), IngestError> {
    let name = html_name(root);
    if !visible(root, web) || unsupported(name) {
        return Err(crate::error::invalid(
            "HTML",
            format!("hidden or unsupported {name} content"),
        ));
    }
    let mut dom = Dom {
        prefix,
        counter: 0,
        web,
        note_ids,
        anchors: Anchors::default(),
        image,
    };
    let blocks = dom.flow(root, 0)?;
    Ok((blocks, dom.anchors))
}

pub(crate) fn first_bookmark(blocks: &[Block]) -> Option<&str> {
    blocks.iter().find_map(|block| match block {
        Block::Table { rows, .. } => rows
            .iter()
            .flat_map(|row| &row.cells)
            .find_map(|cell| first_bookmark(&cell.blocks)),
        _ => Some(block.id()),
    })
}

pub(crate) fn namespace_blocks(blocks: &mut [Block], prefix: &str) {
    for block in blocks {
        let id = match block {
            Block::Paragraph { id, .. }
            | Block::Heading { id, .. }
            | Block::Image { id, .. }
            | Block::PageBreak { id }
            | Block::SceneBreak { id } => id,
            Block::Table { id, rows } => {
                for cell in rows.iter_mut().flat_map(|row| &mut row.cells) {
                    namespace_blocks(&mut cell.blocks, prefix);
                }
                id
            }
        };
        id.insert_str(0, prefix);
    }
}

pub(crate) fn visit_runs(
    blocks: &mut [Block],
    f: &mut impl FnMut(&str, &mut TextRun) -> Result<(), IngestError>,
) -> Result<(), IngestError> {
    for block in blocks {
        match block {
            Block::Paragraph { id, runs, .. }
            | Block::Heading { id, runs, .. }
            | Block::Image {
                id, caption: runs, ..
            } => {
                for run in runs {
                    f(id, run)?;
                }
            }
            Block::Table { rows, .. } => {
                for cell in rows.iter_mut().flat_map(|r| &mut r.cells) {
                    visit_runs(&mut cell.blocks, f)?;
                }
            }
            Block::PageBreak { .. } | Block::SceneBreak { .. } => {}
        }
    }
    Ok(())
}

pub(crate) fn first_heading(blocks: &[Block]) -> Option<String> {
    blocks.iter().find_map(|b| match b {
        Block::Heading { runs, .. } => Some(runs.iter().map(|r| r.text.as_str()).collect()),
        _ => None,
    })
}
