use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Seek, Write},
    path::Path,
};

use revayat_core::{NotePlacement, TextRun, has_persian};
use roxmltree::{Document, Node};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::OoxmlError;

pub(crate) const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
pub(crate) const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
pub(crate) const PIC: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
pub(crate) const WP: &str =
    "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
pub(crate) const CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
pub(crate) const PR: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
pub(crate) const MAIN_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
pub(crate) const MAX_PART: u64 = 128 * 1024 * 1024;
const MAX_TOTAL: u64 = 512 * 1024 * 1024;
const MAX_ENTRIES: usize = 16_384;
const MAX_XML: u64 = 32 * 1024 * 1024;

pub fn qname(prefix: &str, tag: &str) -> Result<String, OoxmlError> {
    let ns = match prefix {
        "w" => W,
        "r" => R,
        "a" => A,
        "wp" => WP,
        "ct" => CT,
        "pr" => PR,
        _ => return Err(OoxmlError::Package(format!("unknown namespace {prefix}"))),
    };
    Ok(format!("{{{ns}}}{tag}"))
}

pub(crate) fn safe_part(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 1024
        && !name.contains(['\\', ':', '%', '?', '#'])
        && name.split('/').all(|c| {
            c != "."
                && c != ".."
                && revayat_core::is_safe_filename(c)
                && !c.chars().any(char::is_control)
        })
}

pub struct Package {
    zip: ZipArchive<File>,
    names: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct Relationship {
    pub kind: String,
    pub target: String,
    pub external: bool,
}

impl Package {
    pub fn open(path: &Path) -> Result<Self, OoxmlError> {
        let file = File::open(path)?;
        if file.metadata()?.len() > MAX_TOTAL {
            return Err(OoxmlError::Limit("compressed package size".into()));
        }
        let mut zip = ZipArchive::new(file)?;
        if zip.len() > MAX_ENTRIES {
            return Err(OoxmlError::Limit("package entry count".into()));
        }
        let mut names = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut total = 0_u64;
        for i in 0..zip.len() {
            let entry = zip.by_index(i)?;
            let filename = entry.name()?;
            let name = filename.trim_end_matches('/');
            if !safe_part(name) || entry.is_symlink() || !seen.insert(name.to_ascii_lowercase()) {
                return Err(OoxmlError::Package(format!(
                    "unsafe or duplicate part {name}"
                )));
            }
            let size = entry.size();
            total = total.saturating_add(size);
            let limit = if xml_part(name) { MAX_XML } else { MAX_PART };
            if size > limit
                || total > MAX_TOTAL
                || (size > 1024 * 1024 && size > entry.compressed_size().saturating_mul(200))
            {
                return Err(OoxmlError::Limit(format!("uncompressed part {name}")));
            }
            if !entry.is_dir() {
                names.insert(name.to_owned());
            }
        }
        Ok(Self { zip, names })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }
    pub fn contains(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, OoxmlError> {
        if !self.contains(name) {
            return Err(OoxmlError::Package(format!("missing part {name}")));
        }
        let entry = self.zip.by_name(name)?;
        let size = entry.size();
        let mut bytes = Vec::new();
        entry.take(size + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != size {
            return Err(OoxmlError::Package(format!("size mismatch for {name}")));
        }
        Ok(bytes)
    }

    pub fn xml(&mut self, name: &str) -> Result<String, OoxmlError> {
        let bytes = self.read(name)?;
        if bytes.len() as u64 > MAX_XML {
            return Err(OoxmlError::Limit(format!("XML part {name}")));
        }
        let text = String::from_utf8(bytes).map_err(|e| xml_error(name, e.to_string()))?;
        parse(&text, name)?;
        Ok(text)
    }

    pub fn content_types(&mut self) -> Result<BTreeMap<String, String>, OoxmlError> {
        let part = "[Content_Types].xml";
        let source = self.xml(part)?;
        let doc = parse(&source, part)?;
        let root = doc.root_element();
        if !root.has_tag_name((CT, "Types")) {
            return Err(xml_error(part, "expected Types"));
        }
        let mut defaults = BTreeMap::new();
        let mut overrides = BTreeMap::new();
        for n in root.children().filter(Node::is_element) {
            let kind = required(n, None, "ContentType")?.to_owned();
            let old = if n.has_tag_name((CT, "Default")) {
                defaults.insert(required(n, None, "Extension")?.to_ascii_lowercase(), kind)
            } else if n.has_tag_name((CT, "Override")) {
                let name = required(n, None, "PartName")?
                    .strip_prefix('/')
                    .filter(|p| safe_part(p))
                    .ok_or_else(|| xml_error(part, "invalid override name"))?;
                if !self.contains(name) {
                    return Err(xml_error(part, format!("missing overridden part {name}")));
                }
                overrides.insert(name.to_owned(), kind)
            } else {
                return Err(xml_error(part, "unknown content type declaration"));
            };
            if old.is_some() {
                return Err(xml_error(part, "duplicate content type declaration"));
            }
        }
        for name in self.names() {
            if let Some(kind) = name
                .rsplit_once('.')
                .and_then(|(_, ext)| defaults.get(&ext.to_ascii_lowercase()))
            {
                overrides
                    .entry(name.to_owned())
                    .or_insert_with(|| kind.clone());
            }
        }
        Ok(overrides)
    }

    pub fn relationships(
        &mut self,
        owner: &str,
    ) -> Result<BTreeMap<String, Relationship>, OoxmlError> {
        let name = if owner.is_empty() {
            "_rels/.rels".into()
        } else if let Some((dir, base)) = owner.rsplit_once('/') {
            format!("{dir}/_rels/{base}.rels")
        } else {
            format!("_rels/{owner}.rels")
        };
        if !self.contains(&name) {
            return Ok(BTreeMap::new());
        }
        let xml = self.xml(&name)?;
        let doc = parse(&xml, &name)?;
        let root = doc.root_element();
        if !root.has_tag_name((PR, "Relationships")) {
            return Err(xml_error(&name, "expected Relationships"));
        }
        let mut found = BTreeMap::new();
        for node in root.children().filter(Node::is_element) {
            if !node.has_tag_name((PR, "Relationship")) {
                return Err(xml_error(&name, "unexpected relationship record"));
            }
            let id = required(node, None, "Id")?;
            let kind = required(node, None, "Type")?;
            let target = required(node, None, "Target")?;
            let external = match node.attribute("TargetMode") {
                None | Some("Internal") => false,
                Some("External") => true,
                _ => return Err(xml_error(&name, "invalid relationship mode")),
            };
            let target = if external {
                target.to_owned()
            } else {
                resolve_target(owner, target)?
            };
            if !external && !self.contains(&target) {
                return Err(OoxmlError::Package(format!(
                    "missing relationship target {target}"
                )));
            }
            if found
                .insert(
                    id.to_owned(),
                    Relationship {
                        kind: kind.to_owned(),
                        target,
                        external,
                    },
                )
                .is_some()
            {
                return Err(xml_error(&name, "duplicate relationship ID"));
            }
        }
        Ok(found)
    }

    pub(crate) fn main_part(&mut self) -> Result<String, OoxmlError> {
        let parts = self.relationships("")?;
        let name = related(&parts, "officeDocument")?
            .ok_or_else(|| OoxmlError::Package("missing officeDocument relationship".into()))?;
        if self.content_types()?.get(name).map(String::as_str) != Some(MAIN_TYPE) {
            return Err(OoxmlError::Package("invalid main part content type".into()));
        }
        Ok(name.to_owned())
    }
}

pub(crate) fn related<'a>(
    rels: &'a BTreeMap<String, Relationship>,
    kind: &str,
) -> Result<Option<&'a str>, OoxmlError> {
    let expected = format!("{R}/{kind}");
    let mut parts = rels.values().filter(|r| r.kind == expected);
    let Some(rel) = parts.next() else {
        return Ok(None);
    };
    if rel.external || parts.next().is_some() {
        return Err(OoxmlError::Package(format!("invalid {kind} relationship")));
    }
    Ok(Some(&rel.target))
}

pub(crate) fn xml_part(name: &str) -> bool {
    name.ends_with(".xml") || name.ends_with(".rels")
}

fn resolve_target(owner: &str, target: &str) -> Result<String, OoxmlError> {
    let mut segments: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        owner
            .rsplit_once('/')
            .map_or_else(Vec::new, |(p, _)| p.split('/').collect())
    };
    for part in target.strip_prefix('/').unwrap_or(target).split('/') {
        match part {
            ".." if segments.pop().is_none() => {
                return Err(OoxmlError::Package(format!(
                    "target escapes package: {target}"
                )));
            }
            ".." | "." => {}
            p if safe_part(p) => segments.push(p),
            _ => {
                return Err(OoxmlError::Package(format!(
                    "invalid relationship target {target}"
                )));
            }
        }
    }
    if segments.is_empty() {
        return Err(OoxmlError::Package("empty relationship target".into()));
    }
    Ok(segments.join("/"))
}

pub(crate) fn parse<'a>(text: &'a str, part: &str) -> Result<Document<'a>, OoxmlError> {
    Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 750_000,
            ..Default::default()
        },
    )
    .map_err(|e| xml_error(part, e.to_string()))
}

pub(crate) fn xml_error(part: &str, detail: impl Into<String>) -> OoxmlError {
    OoxmlError::Xml {
        part: part.into(),
        detail: detail.into(),
    }
}

pub(crate) fn child<'a, 'input>(
    n: Node<'a, 'input>,
    ns: &str,
    name: &str,
) -> Option<Node<'a, 'input>> {
    n.children().find(|c| c.has_tag_name((ns, name)))
}

pub(crate) fn required<'a>(
    n: Node<'a, '_>,
    ns: Option<&str>,
    key: &str,
) -> Result<&'a str, OoxmlError> {
    let value = ns.map_or_else(|| n.attribute(key), |ns| n.attribute((ns, key)));
    value
        .filter(|s| !s.is_empty())
        .ok_or_else(|| OoxmlError::Package(format!("missing {key} on {}", n.tag_name().name())))
}

pub fn text_of(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter_map(|n| {
            if n.has_tag_name((W, "t")) {
                n.text()
            } else if n.has_tag_name((W, "tab")) {
                Some("\t")
            } else if n.has_tag_name((W, "br")) || n.has_tag_name((W, "cr")) {
                Some("\n")
            } else {
                None
            }
        })
        .collect()
}

#[derive(Default)]
pub(crate) struct RunStyles<'a, 'input> {
    styles: BTreeMap<&'a str, Node<'a, 'input>>,
    default_paragraph: Option<&'a str>,
    default_character: Option<&'a str>,
    defaults: Option<Node<'a, 'input>>,
}

impl<'a, 'input> RunStyles<'a, 'input> {
    pub(crate) fn xml(
        package: &mut Package,
        rels: &BTreeMap<String, Relationship>,
    ) -> Result<Option<String>, OoxmlError> {
        related(rels, "styles")?
            .map(|part| package.xml(part))
            .transpose()
    }

    pub(crate) fn new(root: Option<Node<'a, 'input>>) -> Result<Self, OoxmlError> {
        let mut result = Self::default();
        let Some(root) = root else {
            return Ok(result);
        };
        if !root.has_tag_name((W, "styles")) {
            return Err(OoxmlError::Package("expected Word styles root".into()));
        }
        result.defaults = child(root, W, "docDefaults")
            .and_then(|n| child(n, W, "rPrDefault"))
            .and_then(|n| child(n, W, "rPr"));
        for style in root.children().filter(|n| n.has_tag_name((W, "style"))) {
            let default = match style.attribute((W, "type")) {
                Some("paragraph") => &mut result.default_paragraph,
                Some("character") => &mut result.default_character,
                _ => continue,
            };
            let Some(id) = style.attribute((W, "styleId")) else {
                continue;
            };
            if result.styles.insert(id, style).is_some() {
                return Err(OoxmlError::Package(format!("duplicate Word style {id}")));
            }
            if matches!(style.attribute((W, "default")), Some("1" | "true" | "on"))
                && default.replace(id).is_some()
            {
                return Err(OoxmlError::Package("duplicate Word default style".into()));
            }
        }
        for (&id, &style) in &result.styles {
            result.chain(Some(id), style.attribute((W, "type")).unwrap_or_default())?;
        }
        Ok(result)
    }

    fn chain(&self, id: Option<&str>, kind: &str) -> Result<Vec<Node<'a, 'input>>, OoxmlError> {
        let mut chain = Vec::new();
        let mut current = id.and_then(|name| self.styles.get(name)).copied();
        while let Some(style) = current {
            if style.attribute((W, "type")) != Some(kind) {
                break;
            }
            if chain.contains(&style) {
                return Err(OoxmlError::Package(format!(
                    "cyclic Word style chain at {}",
                    style.attribute((W, "styleId")).unwrap_or_default()
                )));
            }
            if chain.len() == 64 {
                return Err(OoxmlError::Limit("Word style chain depth".into()));
            }
            chain.push(style);
            current = value(style, "basedOn")
                .and_then(|name| self.styles.get(name))
                .copied();
        }
        Ok(chain)
    }

    pub(crate) fn for_run(&self, run: Node<'_, '_>) -> Result<RunAppearance, OoxmlError> {
        let mut result = RunAppearance::default();
        if let Some(defaults) = self.defaults {
            result.apply(defaults, false);
        }
        let paragraph_style = run
            .ancestors()
            .find(|n| n.has_tag_name((W, "p")))
            .and_then(|n| child(n, W, "pPr"))
            .and_then(|n| value(n, "pStyle"));
        let direct = child(run, W, "rPr");
        let character_style = direct.and_then(|n| value(n, "rStyle"));
        for (kind, style, default) in [
            ("paragraph", paragraph_style, self.default_paragraph),
            ("character", character_style, self.default_character),
        ] {
            let selected = style
                .filter(|name| {
                    self.styles
                        .get(name)
                        .is_some_and(|n| n.attribute((W, "type")) == Some(kind))
                })
                .or(default);
            for style in self.chain(selected, kind)?.into_iter().rev() {
                if let Some(props) = child(style, W, "rPr") {
                    result.apply(props, true);
                }
                result.verbatim |= style.attribute((W, "styleId")) == Some("RevayatVerbatim");
            }
        }
        if let Some(direct) = direct {
            result.apply(direct, false);
            result.lang = value(direct, "lang").map(str::to_owned);
        }
        result.verbatim |= character_style == Some("RevayatVerbatim");
        Ok(result)
    }
}

fn value<'a>(parent: Node<'a, '_>, tag: &str) -> Option<&'a str> {
    child(parent, W, tag)?.attribute((W, "val"))
}

#[derive(Default)]
pub(crate) struct RunAppearance {
    bold: Option<bool>,
    bold_complex: Option<bool>,
    italic: Option<bool>,
    italic_complex: Option<bool>,
    strike: Option<bool>,
    double_strike: Option<bool>,
    rtl: Option<bool>,
    complex: Option<bool>,
    underline: bool,
    superscript: bool,
    subscript: bool,
    verbatim: bool,
    lang: Option<String>,
}

impl RunAppearance {
    fn apply(&mut self, props: Node<'_, '_>, in_style: bool) {
        for (flag, tag, toggle) in [
            (&mut self.bold, "b", true),
            (&mut self.bold_complex, "bCs", true),
            (&mut self.italic, "i", true),
            (&mut self.italic_complex, "iCs", true),
            (&mut self.strike, "strike", true),
            (&mut self.double_strike, "dstrike", false),
            (&mut self.rtl, "rtl", false),
            (&mut self.complex, "cs", false),
        ] {
            if let Some(node) = child(props, W, tag) {
                let on = crate::reader::on(node);
                if in_style && toggle {
                    if on {
                        *flag = Some(!flag.unwrap_or(false));
                    }
                } else {
                    *flag = Some(on);
                }
            }
        }
        if let Some(node) = child(props, W, "u") {
            self.underline = node.attribute((W, "val")) != Some("none");
        }
        if let Some(align) = value(props, "vertAlign") {
            self.superscript = align == "superscript";
            self.subscript = align == "subscript";
        }
    }

    fn forces_complex(&self) -> bool {
        self.rtl == Some(true) || self.complex == Some(true)
    }

    pub(crate) fn template(&self, complex: bool) -> TextRun {
        let complex = complex || self.forces_complex();
        let bold = if complex {
            self.bold_complex
        } else {
            self.bold
        };
        let italic = if complex {
            self.italic_complex
        } else {
            self.italic
        };
        TextRun {
            bold: bold.unwrap_or(false),
            italic: italic.unwrap_or(false),
            underline: self.underline,
            strikethrough: self.strike == Some(true) || self.double_strike == Some(true),
            superscript: self.superscript,
            subscript: self.subscript,
            verbatim: self.verbatim,
            lang: self.lang.clone(),
            ..TextRun::default()
        }
    }

    pub(crate) fn text_runs(&self, text: &str) -> Vec<TextRun> {
        let regular = self.template(false);
        let complex = self.template(true);
        if regular == complex {
            return vec![TextRun {
                text: text.into(),
                ..regular
            }];
        }
        let script = |ch: char| {
            ch.is_alphabetic().then(|| {
                has_persian(ch.encode_utf8(&mut [0; 4])) || ('\u{0590}'..='\u{05ff}').contains(&ch)
            })
        };
        let format = |is_complex: bool| if is_complex { &complex } else { &regular };
        let mut active = text.chars().find_map(script).unwrap_or(false);
        let mut begin = 0;
        let mut result = Vec::new();
        for (offset, ch) in text.char_indices() {
            if let Some(next) = script(ch)
                && next != active
            {
                result.push(TextRun {
                    text: text[begin..offset].into(),
                    ..format(active).clone()
                });
                begin = offset;
                active = next;
            }
        }
        result.push(TextRun {
            text: text[begin..].into(),
            ..format(active).clone()
        });
        result
    }
}

pub fn footnote_references<'a>(node: Node<'a, '_>) -> Vec<&'a str> {
    node.descendants()
        .filter(|n| n.has_tag_name((W, "footnoteReference")))
        .filter_map(|n| n.attribute((W, "id")))
        .collect()
}

pub(crate) const NOTE_PLACEMENTS: [NotePlacement; 2] =
    [NotePlacement::Footnote, NotePlacement::Endnote];

pub(crate) fn note_tag(placement: NotePlacement) -> &'static str {
    match placement {
        NotePlacement::Footnote => "footnote",
        NotePlacement::Endnote => "endnote",
    }
}

pub(crate) fn note_placement(node: Node<'_, '_>) -> Option<NotePlacement> {
    if node.has_tag_name((W, "footnoteReference")) {
        Some(NotePlacement::Footnote)
    } else if node.has_tag_name((W, "endnoteReference")) {
        Some(NotePlacement::Endnote)
    } else {
        None
    }
}

pub fn footnote_bodies<'a>(
    node: Node<'a, '_>,
) -> Result<BTreeMap<&'a str, Node<'a, 'a>>, OoxmlError> {
    note_bodies(node, "footnote")
}

pub(crate) fn note_bodies<'a>(
    node: Node<'a, '_>,
    kind: &str,
) -> Result<BTreeMap<&'a str, Node<'a, 'a>>, OoxmlError> {
    let mut notes = BTreeMap::new();
    for n in node.children().filter(|n| {
        n.has_tag_name((W, kind)) && n.attribute((W, "type")).is_none_or(|t| t == "normal")
    }) {
        let id = required(n, Some(W), "id")?;
        if id.parse::<i64>().is_err() {
            return Err(OoxmlError::Package(format!("invalid {kind} ID")));
        }
        if notes.insert(id, n).is_some() {
            return Err(OoxmlError::Package(format!("duplicate note {id}")));
        }
    }
    Ok(notes)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawingExtent<'a> {
    pub id: &'a str,
    pub width_emu: u64,
    pub height_emu: u64,
}

pub fn drawing_extents<'a>(node: Node<'a, '_>) -> Result<Vec<DrawingExtent<'a>>, OoxmlError> {
    Ok(drawing_nodes(node)?
        .into_iter()
        .map(|(_, extent)| extent)
        .collect())
}

pub(crate) fn drawing_nodes<'a, 'input>(
    node: Node<'a, 'input>,
) -> Result<Vec<(Node<'a, 'input>, DrawingExtent<'a>)>, OoxmlError> {
    node.descendants()
        .filter(|n| n.has_tag_name((WP, "inline")) || n.has_tag_name((WP, "anchor")))
        .map(|n| {
            let extent = child(n, WP, "extent")
                .ok_or_else(|| OoxmlError::Package("missing drawing extent".into()))?;
            let mut blips = n.descendants().filter(|b| b.has_tag_name((A, "blip")));
            let blip = blips
                .next()
                .ok_or_else(|| OoxmlError::Unsupported("non-image drawing".into()))?;
            if blips.next().is_some()
                || n.descendants()
                    .filter(|picture| picture.has_tag_name((PIC, "pic")))
                    .nth(1)
                    .is_some()
            {
                return Err(OoxmlError::Unsupported(
                    "drawing with multiple embedded pictures or image references".into(),
                ));
            }
            for shape in n.descendants() {
                if shape.has_tag_name((A, "srcRect"))
                    && ["l", "t", "r", "b"].into_iter().any(|side| {
                        shape.attribute(side).is_some_and(|value| {
                            value.strip_suffix('%').unwrap_or(value).parse::<i32>() != Ok(0)
                        })
                    })
                {
                    return Err(OoxmlError::Unsupported("cropped image drawing".into()));
                }
                if shape.has_tag_name((A, "xfrm"))
                    && (shape
                        .attribute("rot")
                        .is_some_and(|v| v.parse::<i32>() != Ok(0))
                        || ["flipH", "flipV"].into_iter().any(|axis| {
                            shape
                                .attribute(axis)
                                .is_some_and(|v| !matches!(v, "0" | "false"))
                        }))
                {
                    return Err(OoxmlError::Unsupported(
                        "image drawing rotation or flip transform".into(),
                    ));
                }
            }
            let measure = |key| {
                required(extent, None, key)?
                    .parse::<u64>()
                    .ok()
                    .filter(|v| *v > 0)
                    .ok_or_else(|| OoxmlError::Package(format!("invalid drawing {key}")))
            };
            Ok((
                n,
                DrawingExtent {
                    id: required(blip, Some(R), "embed")?,
                    width_emu: measure("cx")?,
                    height_emu: measure("cy")?,
                },
            ))
        })
        .collect()
}

pub(crate) fn escape(text: &str) -> std::borrow::Cow<'_, str> {
    quick_xml::escape::escape(text)
}

pub(crate) fn write_part<Wtr: Write + Seek>(
    zip: &mut ZipWriter<Wtr>,
    name: &str,
    bytes: impl AsRef<[u8]>,
) -> Result<(), OoxmlError> {
    let bytes = bytes.as_ref();
    let limit = if xml_part(name) { MAX_XML } else { MAX_PART };
    if !safe_part(name) || bytes.len() as u64 > limit {
        return Err(OoxmlError::Limit(format!("output part {name}")));
    }
    zip.start_file(
        name,
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
    )?;
    zip.write_all(bytes)?;
    Ok(())
}
