use std::{collections::BTreeMap, fmt::Write as _};

use revayat_core::{ListLabel, ListStyle};

use crate::opc::{W, escape};

#[derive(Default)]
pub(crate) struct Numbering {
    styles: BTreeMap<String, ListStyle>,
    instances: Vec<ListStyle>,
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
