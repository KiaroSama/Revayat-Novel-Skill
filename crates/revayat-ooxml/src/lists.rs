use std::{collections::BTreeMap, fmt::Write as _};

use revayat_core::{ListLabel, ListStyle};
use roxmltree::Node;

use crate::{
    OoxmlError,
    opc::{Package, Relationship, W, child, escape, related, required},
};

#[derive(Default)]
pub(crate) struct Numbering {
    styles: BTreeMap<String, ListStyle>,
    instances: Vec<ListStyle>,
}

#[derive(Clone, Copy)]
struct Counter {
    ordinal: i32,
    restart: u8,
}

#[derive(Default)]
pub(crate) struct NativeNumbering<'a, 'input> {
    abstracts: BTreeMap<u32, Node<'a, 'input>>,
    instances: BTreeMap<u32, Node<'a, 'input>>,
    counters: BTreeMap<u32, [Option<Counter>; 9]>,
}

impl<'a, 'input> NativeNumbering<'a, 'input> {
    pub(crate) fn xml(
        package: &mut Package,
        relationships: &BTreeMap<String, Relationship>,
    ) -> Result<Option<String>, OoxmlError> {
        related(relationships, "numbering")?
            .map(|part| package.xml(part))
            .transpose()
    }

    pub(crate) fn new(root: Option<Node<'a, 'input>>) -> Result<Self, OoxmlError> {
        let mut numbering = Self::default();
        if let Some(root) = root {
            if !root.has_tag_name((W, "numbering")) {
                return Err(OoxmlError::Package("expected Word numbering root".into()));
            }
            for node in root.children().filter(Node::is_element) {
                let (index, attribute) = match node.tag_name().name() {
                    "abstractNum" if node.tag_name().namespace() == Some(W) => {
                        (&mut numbering.abstracts, "abstractNumId")
                    }
                    "num" if node.tag_name().namespace() == Some(W) => {
                        (&mut numbering.instances, "numId")
                    }
                    _ => continue,
                };
                let id = required(node, Some(W), attribute)?
                    .parse::<u32>()
                    .map_err(|_| OoxmlError::Package(format!("invalid {attribute}")))?;
                if index.insert(id, node).is_some() {
                    return Err(OoxmlError::Package(format!("duplicate {attribute} {id}")));
                }
            }
        }
        Ok(numbering)
    }

    pub(crate) fn reset(&mut self) {
        self.counters.clear();
    }

    pub(crate) fn paragraph(
        &mut self,
        paragraph: Node<'_, '_>,
    ) -> Result<Option<ListStyle>, OoxmlError> {
        let Some(properties) = child(paragraph, W, "pPr") else {
            return Ok(None);
        };
        let mut references = properties
            .children()
            .filter(|n| n.has_tag_name((W, "numPr")));
        let Some(reference) = references.next() else {
            return Ok(None);
        };
        let contextual = |detail| {
            let position = paragraph.document().text_pos_at(paragraph.range().start);
            OoxmlError::Unsupported(format!(
                "numbering at paragraph {}:{}: {detail}",
                position.row, position.col
            ))
        };
        if references.next().is_some()
            || reference
                .children()
                .filter(Node::is_element)
                .any(|n| !n.has_tag_name((W, "ilvl")) && !n.has_tag_name((W, "numId")))
        {
            return Err(contextual("multiple or revised numbering properties"));
        }
        self.resolve(reference).map_err(contextual)
    }

    fn resolve(&mut self, reference: Node<'_, '_>) -> Result<Option<ListStyle>, &'static str> {
        let id = value(reference, "numId")?
            .ok_or("missing numId")?
            .parse::<u32>()
            .map_err(|_| "invalid numId")?;
        if id == 0 {
            return Ok(None);
        }
        let level = value(reference, "ilvl")?
            .unwrap_or("0")
            .parse::<u8>()
            .ok()
            .filter(|&level| level < 9)
            .ok_or("invalid nesting level")?;
        let instance = *self
            .instances
            .get(&id)
            .ok_or("missing numbering instance")?;
        let abstract_id = value(instance, "abstractNumId")?
            .ok_or("missing abstractNumId")?
            .parse::<u32>()
            .map_err(|_| "invalid abstractNumId")?;
        let definition = *self
            .abstracts
            .get(&abstract_id)
            .ok_or("missing numbering definition")?;
        if child(definition, W, "numStyleLink").is_some()
            || definition.attributes().any(|a| {
                a.name() == "restartNumberingAfterBreak" && !matches!(a.value(), "0" | "false")
            })
        {
            return Err("style-linked or section-restarted numbering");
        }
        let base = numbered_level(definition, "lvl", level)?.ok_or("missing numbering level")?;
        let override_level = numbered_level(instance, "lvlOverride", level)?;
        let label_level = override_level
            .and_then(|n| child(n, W, "lvl"))
            .unwrap_or(base);
        let Some(text) = child(label_level, W, "lvlText") else {
            return Err("missing numbering label");
        };
        if child(label_level, W, "lvlPicBulletId").is_some()
            || text
                .attribute((W, "null"))
                .is_some_and(|v| !matches!(v, "0" | "false"))
        {
            return Err("picture or empty numbering label");
        }
        let format = value(label_level, "numFmt")?.unwrap_or("decimal");
        let label = text
            .attribute((W, "val"))
            .ok_or("missing numbering label text")?;
        let restart = value(base, "lvlRestart")?
            .map(str::parse::<u8>)
            .transpose()
            .map_err(|_| "invalid numbering restart level")?
            .unwrap_or(level);
        if restart > level {
            return Err("invalid numbering restart level");
        }
        let counters = self.counters.entry(id).or_default();
        for counter in counters.iter_mut().skip(usize::from(level) + 1) {
            if counter.is_some_and(|c| level < c.restart) {
                *counter = None;
            }
        }
        let label = match format {
            "bullet" if label == "•" => ListLabel::Bullet,
            "decimal" if label == format!("%{}.", level + 1) => {
                let start_override = override_level
                    .map(|n| value(n, "startOverride"))
                    .transpose()?
                    .flatten();
                let start = start_override
                    .or(value(base, "start")?)
                    .unwrap_or("0")
                    .parse::<i32>()
                    .map_err(|_| "invalid numbering start")?;
                let counter = &mut counters[usize::from(level)];
                let ordinal = match counter {
                    Some(last) => last
                        .ordinal
                        .checked_add(1)
                        .ok_or("numbering ordinal overflow")?,
                    None => start,
                };
                *counter = Some(Counter { ordinal, restart });
                ListLabel::Number(ordinal)
            }
            _ => return Err("numbering label or format cannot be represented"),
        };
        Ok(Some(ListStyle {
            level: level + 1,
            label,
        }))
    }
}

fn value<'a>(node: Node<'a, '_>, tag: &str) -> Result<Option<&'a str>, &'static str> {
    let mut children = node.children().filter(|n| n.has_tag_name((W, tag)));
    let value = children
        .next()
        .map(|n| n.attribute((W, "val")).ok_or("missing numbering value"))
        .transpose()?;
    if children.next().is_some() {
        return Err("duplicate numbering property");
    }
    Ok(value)
}

fn numbered_level<'a, 'input>(
    node: Node<'a, 'input>,
    tag: &str,
    level: u8,
) -> Result<Option<Node<'a, 'input>>, &'static str> {
    let mut matching = node.children().filter(|n| {
        n.has_tag_name((W, tag))
            && n.attribute((W, "ilvl")).and_then(|v| v.parse::<u8>().ok()) == Some(level)
    });
    let first = matching.next();
    if matching.next().is_some() {
        return Err("duplicate numbering level");
    }
    Ok(first)
}

impl Numbering {
    pub(crate) fn properties(&mut self, style: &str) -> String {
        let Some(list) = ListStyle::from_style(style) else {
            return String::new();
        };
        self.styles.insert(style.into(), list);
        if list.label == ListLabel::Continuation {
            return String::new();
        }
        self.instances.push(list);
        format!(
            r#"<w:numPr><w:ilvl w:val="{}"/><w:numId w:val="{}"/></w:numPr>"#,
            list.level - 1,
            self.instances.len()
        )
    }

    pub(crate) fn styles(&self) -> String {
        let mut out = String::new();
        for (name, style) in &self.styles {
            let name = escape(name);
            let indent = u32::from(style.level) * 360;
            let _ = write!(
                out,
                r#"<w:style w:type="paragraph" w:styleId="{name}"><w:name w:val="{name}"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:start="{indent}"/></w:pPr></w:style>"#
            );
        }
        out
    }

    pub(crate) fn xml(&self) -> Option<String> {
        if self.instances.is_empty() {
            return None;
        }
        let mut out = format!(r#"<w:numbering xmlns:w="{W}">"#);
        for (id, format) in [(0, "decimal"), (1, "bullet")] {
            let _ = write!(
                out,
                r#"<w:abstractNum w:abstractNumId="{id}"><w:multiLevelType w:val="multilevel"/>"#
            );
            for level in 0..9 {
                let name = if id == 0 {
                    format!("%{}.", level + 1)
                } else {
                    "•".into()
                };
                let indent = (level + 1) * 360;
                let _ = write!(
                    out,
                    r#"<w:lvl w:ilvl="{level}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{name}"/><w:lvlJc w:val="start"/><w:pPr><w:ind w:start="{indent}" w:hanging="240"/></w:pPr></w:lvl>"#
                );
            }
            out.push_str("</w:abstractNum>");
        }
        for (index, list) in self.instances.iter().enumerate() {
            let abstract_id = usize::from(list.label == ListLabel::Bullet);
            let _ = write!(
                out,
                r#"<w:num w:numId="{}"><w:abstractNumId w:val="{abstract_id}"/>"#,
                index + 1
            );
            if let ListLabel::Number(ordinal) = list.label {
                let _ = write!(
                    out,
                    r#"<w:lvlOverride w:ilvl="{}"><w:startOverride w:val="{ordinal}"/></w:lvlOverride>"#,
                    list.level - 1
                );
            }
            out.push_str("</w:num>");
        }
        out.push_str("</w:numbering>");
        Some(out)
    }
}
