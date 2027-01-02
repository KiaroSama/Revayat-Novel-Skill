use crate::{
    OoxmlError, furniture,
    opc::{Package, Relationship, W, child, required},
    reader::{measure, on},
};
use revayat_core::{
    Block, BookDocument, DocumentSection, Orientation, PageNumberFormat, PageNumbering,
    SectionColumns, SectionKind, SourceFormat,
};
use roxmltree::Node;
use std::collections::BTreeMap;

fn read_page_numbering(section: Node<'_, '_>) -> Result<Option<PageNumbering>, OoxmlError> {
    let mut elements = section
        .children()
        .filter(|node| node.has_tag_name((W, "pgNumType")));
    let Some(numbering) = elements.next() else {
        return Ok(None);
    };
    if elements.next().is_some()
        || numbering.attributes().any(|attribute| {
            attribute.namespace() != Some(W) || !matches!(attribute.name(), "fmt" | "start")
        })
        || numbering.children().any(|child| {
            child.is_element() || child.text().is_some_and(|text| !text.trim().is_empty())
        })
    {
        return Err(OoxmlError::Unsupported(
            "unsupported section page numbering".into(),
        ));
    }
    let format = match numbering.attribute((W, "fmt")) {
        None | Some("decimal") => PageNumberFormat::Decimal,
        Some("lowerRoman") => PageNumberFormat::LowerRoman,
        Some("upperRoman") => PageNumberFormat::UpperRoman,
        _ => {
            return Err(OoxmlError::Unsupported(
                "unsupported page number format".into(),
            ));
        }
    };
    let start = numbering
        .attribute((W, "start"))
        .map(|_| measure(numbering, "start"))
        .transpose()?;
    let value = PageNumbering { format, start };
    if !value.valid_start() {
        return Err(OoxmlError::Unsupported(
            "page number start exceeds supported range".into(),
        ));
    }
    Ok((!value.is_default()).then_some(value))
}

fn page_numbering_xml(numbering: Option<PageNumbering>) -> String {
    let Some(numbering) = numbering else {
        return String::new();
    };
    let format = match numbering.format {
        PageNumberFormat::Decimal => "decimal",
        PageNumberFormat::LowerRoman => "lowerRoman",
        PageNumberFormat::UpperRoman => "upperRoman",
    };
    let start = numbering
        .start
        .map_or_else(String::new, |start| format!(r#" w:start="{start}""#));
    format!(r#"<w:pgNumType w:fmt="{format}"{start}/>"#)
}

pub(crate) fn section_node<'a, 'd>(n: Node<'a, 'd>) -> Option<Node<'a, 'd>> {
    if n.has_tag_name((W, "sectPr")) {
        Some(n)
    } else if n.has_tag_name((W, "p")) {
        child(n, W, "pPr").and_then(|p| child(p, W, "sectPr"))
    } else {
        None
    }
}

pub(crate) fn read(
    package: &mut Package,
    rels: &BTreeMap<String, Relationship>,
    n: Node<'_, '_>,
    index: usize,
    end: usize,
) -> Result<DocumentSection, OoxmlError> {
    let page_numbering = read_page_numbering(n)?;
    if child(n, W, "titlePg").is_some_and(on) {
        return Err(OoxmlError::Unsupported(
            "section has distinct first-page furniture".into(),
        ));
    }
    let mut result = DocumentSection {
        index,
        end,
        page_numbering,
        ..Default::default()
    };
    let page = &mut result.geometry;
    if let Some(sz) = child(n, W, "pgSz") {
        page.width_twips = measure(sz, "w")?;
        page.height_twips = measure(sz, "h")?;
        page.orientation = match sz.attribute((W, "orient")) {
            Some("landscape") => Orientation::Landscape,
            Some("portrait") => Orientation::Portrait,
            None if page.width_twips > page.height_twips => Orientation::Landscape,
            None => Orientation::Portrait,
            _ => {
                return Err(OoxmlError::Unsupported(
                    "invalid section orientation".into(),
                ));
            }
        };
    }
    if let Some(m) = child(n, W, "pgMar") {
        page.margin_top_twips = measure(m, "top")?;
        page.margin_bottom_twips = measure(m, "bottom")?;
        let (left, right) = (measure(m, "left")?, measure(m, "right")?);
        (page.margin_inner_twips, page.margin_outer_twips) = if child(n, W, "bidi").is_some_and(on)
        {
            (right, left)
        } else {
            (left, right)
        };
        for (key, out) in [
            ("header", &mut result.header_distance),
            ("footer", &mut result.footer_distance),
            ("gutter", &mut result.gutter),
        ] {
            if m.attribute((W, key)).is_some() {
                *out = measure(m, key)?;
            }
        }
    }
    if let Some(kind) = child(n, W, "type") {
        result.kind = match required(kind, Some(W), "val")? {
            "nextPage" => SectionKind::NextPage,
            "evenPage" => SectionKind::EvenPage,
            "oddPage" => SectionKind::OddPage,
            "continuous" => SectionKind::Continuous,
            "nextColumn" => SectionKind::NextColumn,
            _ => return Err(OoxmlError::Unsupported("invalid section type".into())),
        };
    }
    if let Some(cols) = child(n, W, "cols") {
        result.columns = Some(read_columns(cols)?);
    }
    result.furniture = furniture::read(package, rels, n)?;
    page.validate()?;
    result.vertical_alignment = read_vertical_alignment(n)?;
    Ok(result)
}

fn read_columns(cols: Node<'_, '_>) -> Result<SectionColumns, OoxmlError> {
    let parse_flag = |name: &str, default: bool| match cols.attribute((W, name)) {
        None => Ok(default),
        Some("true" | "on" | "1") => Ok(true),
        Some("false" | "off" | "0") => Ok(false),
        _ => Err(OoxmlError::Unsupported(format!(
            "invalid column attribute {name}"
        ))),
    };
    if !parse_flag("equalWidth", true)? {
        return Err(OoxmlError::Unsupported("unequal section columns".into()));
    }
    let count = if cols.attribute((W, "num")).is_some() {
        measure(cols, "num")?
    } else {
        1
    };
    let spacing_twips = if cols.attribute((W, "space")).is_some() {
        measure(cols, "space")?
    } else {
        720
    };
    let separator = parse_flag("sep", false)?;
    Ok(SectionColumns {
        count,
        spacing_twips,
        separator,
    })
}

pub(crate) fn xml(section: &DocumentSection, references: &str) -> String {
    let g = section.geometry;
    let page_numbering = page_numbering_xml(section.page_numbering);
    let orientation = if g.orientation == Orientation::Landscape {
        "landscape"
    } else {
        "portrait"
    };
    let alignment = vertical_alignment_xml(section.vertical_alignment);
    let kind = match section.kind {
        SectionKind::NextPage => "nextPage",
        SectionKind::Continuous => "continuous",
        SectionKind::OddPage => "oddPage",
        SectionKind::EvenPage => "evenPage",
        SectionKind::NextColumn => "nextColumn",
    };
    let columns = section.columns.map_or_else(String::new, |cols| {
        format!(
            r#"<w:cols w:num="{}" w:space="{}" w:sep="{}" w:equalWidth="1"/>"#,
            cols.count,
            cols.spacing_twips,
            u8::from(cols.separator)
        )
    });
    format!(
        r#"<w:sectPr>{references}<w:type w:val="{kind}"/><w:pgSz w:w="{}" w:h="{}" w:orient="{orientation}"/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="{}" w:footer="{}" w:gutter="{}"/>{page_numbering}{columns}{alignment}<w:bidi/></w:sectPr>"#,
        g.width_twips,
        g.height_twips,
        g.margin_top_twips,
        g.margin_inner_twips,
        g.margin_bottom_twips,
        g.margin_outer_twips,
        section.header_distance,
        section.footer_distance,
        section.gutter
    )
}

// Preserve explicit Word boundaries even when adjacent sections share all measurements.
// For PDF, split at physical changes of page geometry or a new source chapter.
pub(crate) fn plan(book: &BookDocument) -> Vec<DocumentSection> {
    if !book.sections.is_empty() {
        return book.sections.clone();
    }
    let mut result = Vec::new();
    let mut geometry = book.page_geometry;
    let mut count = 0;
    for chapter in &book.chapters {
        if book.source_format != SourceFormat::Pdf {
            count += chapter.blocks.len();
            continue;
        }
        let mut pages = chapter.provenance.iter().flat_map(|p| &p.pages);
        if let Some(page) = pages.next() {
            if count > 0 {
                result.push(DocumentSection {
                    end: count,
                    index: result.len(),
                    geometry,
                    ..Default::default()
                });
            }
            geometry = page.geometry.unwrap_or(book.page_geometry);
        }
        for block in &chapter.blocks {
            count += 1;
            if matches!(block, Block::PageBreak { .. })
                && let Some(next) = pages.next().and_then(|p| p.geometry)
                && next != geometry
            {
                result.push(DocumentSection {
                    end: count,
                    index: result.len(),
                    geometry,
                    ..Default::default()
                });
                geometry = next;
            }
        }
    }
    result.push(DocumentSection {
        end: count,
        index: result.len(),
        geometry,
        ..Default::default()
    });
    result
}

pub(crate) fn verify(
    package: &mut Package,
    rels: &BTreeMap<String, Relationship>,
    body: Node<'_, '_>,
    book: &BookDocument,
) -> Result<bool, OoxmlError> {
    let mut expected = plan(book);
    let total = expected.len();
    let mut index = 0;
    let mut count = 0;
    for node in body.children().filter(Node::is_element) {
        if node.has_tag_name((W, "tbl"))
            || (node.has_tag_name((W, "p")) && child(node, W, "bookmarkStart").is_some())
        {
            count += 1;
        }
        if let Some(n) = section_node(node) {
            let Some(wanted) = expected.get_mut(index) else {
                return Ok(false);
            };
            let mut actual = read(package, rels, n, wanted.index, count)?;
            if n.has_tag_name((W, "sectPr")) && node == n && index + 1 != total {
                return Ok(false);
            }
            if book.sections.is_empty() {
                // Command-line headers and page numbers are independent of the source geometry.
                actual.furniture = Default::default();
            } else {
                let f = &mut wanted.furniture;
                for (value, page) in [
                    (&mut f.header, f.header_page),
                    (&mut f.footer, f.footer_page),
                ] {
                    if value.is_some() || page {
                        *value = Some(crate::docqa::rendered_text(&[revayat_core::TextRun {
                            text: value.take().unwrap_or_default(),
                            ..Default::default()
                        }]));
                    }
                }
            }
            if actual != *wanted {
                return Ok(false);
            }
            index += 1;
        }
    }
    Ok(index == expected.len()
        && body
            .last_element_child()
            .is_some_and(|n| n.has_tag_name((W, "sectPr"))))
}

pub(crate) fn boundary(body: &mut String, start: usize, properties: &str) {
    let last = &body[start..];
    if last.ends_with("</w:p>")
        && let Some(offset) = last.rfind("</w:pPr>")
    {
        body.insert_str(start + offset, properties);
    } else {
        body.push_str(&format!(r#"<w:p><w:pPr><w:pStyle w:val="RevayatSectionBoundary"/><w:bidi/>{properties}</w:pPr></w:p>"#));
    }
}

fn read_vertical_alignment(
    section: Node<'_, '_>,
) -> Result<Option<revayat_core::SectionVerticalAlignment>, OoxmlError> {
    use revayat_core::SectionVerticalAlignment;

    let mut alignments = section.children().filter(|n| n.has_tag_name((W, "vAlign")));
    let Some(alignment) = alignments.next() else {
        return Ok(None);
    };
    if alignments.next().is_some()
        || alignment
            .attributes()
            .any(|attribute| attribute.namespace() != Some(W) || attribute.name() != "val")
        || alignment.children().any(|child| {
            child.is_element() || child.text().is_some_and(|text| !text.trim().is_empty())
        })
    {
        return Err(OoxmlError::Unsupported(
            "malformed section vertical alignment".into(),
        ));
    }
    let value = match required(alignment, Some(W), "val")? {
        "top" => SectionVerticalAlignment::Top,
        "center" => SectionVerticalAlignment::Center,
        "both" => SectionVerticalAlignment::Both,
        "bottom" => SectionVerticalAlignment::Bottom,
        _ => {
            return Err(OoxmlError::Unsupported(
                "invalid section vertical alignment".into(),
            ));
        }
    };
    Ok(Some(value))
}

fn vertical_alignment_xml(alignment: Option<revayat_core::SectionVerticalAlignment>) -> String {
    use revayat_core::SectionVerticalAlignment;

    let value = match alignment {
        Some(SectionVerticalAlignment::Top) => "top",
        Some(SectionVerticalAlignment::Center) => "center",
        Some(SectionVerticalAlignment::Both) => "both",
        Some(SectionVerticalAlignment::Bottom) => "bottom",
        None => return String::new(),
    };
    format!(r#"<w:vAlign w:val="{value}"/>"#)
}
