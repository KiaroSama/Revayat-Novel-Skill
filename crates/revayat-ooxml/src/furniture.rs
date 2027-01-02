use std::{
    collections::BTreeMap,
    fmt::Write as _,
    io::{Seek, Write},
};

use revayat_core::Furniture;
use roxmltree::Node;
use zip::ZipWriter;

use crate::{
    OoxmlError,
    opc::{self, Package, R, Relationship, W, required},
    render::{Relationships, Renderer},
    writer::{furniture, xml_part},
};

pub(crate) fn read(
    package: &mut Package,
    rels: &BTreeMap<String, Relationship>,
    section: Node<'_, '_>,
) -> Result<Furniture, OoxmlError> {
    let mut result = Furniture::default();
    for reference in section.children().filter(Node::is_element) {
        let (kind, root, text, page) = match (
            reference.tag_name().namespace(),
            reference.tag_name().name(),
        ) {
            (Some(W), "headerReference") => {
                ("header", "hdr", &mut result.header, &mut result.header_page)
            }
            (Some(W), "footerReference") => {
                ("footer", "ftr", &mut result.footer, &mut result.footer_page)
            }
            _ => continue,
        };
        if required(reference, Some(W), "type")? != "default" {
            return Err(OoxmlError::Unsupported(format!(
                "non-default {kind} reference"
            )));
        }
        if text.is_some() {
            return Err(OoxmlError::Package(format!(
                "duplicate default {kind} reference"
            )));
        }
        let id = required(reference, Some(R), "id")?;
        let target = rels
            .get(id)
            .filter(|relationship| {
                !relationship.external && relationship.kind == format!("{R}/{kind}")
            })
            .ok_or_else(|| OoxmlError::Package(format!("invalid {kind} relationship {id}")))?;
        let xml = package.xml(&target.target)?;
        let parsed = opc::parse(&xml, &target.target)?;
        let body = parsed.root_element();
        if !body.has_tag_name((W, root)) {
            return Err(opc::xml_error(&target.target, format!("expected w:{root}")));
        }
        let contents = read_part(body, &target.target)?;
        *text = Some(contents.text);
        *page = contents.page;
    }
    Ok(result)
}

#[derive(Default)]
enum Field {
    #[default]
    None,
    Instruction(String),
    Result,
}

#[derive(Default)]
struct Contents {
    text: String,
    page: bool,
    field: Field,
}

impl Contents {
    fn text(&mut self, value: &str, part: &str) -> Result<(), OoxmlError> {
        match self.field {
            Field::Result => Ok(()),
            Field::None if !self.page || value.is_empty() => {
                self.text.push_str(value);
                Ok(())
            }
            Field::None => Err(unsupported(part, "authored content after PAGE field")),
            Field::Instruction(_) => Err(unsupported(part, "authored content inside field code")),
        }
    }

    fn field_char(&mut self, node: Node<'_, '_>, part: &str) -> Result<(), OoxmlError> {
        unlocked_leaf(node, part)?;
        let value = required(node, Some(W), "fldCharType")?;
        self.field = match (value, std::mem::take(&mut self.field)) {
            ("begin", Field::None) if !self.page => Field::Instruction(String::new()),
            ("separate", Field::Instruction(instruction)) => {
                validate_page_field(&instruction, part)?;
                Field::Result
            }
            ("end", Field::Instruction(instruction)) => {
                validate_page_field(&instruction, part)?;
                self.page = true;
                Field::None
            }
            ("end", Field::Result) => {
                self.page = true;
                Field::None
            }
            _ => {
                return Err(unsupported(
                    part,
                    "nested, repeated, or out-of-order PAGE field",
                ));
            }
        };
        Ok(())
    }

    fn simple_page(&mut self, node: Node<'_, '_>, part: &str) -> Result<(), OoxmlError> {
        if self.page || !matches!(self.field, Field::None) || locked(node) {
            return Err(unsupported(part, "nested, repeated, or locked PAGE field"));
        }
        validate_page_field(required(node, Some(W), "instr")?, part)?;
        self.field = Field::Result;
        for child in node.children().filter(Node::is_element) {
            if !child.has_tag_name((W, "r")) {
                return Err(unsupported(part, "non-run PAGE field result"));
            }
            self.run(child, part, false)?;
        }
        self.field = Field::None;
        self.page = true;
        Ok(())
    }

    fn run(
        &mut self,
        node: Node<'_, '_>,
        part: &str,
        complex_field: bool,
    ) -> Result<(), OoxmlError> {
        for child in node.children().filter(Node::is_element) {
            let name = child.tag_name().name();
            if child.tag_name().namespace() != Some(W) {
                return Err(unsupported(part, name));
            }
            match name {
                "rPr" => validate_properties(child, part)?,
                "lastRenderedPageBreak" => leaf(child, part)?,
                "t" => self.text(&leaf_text(child, part)?, part)?,
                "tab" | "cr" | "br" | "noBreakHyphen" | "softHyphen" => {
                    leaf(child, part)?;
                    let value = match name {
                        "tab" => "\t",
                        "noBreakHyphen" => "\u{2011}",
                        "softHyphen" => "\u{00ad}",
                        "cr" => "\n",
                        "br" if matches!(
                            child.attribute((W, "type")),
                            None | Some("textWrapping")
                        ) && matches!(
                            child.attribute((W, "clear")),
                            None | Some("none")
                        ) =>
                        {
                            "\n"
                        }
                        _ => return Err(unsupported(part, "non-text-wrapping break")),
                    };
                    self.text(value, part)?;
                }
                "fldChar" if complex_field => self.field_char(child, part)?,
                "instrText" if complex_field => {
                    let value = leaf_text(child, part)?;
                    if let Field::Instruction(instruction) = &mut self.field {
                        instruction.push_str(&value);
                    } else {
                        return Err(unsupported(part, "field instruction outside a field code"));
                    }
                }
                _ => return Err(unsupported(part, name)),
            }
        }
        Ok(())
    }
}

fn read_part(root: Node<'_, '_>, part: &str) -> Result<Contents, OoxmlError> {
    let mut contents = Contents::default();
    for (index, paragraph) in root.children().filter(Node::is_element).enumerate() {
        if !paragraph.has_tag_name((W, "p")) {
            return Err(unsupported(part, paragraph.tag_name().name()));
        }
        if crate::reader::page_break_before(paragraph)?.is_some() {
            return Err(unsupported(part, "unrepresented pageBreakBefore"));
        }
        if index > 0 {
            contents.text("\n", part)?;
        }
        for item in paragraph.children().filter(Node::is_element) {
            let name = item.tag_name().name();
            if item.tag_name().namespace() != Some(W) {
                return Err(unsupported(part, name));
            }
            match name {
                "pPr" => validate_properties(item, part)?,
                "proofErr" => leaf(item, part)?,
                "r" => contents.run(item, part, true)?,
                "fldSimple" => contents.simple_page(item, part)?,
                _ => return Err(unsupported(part, name)),
            }
        }
        if !matches!(contents.field, Field::None) {
            return Err(unsupported(part, "unclosed PAGE field"));
        }
    }
    Ok(contents)
}

fn validate_page_field(instruction: &str, part: &str) -> Result<(), OoxmlError> {
    let mut words = instruction.split_ascii_whitespace();
    if !words
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("PAGE"))
    {
        return Err(unsupported(part, "unsupported field instruction"));
    }
    match (words.next(), words.next(), words.next()) {
        (None, None, None) => Ok(()),
        (Some("\\*"), Some(switch), None) if switch.eq_ignore_ascii_case("MERGEFORMAT") => Ok(()),
        _ => Err(unsupported(part, "unsupported PAGE field switches")),
    }
}

fn leaf(node: Node<'_, '_>, part: &str) -> Result<(), OoxmlError> {
    if node
        .children()
        .any(|child| child.is_element() || child.text().is_some_and(|text| !text.trim().is_empty()))
    {
        return Err(unsupported(part, node.tag_name().name()));
    }
    Ok(())
}

fn leaf_text(node: Node<'_, '_>, part: &str) -> Result<String, OoxmlError> {
    if node.children().any(|child| child.is_element()) {
        return Err(unsupported(part, node.tag_name().name()));
    }
    Ok(node
        .children()
        .filter(Node::is_text)
        .filter_map(|child| child.text())
        .collect())
}

fn locked(node: Node<'_, '_>) -> bool {
    node.attribute((W, "fldLock"))
        .is_some_and(|value| !matches!(value, "false" | "off" | "0"))
}

fn unlocked_leaf(node: Node<'_, '_>, part: &str) -> Result<(), OoxmlError> {
    if locked(node) {
        return Err(unsupported(part, "locked PAGE field"));
    }
    leaf(node, part)
}

fn validate_properties(node: Node<'_, '_>, part: &str) -> Result<(), OoxmlError> {
    if node.descendants().any(|child| {
        child.tag_name().namespace() == Some(W)
            && match child.tag_name().name() {
                "vanish" | "webHidden" => {
                    !matches!(child.attribute((W, "val")), Some("0" | "false" | "off"))
                }
                "rPrChange" | "pPrChange" | "sectPr" => true,
                _ => false,
            }
    }) {
        return Err(unsupported(part, "hidden or revision-marked properties"));
    }
    Ok(())
}

fn unsupported(part: &str, content: &str) -> OoxmlError {
    OoxmlError::Unsupported(format!("{part} contains {content}"))
}

pub(crate) fn write<T: Write + Seek>(
    zip: &mut ZipWriter<T>,
    types: &mut BTreeMap<String, String>,
    main: &mut Relationships,
    writer: &Renderer<'_>,
    index: usize,
    content: &Furniture,
) -> Result<String, OoxmlError> {
    let mut references = String::new();
    for (kind, tag, text, page) in [
        (
            "header",
            "hdr",
            content.header.as_deref(),
            content.header_page,
        ),
        (
            "footer",
            "ftr",
            content.footer.as_deref(),
            content.footer_page,
        ),
    ] {
        if text.is_none() && !page {
            continue;
        }
        let name = format!("{kind}{index}.xml");
        let id = main.add(kind, &name, false);
        let _ = write!(
            references,
            r#"<w:{kind}Reference w:type="default" r:id="{id}"/>"#
        );
        xml_part(
            zip,
            types,
            &format!("word/{name}"),
            kind,
            furniture(writer, tag, text.unwrap_or_default(), page)?,
        )?;
    }
    Ok(references)
}
