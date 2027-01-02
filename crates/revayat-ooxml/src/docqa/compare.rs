use std::collections::BTreeMap;

use revayat_core::{Block, ListLabel, ListStyle, Report, TableRow, TextRun, strip_bidi_controls};
use roxmltree::Node;

use super::{OoxmlError, paragraph_style, problem, rendered_text};
use crate::{
    lists::NativeNumbering,
    opc::{R, Relationship, RunStyles, W, child, text_of},
    profile::{FontProfile, FontRole, ProfileRun},
    reader::{measure, on, page_break_before},
    render::{bookmark, safe_hyperlink},
    table::{row_cant_split, row_offsets},
};

pub(super) struct RunComparison<'a, 'doc, 'input> {
    pub styles: &'a RunStyles<'doc, 'input>,
    pub rels: &'a BTreeMap<String, Relationship>,
    pub profile: Option<&'a FontProfile>,
}

pub(super) fn compare_text_blocks<'a>(
    root: Node<'_, '_>,
    blocks: impl Iterator<Item = &'a Block>,
    report: &mut Report,
    part: &str,
    lists: &mut NativeNumbering<'_, '_>,
    context: RunComparison<'_, '_, '_>,
) {
    struct PublishedParagraph<'a> {
        anchor: String,
        text: String,
        style: Option<String>,
        caption: Option<String>,
        keep_next: bool,
        layout_breaks: Vec<&'a str>,
        page_break_before: Option<bool>,
        numbering: Option<ListStyle>,
        runs: RunEvidence,
        alignment: Option<String>,
    }
    impl PublishedParagraph<'_> {
        fn text_matches(&self, other: &Self) -> bool {
            self.anchor == other.anchor
                && self.text == other.text
                && self.style == other.style
                && self.caption == other.caption
                && self.layout_breaks == other.layout_breaks
                && self.page_break_before == other.page_break_before
                && self.numbering == other.numbering
        }
    }
    fn expected_block(
        block: &Block,
        expected: &mut Vec<PublishedParagraph<'_>>,
        profile: Option<&FontProfile>,
    ) {
        let (text, style, caption) = match block {
            Block::Heading { runs, level, .. } => {
                (rendered_text(runs), Some(format!("Heading{level}")), None)
            }
            Block::Paragraph { runs, style, .. } => (rendered_text(runs), style.clone(), None),
            Block::Image { caption, .. } => (
                String::new(),
                None,
                (!caption.is_empty()).then(|| rendered_text(caption)),
            ),
            Block::PageBreak { .. } => ("\n".into(), None, None),
            Block::SceneBreak { .. } => ("***".into(), Some("RevayatSceneBreak".into()), None),
            Block::Table { rows, .. } => {
                for block in rows
                    .iter()
                    .flat_map(|row| &row.cells)
                    .flat_map(|cell| &cell.blocks)
                {
                    expected_block(block, expected, profile);
                }
                return;
            }
        };
        let bold_preset = style.as_deref().is_some_and(|style| {
            style == "RevayatBookTitle"
                || style
                    .strip_prefix("Heading")
                    .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
        });
        let mut runs = RunEvidence::default();
        let role = profile.map(|profile| profile.block_role(block));
        for run in block.runs() {
            let link = run.hyperlink.as_deref().map(|destination| {
                destination
                    .strip_prefix('#')
                    .map_or_else(|| destination.to_owned(), |id| format!("#{}", bookmark(id)))
            });
            let font = profile
                .zip(role)
                .map(|(profile, role)| profile.run(role, run));
            runs.push(run, bold_preset, link, font);
        }
        if matches!(block, Block::SceneBreak { .. }) {
            runs.push(
                &TextRun {
                    text: text.clone(),
                    ..Default::default()
                },
                false,
                None,
                None,
            );
        }
        expected.push(PublishedParagraph {
            anchor: bookmark(block.id()),
            text,
            numbering: style
                .as_deref()
                .and_then(ListStyle::from_style)
                .filter(|list| list.label != ListLabel::Continuation),
            style,
            keep_next: caption.is_some(),
            caption,
            runs,
            alignment: profile.zip(role).map(|(profile, role)| {
                if block.runs().is_empty() {
                    "start"
                } else {
                    profile.alignment(role)
                }
                .to_owned()
            }),
            page_break_before: block.page_break_before(),
            layout_breaks: if matches!(block, Block::PageBreak { .. }) {
                vec!["page"]
            } else {
                Vec::new()
            },
        });
    }
    let mut expected = Vec::new();
    for block in blocks {
        expected_block(block, &mut expected, context.profile);
    }
    for p in root
        .descendants()
        .filter(|node| node.has_tag_name((W, "p")))
    {
        if child(p, W, "bookmarkStart").is_some() {
            continue;
        }
        if !matches!(page_break_before(p), Ok(None)) {
            problem(
                report,
                "publication-text",
                part,
                "unexpected pageBreakBefore outside a published block",
            );
        }
        if text_of(p).is_empty() {
            continue;
        }
        let style = paragraph_style(p);
        let generated_caption = style == Some("Caption")
            && p.prev_sibling_element().is_some_and(|image| {
                child(image, W, "bookmarkStart").is_some()
                    && image
                        .descendants()
                        .any(|node| node.has_tag_name((W, "drawing")))
            });
        let generated_front_matter = root.has_tag_name((W, "body"))
            && p.parent() == Some(root)
            && matches!(style, Some("RevayatTOC" | "RevayatBookTitle"));
        if !generated_caption && !generated_front_matter {
            problem(
                report,
                "publication-text",
                part,
                "unexpected text outside a published block",
            );
        }
    }
    lists.reset();
    let actual: Vec<_> = root
        .descendants()
        .filter(|n| n.has_tag_name((W, "p")))
        .filter_map(|p| {
            let name = child(p, W, "bookmarkStart").and_then(|n| n.attribute((W, "name")));
            let numbering = match lists.paragraph(p) {
                Ok(numbering) => numbering,
                Err(error) => {
                    problem(
                        report,
                        "publication-text",
                        name.unwrap_or(part),
                        error.to_string(),
                    );
                    None
                }
            };
            if numbering.is_some() && name.is_none() {
                problem(
                    report,
                    "publication-text",
                    part,
                    "numbering outside a published block",
                );
            }
            let name = name?;
            let direct_break = match page_break_before(p) {
                Ok(value) => value,
                Err(error) => {
                    problem(report, "publication-text", name, error.to_string());
                    None
                }
            };
            let caption = p.next_sibling_element().filter(|&node| {
                paragraph_style(node) == Some("Caption")
                    && child(node, W, "bookmarkStart").is_none()
            });
            if paragraph_style(p) == Some("RevayatSectionPage")
                && crate::sections::section_node(p).is_some()
                && text_of(p).is_empty()
            {
                return Some(PublishedParagraph {
                    anchor: name.to_owned(),
                    text: "\n".into(),
                    style: None,
                    caption: None,
                    keep_next: false,
                    layout_breaks: vec!["page"],
                    page_break_before: direct_break,
                    numbering,
                    runs: RunEvidence::default(),
                    alignment: context
                        .profile
                        .and_then(|_| alignment(p).map(str::to_owned)),
                });
            }
            let mut runs = RunEvidence::default();
            for paragraph in std::iter::once(p).chain(caption) {
                if let Err(error) = runs.collect(paragraph, &context) {
                    problem(report, "publication-emphasis", name, error.to_string());
                }
            }
            Some(PublishedParagraph {
                anchor: name.to_owned(),
                text: text_of(p),
                style: paragraph_style(p).map(str::to_owned),
                caption: caption.map(text_of),
                keep_next: single_child(p, "pPr")
                    .and_then(|properties| single_child(properties, "keepNext"))
                    .is_some_and(on),
                numbering,
                runs,
                alignment: context
                    .profile
                    .and_then(|_| alignment(caption.unwrap_or(p)).map(str::to_owned)),
                page_break_before: direct_break,
                layout_breaks: p
                    .descendants()
                    .chain(caption.into_iter().flat_map(|node| node.descendants()))
                    .filter(|node| node.has_tag_name((W, "br")))
                    .filter_map(|node| node.attribute((W, "type")))
                    .filter(|kind| *kind != "textWrapping")
                    .collect(),
            })
        })
        .collect();
    if let Some((expected, actual)) = expected
        .iter()
        .zip(&actual)
        .find(|(expected, actual)| !expected.text_matches(actual))
    {
        let detail = if expected.anchor == actual.anchor {
            "published text, controls, pagination, numbering, or paragraph style differ from Book IR"
        } else {
            "published block order differs from Book IR"
        };
        problem(report, "publication-text", &expected.anchor, detail);
    } else if expected.len() != actual.len() {
        problem(
            report,
            "publication-text",
            part,
            "published block count differs from Book IR",
        );
    }
    for (expected, actual) in expected.iter().zip(&actual) {
        if !expected.text_matches(actual) {
            continue;
        }
        if expected.keep_next && !actual.keep_next {
            problem(
                report,
                "publication-caption-flow",
                &expected.anchor,
                "captioned image requires an enabled direct keepNext paragraph property",
            );
        }
        if expected.runs.emphasis != actual.runs.emphasis {
            problem(
                report,
                "publication-emphasis",
                &expected.anchor,
                "effective emphasis or protected formatting differs from Book IR",
            );
        }
        if expected.runs.links != actual.runs.links {
            problem(
                report,
                "publication-hyperlink",
                &expected.anchor,
                "linked text or hyperlink destination differs from Book IR",
            );
        }
        if context.profile.is_some()
            && (expected.runs.fonts != actual.runs.fonts || expected.alignment != actual.alignment)
        {
            problem(
                report,
                "font-profile-role",
                &expected.anchor,
                "font family, size, or alignment differs from the approved role",
            );
        }
    }
}

fn alignment<'a>(paragraph: Node<'a, '_>) -> Option<&'a str> {
    single_child(single_child(paragraph, "pPr")?, "jc")?.attribute((W, "val"))
}

pub(super) fn compare_title(
    paragraph: Node<'_, '_>,
    title: &str,
    context: RunComparison<'_, '_, '_>,
    report: &mut Report,
) -> Result<(), OoxmlError> {
    if let Some(profile) = context.profile {
        let run = TextRun {
            text: title.into(),
            ..TextRun::default()
        };
        let mut expected = RunEvidence::default();
        expected.push(&run, false, None, Some(profile.run(FontRole::Title, &run)));
        let mut actual = RunEvidence::default();
        actual.collect(paragraph, &context)?;
        if actual.fonts != expected.fonts
            || actual.emphasis != expected.emphasis
            || alignment(paragraph) != Some(profile.alignment(FontRole::Title))
        {
            problem(
                report,
                "font-profile-role",
                "title",
                "title typography differs from the approved role",
            );
        }
    }
    Ok(())
}

#[derive(PartialEq, Eq)]
struct Emphasis {
    bold: bool,
    italic: bool,
    verbatim: bool,
    underline: bool,
    strikethrough: bool,
    superscript: bool,
    subscript: bool,
}

#[derive(Default)]
struct RunEvidence {
    emphasis: Vec<(usize, Emphasis)>,
    links: Vec<(usize, Option<String>)>,
    fonts: Vec<(usize, Option<(String, u16)>)>,
}

impl RunEvidence {
    fn push(
        &mut self,
        run: &TextRun,
        bold_preset: bool,
        link: Option<String>,
        font: Option<ProfileRun>,
    ) {
        let style = font.map(|font| (font.family().to_owned(), font.half_points));
        let bold = font.map_or(run.bold || bold_preset, ProfileRun::bold);
        let italic = font.map_or(run.italic, |font| font.italic);
        self.push_run(run, bold, italic, link, style);
    }

    fn push_run(
        &mut self,
        run: &TextRun,
        bold: bool,
        italic: bool,
        link: Option<String>,
        font: Option<(String, u16)>,
    ) {
        let length = strip_bidi_controls(&run.text)
            .chars()
            .filter(|c| !matches!(c, '\r' | '\n'))
            .count();
        if length == 0 {
            return;
        }
        let emphasis = Emphasis {
            bold,
            italic,
            verbatim: run.verbatim,
            underline: run.underline,
            strikethrough: run.strikethrough,
            superscript: run.superscript,
            subscript: run.subscript,
        };
        coalesce(&mut self.emphasis, length, emphasis);
        coalesce(&mut self.links, length, link);
        coalesce(&mut self.fonts, length, font);
    }

    fn collect(
        &mut self,
        paragraph: Node<'_, '_>,
        context: &RunComparison<'_, '_, '_>,
    ) -> Result<(), OoxmlError> {
        for run in paragraph.descendants().filter(|n| n.has_tag_name((W, "r"))) {
            let appearance = context.styles.for_run(run)?;
            let link = run
                .ancestors()
                .take_while(|node| *node != paragraph)
                .find(|node| node.has_tag_name((W, "hyperlink")))
                .map(|link| hyperlink_destination(link, context.rels).unwrap_or_default());
            let font = context.profile.and_then(|_| run_font(run));
            let mut text = String::new();
            for node in run
                .children()
                .filter(|n| n.tag_name().namespace() == Some(W))
            {
                match node.tag_name().name() {
                    "t" => text.push_str(node.text().unwrap_or_default()),
                    "tab" => text.push('\t'),
                    "br" | "cr" => text.push('\n'),
                    "noBreakHyphen" => text.push('\u{2011}'),
                    "softHyphen" => text.push('\u{00ad}'),
                    _ => {}
                }
            }
            for formatted in appearance.text_runs(&text) {
                self.push_run(
                    &formatted,
                    formatted.bold,
                    formatted.italic,
                    link.clone(),
                    font.clone(),
                );
            }
        }
        Ok(())
    }
}

fn run_font(run: Node<'_, '_>) -> Option<(String, u16)> {
    let props = single_child(run, "rPr")?;
    let fonts = single_child(props, "rFonts")?;
    let family = fonts.attribute((W, "cs"))?;
    let size = single_child(props, "szCs")?.attribute((W, "val"))?;
    let represented = ["ascii", "hAnsi", "eastAsia"]
        .into_iter()
        .all(|tag| fonts.attribute((W, tag)) == Some(family));
    if !represented
        || fonts
            .attributes()
            .any(|attribute| attribute.name().to_ascii_lowercase().ends_with("theme"))
        || single_child(props, "sz")?.attribute((W, "val"))? != size
    {
        return None;
    }
    Some((family.to_owned(), size.parse().ok()?))
}

fn single_child<'a, 'input>(node: Node<'a, 'input>, tag: &str) -> Option<Node<'a, 'input>> {
    let mut children = node.children().filter(|child| child.has_tag_name((W, tag)));
    let first = children.next()?;
    children.next().is_none().then_some(first)
}

fn coalesce<T: PartialEq>(ranges: &mut Vec<(usize, T)>, length: usize, value: T) {
    if let Some((last_length, last)) = ranges.last_mut()
        && *last == value
    {
        *last_length += length;
    } else {
        ranges.push((length, value));
    }
}

fn hyperlink_destination(
    link: Node<'_, '_>,
    rels: &BTreeMap<String, Relationship>,
) -> Option<String> {
    match (link.attribute((W, "anchor")), link.attribute((R, "id"))) {
        (Some(anchor), None) => Some(format!("#{anchor}")),
        (None, Some(id)) => rels
            .get(id)
            .filter(|r| {
                r.external && r.kind == format!("{R}/hyperlink") && safe_hyperlink(&r.target)
            })
            .map(|r| r.target.clone()),
        _ => None,
    }
}

pub(super) fn compare_table_rows<'a>(
    root: Node<'_, '_>,
    blocks: impl Iterator<Item = &'a Block>,
    report: &mut Report,
    part: &str,
) -> Result<(), OoxmlError> {
    fn tables<'a>(blocks: impl Iterator<Item = &'a Block>, out: &mut Vec<&'a [TableRow]>) {
        for block in blocks {
            if let Block::Table { rows, .. } = block {
                out.push(rows);
                for cell in rows.iter().flat_map(|row| &row.cells) {
                    tables(cell.blocks.iter(), out);
                }
            }
        }
    }
    let mut expected = Vec::new();
    tables(blocks, &mut expected);
    let actual: Vec<_> = root
        .descendants()
        .filter(|n| n.has_tag_name((W, "tbl")))
        .collect();
    let mut changed = expected.len() != actual.len();
    for (expected, actual) in expected.into_iter().zip(actual) {
        changed |= !table_matches(expected, actual)?;
    }
    if changed {
        problem(
            report,
            "table-structure",
            part,
            "published table rows, row properties, spans, or cell contents differ from Book IR",
        );
    }
    Ok(())
}

fn table_matches(expected: &[TableRow], table: Node<'_, '_>) -> Result<bool, OoxmlError> {
    let mut rows = table.children().filter(|n| n.has_tag_name((W, "tr")));
    let mut active: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    for expected_row in expected {
        let Some(row) = rows.next() else {
            return Ok(false);
        };
        let (before, after) = row_offsets(row)?;
        let header = child(row, W, "trPr")
            .and_then(|p| child(p, W, "tblHeader"))
            .is_some_and(on);
        if (before, after, header, row_cant_split(row)?)
            != (
                expected_row.grid_before,
                expected_row.grid_after,
                expected_row.header,
                expected_row.cant_split,
            )
        {
            return Ok(false);
        }
        let mut column = before;
        let mut next = BTreeMap::new();
        let mut expected_cells = expected_row.cells.iter();
        for cell in row.children().filter(|n| n.has_tag_name((W, "tc"))) {
            let properties = child(cell, W, "tcPr");
            if properties.and_then(|p| child(p, W, "hMerge")).is_some() {
                return Ok(false);
            }
            let width = properties
                .and_then(|p| child(p, W, "gridSpan"))
                .map_or(Ok(1), |span| measure(span, "val"))?;
            let merge = properties
                .and_then(|p| child(p, W, "vMerge"))
                .map(|m| m.attribute((W, "val")).unwrap_or("continue"));
            let (span, remaining, expected_merge, blocks) =
                if let Some((span, remaining)) = active.remove(&column) {
                    (span, remaining, Some("continue"), &[][..])
                } else if let Some(cell) = expected_cells.next() {
                    let remaining = cell.row_span.unwrap_or(1);
                    (
                        cell.grid_span.unwrap_or(1),
                        remaining,
                        (remaining > 1).then_some("restart"),
                        cell.blocks.as_slice(),
                    )
                } else {
                    return Ok(false);
                };
            if width != span || merge != expected_merge || !cell_owns_blocks(cell, blocks) {
                return Ok(false);
            }
            if remaining > 1 {
                next.insert(column, (span, remaining - 1));
            }
            let Some(end) = column
                .checked_add(width)
                .filter(|&end| width > 0 && end <= 256)
            else {
                return Ok(false);
            };
            column = end;
        }
        if expected_cells.next().is_some()
            || !active.is_empty()
            || column.saturating_add(after) > 256
        {
            return Ok(false);
        }
        active = next;
    }
    Ok(rows.next().is_none() && active.is_empty())
}

fn cell_owns_blocks(cell: Node<'_, '_>, blocks: &[Block]) -> bool {
    let owner = |block: &Block| match block {
        Block::Table { .. } => None,
        _ => Some(bookmark(block.id())),
    };
    cell.children()
        .filter_map(|node| {
            if node.has_tag_name((W, "tbl")) {
                Some(None)
            } else if node.has_tag_name((W, "p")) {
                let name = child(node, W, "bookmarkStart")?.attribute((W, "name"))?;
                Some(Some(name.to_owned()))
            } else {
                None
            }
        })
        .eq(blocks.iter().map(owner))
}
