//! Preserve the document-wide facing-page margin setting without importing unrelated settings.
use crate::{
    OoxmlError,
    opc::{self, Package, Relationship, W},
};
use std::collections::BTreeMap;

pub(crate) fn read_mirror_margins(
    package: &mut Package,
    rels: &BTreeMap<String, Relationship>,
) -> Result<bool, OoxmlError> {
    let Some(part) = opc::related(rels, "settings")? else {
        return Ok(false);
    };
    let xml = package.xml(part)?;
    parse_mirror_margins(&xml, part)
}

fn parse_mirror_margins(xml: &str, part: &str) -> Result<bool, OoxmlError> {
    let doc = opc::parse(xml, part)?;
    let root = doc.root_element();
    if !root.has_tag_name((W, "settings")) {
        return Err(OoxmlError::Package("expected Word settings root".into()));
    }
    let mut nodes = root
        .children()
        .filter(|node| node.has_tag_name((W, "mirrorMargins")));
    let Some(node) = nodes.next() else {
        return Ok(false);
    };
    if nodes.next().is_some()
        || node
            .attributes()
            .any(|a| a.namespace() != Some(W) || a.name() != "val")
        || node.children().any(|child| {
            child.is_element() || (child.is_text() && !child.text().unwrap_or("").trim().is_empty())
        })
    {
        return Err(OoxmlError::Unsupported(
            "ambiguous or invalid Word mirrorMargins setting".into(),
        ));
    }
    match node.attribute((W, "val")) {
        None | Some("1" | "true" | "on") => Ok(true),
        Some("0" | "false" | "off") => Ok(false),
        _ => Err(OoxmlError::Unsupported(
            "invalid Word mirrorMargins value".into(),
        )),
    }
}

pub(crate) fn xml(mirror_margins: bool, embed_fonts: bool) -> Option<String> {
    if !mirror_margins && !embed_fonts {
        return None;
    }
    // The settings schema places embedTrueTypeFonts before mirrorMargins.
    let fonts = if embed_fonts {
        "<w:embedTrueTypeFonts/>"
    } else {
        ""
    };
    let mirror = if mirror_margins {
        "<w:mirrorMargins/>"
    } else {
        ""
    };
    Some(format!(
        r#"<w:settings xmlns:w="{W}">{fonts}{mirror}</w:settings>"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirror_margin_settings_parse_only_the_exact_word_element() -> Result<(), OoxmlError> {
        let parse = |inner: &str| {
            parse_mirror_margins(
                &format!(r#"<w:settings xmlns:w="{W}" xmlns:f="urn:foreign">{inner}</w:settings>"#),
                "settings",
            )
        };
        for item in ["", r#"<f:mirrorMargins/>"#, "<w:embedTrueTypeFonts/>"] {
            assert!(!parse(item)?, "{item}");
        }
        for item in [
            "<w:mirrorMargins/>",
            r#"<w:mirrorMargins w:val="on"/>"#,
            r#"<w:mirrorMargins w:val="true"/>"#,
            r#"<w:mirrorMargins w:val="1"/>"#,
        ] {
            assert!(parse(item)?, "{item}");
        }
        for value in ["off", "false", "0"] {
            assert!(!parse(&format!(r#"<w:mirrorMargins w:val="{value}"/>"#))?);
        }
        for item in [
            r#"<w:mirrorMargins w:val="maybe"/>"#,
            r#"<w:mirrorMargins val="true"/>"#,
            r#"<w:mirrorMargins w:val="true" f:val="false"/>"#,
            "<w:mirrorMargins/><w:mirrorMargins/>",
            "<w:mirrorMargins><w:other/></w:mirrorMargins>",
            "<w:mirrorMargins>text</w:mirrorMargins>",
        ] {
            assert!(parse(item).is_err(), "{item}");
        }
        assert!(parse_mirror_margins("<settings/>", "invalid").is_err());
        Ok(())
    }

    #[test]
    fn settings_emission_keeps_font_embedding_and_mirror_order() {
        assert!(xml(false, false).is_none());
        assert_eq!(
            xml(false, true).as_deref(),
            Some(
                format!(r#"<w:settings xmlns:w="{W}"><w:embedTrueTypeFonts/></w:settings>"#)
                    .as_str()
            )
        );
        assert_eq!(
            xml(true, false).as_deref(),
            Some(format!(r#"<w:settings xmlns:w="{W}"><w:mirrorMargins/></w:settings>"#).as_str())
        );
        assert_eq!(
            xml(true, true).as_deref(),
            Some(
                format!(
                    r#"<w:settings xmlns:w="{W}"><w:embedTrueTypeFonts/><w:mirrorMargins/></w:settings>"#
                )
                .as_str()
            )
        );
    }
}
