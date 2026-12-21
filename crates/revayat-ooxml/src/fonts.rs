use crate::{
    OoxmlError,
    opc::{PR, Package, R, W, child, escape, parse, required},
};

pub const PERSIAN_FONT: &str = "Vazirmatn";
pub(crate) const TTF_CONTENT_TYPE: &str = "application/x-font-ttf";
pub(crate) const ODTTF_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.obfuscatedFont";
const FONT_TYPE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/font";
const FONTS: [(&str, &str, &[u8]); 4] = [
    (
        "Regular",
        "embedRegular",
        include_bytes!(
            "../../../skills/revayat-novel/assets/fonts/vazirmatn/Vazirmatn-Regular.ttf"
        ),
    ),
    (
        "Bold",
        "embedBold",
        include_bytes!("../../../skills/revayat-novel/assets/fonts/vazirmatn/Vazirmatn-Bold.ttf"),
    ),
    (
        "Medium",
        "embedRegular",
        include_bytes!("../../../skills/revayat-novel/assets/fonts/vazirmatn/Vazirmatn-Medium.ttf"),
    ),
    (
        "Light",
        "embedRegular",
        include_bytes!("../../../skills/revayat-novel/assets/fonts/vazirmatn/Vazirmatn-Light.ttf"),
    ),
];
pub(crate) const FONT_RUN: &str = r#"<w:rFonts w:ascii="Vazirmatn" w:hAnsi="Vazirmatn" w:cs="Vazirmatn" w:eastAsia="Vazirmatn"/>"#;

pub(crate) fn font_parts(profiled: bool) -> Vec<(String, Vec<u8>)> {
    let mut parts = Vec::new();
    let mut table = format!(
        r#"<w:fonts xmlns:w="{W}" xmlns:r="{R}"><w:font w:name="{PERSIAN_FONT}"><w:family w:val="swiss"/>"#
    );
    let mut rels = format!(r#"<Relationships xmlns="{PR}">"#);
    for (index, (variant, tag, bytes)) in FONTS.iter().enumerate() {
        let id = index + 1;
        let (file, font_key, content) = if profiled {
            let (key, encoded) = word_embedded_font(id, bytes);
            (
                format!("font{id}.odttf"),
                format!(r#" w:fontKey="{key}""#),
                encoded,
            )
        } else {
            (
                format!("Vazirmatn-{variant}.ttf"),
                String::new(),
                bytes.to_vec(),
            )
        };
        if index >= 2 {
            table.push_str(&format!(
                r#"</w:font><w:font w:name="{PERSIAN_FONT} {variant}"><w:family w:val="swiss"/>"#
            ));
        }
        table.push_str(&format!(r#"<w:{tag} r:id="rId{id}"{font_key}/>"#));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{id}" Type="{FONT_TYPE}" Target="fonts/{file}"/>"#
        ));
        parts.push((format!("word/fonts/{file}"), content));
    }
    table.push_str("</w:font></w:fonts>");
    rels.push_str("</Relationships>");
    parts.push(("word/fontTable.xml".into(), table.into_bytes()));
    parts.push(("word/_rels/fontTable.xml.rels".into(), rels.into_bytes()));
    parts
}

pub(crate) fn validate_fonts(
    pkg: &mut Package,
    part: &str,
    profiled: bool,
) -> Result<(), OoxmlError> {
    let types = pkg.content_types()?;
    let rels = pkg.relationships(part)?;
    let xml = pkg.xml(part)?;
    let doc = parse(&xml, part)?;
    for (i, (style, tag, expected)) in FONTS.iter().enumerate() {
        let family = if i < 2 {
            PERSIAN_FONT.to_owned()
        } else {
            format!("{PERSIAN_FONT} {style}")
        };
        let font = doc.root_element().children().find(|n| {
            n.has_tag_name((W, "font")) && n.attribute((W, "name")) == Some(family.as_str())
        });
        let embed = font.and_then(|n| child(n, W, tag)).ok_or_else(|| {
            OoxmlError::Package(format!(
                "missing {} {style} font embedding",
                escape(&family)
            ))
        })?;
        let id = required(embed, Some(R), "id")?;
        let rel = rels
            .get(id)
            .filter(|r| !r.external && r.kind == FONT_TYPE)
            .ok_or_else(|| OoxmlError::Package(format!("missing font relationship {id}")))?;
        let kind = types.get(&rel.target).map(String::as_str);
        let bytes = pkg.read(&rel.target)?;
        let valid = if profiled {
            let (key, encoded) = word_embedded_font(i + 1, expected);
            kind == Some(ODTTF_CONTENT_TYPE)
                && embed.attribute((W, "fontKey")) == Some(key.as_str())
                && bytes == encoded
        } else {
            kind == Some(TTF_CONTENT_TYPE) && bytes == *expected
        };
        if !valid {
            return Err(OoxmlError::Package(format!(
                "font bytes or content type differ for {style}"
            )));
        }
    }
    Ok(())
}

fn word_embedded_font(id: usize, licensed: &[u8]) -> (String, Vec<u8>) {
    // ECMA-376 font embedding uses the GUID bytes in reverse order in both 16-byte lanes.
    let key = [
        0x66, 0x05, 0xD7, 0xAE, 0x1A, 0x70, 0x4F, 0x37, 0xB2, 0x12, 0x72, 0xDF, 0x10, 0x55, 0x47,
        id as u8,
    ];
    let mut bytes = licensed.to_vec();
    for (byte, mask) in bytes.iter_mut().take(32).zip(key.into_iter().rev().cycle()) {
        *byte ^= mask;
    }
    (
        format!("{{6605D7AE-1A70-4F37-B212-72DF105547{id:02X}}}"),
        bytes,
    )
}
