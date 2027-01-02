use crate::{
    OoxmlError,
    fonts::{self, FONT_RUN},
    illustration::{ILLUSTRATION_PROFILE_PART, IllustrationProfile},
    media::image_info,
    opc::{self, A, CT, MAIN_TYPE, MAX_PART, PR, R, W, WP, escape},
    profile::{FONT_PROFILE_PART, FontProfile, FontRole},
    render::{Relationships, Renderer, paragraph},
};
use revayat_core::{Block, BookDocument, TextRun, sha256_bytes};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};
use zip::ZipWriter;

#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub assets_dir: PathBuf,
    pub toc: bool,
    pub page_numbers: bool,
    pub header: Option<String>,
    pub footer: Option<String>,
}
impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            assets_dir: "assets".into(),
            toc: true,
            page_numbers: true,
            header: None,
            footer: None,
        }
    }
}

impl BuildOptions {
    /// Check a destination before writing any output and immediately before publication.
    pub fn build_checked(
        &self,
        book: &BookDocument,
        out_path: &Path,
        check_destination: impl Fn(&Path) -> Result<(), OoxmlError>,
    ) -> Result<BuildReport, OoxmlError> {
        self.build_with_profile(book, out_path, None, check_destination)
    }

    pub fn build_with_profile(
        &self,
        book: &BookDocument,
        out_path: &Path,
        profile: Option<&FontProfile>,
        check_destination: impl Fn(&Path) -> Result<(), OoxmlError>,
    ) -> Result<BuildReport, OoxmlError> {
        self.build_with_profiles(book, out_path, profile, None, check_destination)
    }

    pub fn build_with_profiles(
        &self,
        book: &BookDocument,
        out_path: &Path,
        profile: Option<&FontProfile>,
        illustrations: Option<&IllustrationProfile>,
        check_destination: impl Fn(&Path) -> Result<(), OoxmlError>,
    ) -> Result<BuildReport, OoxmlError> {
        build_docx_checked(
            book,
            out_path,
            self,
            profile,
            illustrations,
            check_destination,
        )
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BuildReport {
    pub path: PathBuf,
    pub sha256: String,
    pub images: usize,
    pub footnotes: usize,
}

const CORE: &str = "http://schemas.openxmlformats.org/package/2006/metadata/core-properties";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const WORD: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";

pub fn build_docx(
    book: &BookDocument,
    out_path: &Path,
    options: &BuildOptions,
) -> Result<BuildReport, OoxmlError> {
    build_docx_checked(book, out_path, options, None, None, |_| Ok(()))
}

fn build_docx_checked(
    book: &BookDocument,
    out_path: &Path,
    options: &BuildOptions,
    profile: Option<&FontProfile>,
    illustrations: Option<&IllustrationProfile>,
    check_destination: impl Fn(&Path) -> Result<(), OoxmlError>,
) -> Result<BuildReport, OoxmlError> {
    book.validate()?;
    if let Some(profile) = profile {
        profile.validate(book)?;
    }
    if let Some(illustrations) = illustrations {
        illustrations.validate_revision(book)?;
    }
    check_destination(out_path)?;
    if let Some(first) = book.sections.first() {
        for (lane, requested, authored) in [
            ("header", &options.header, &first.furniture.header),
            ("footer", &options.footer, &first.furniture.footer),
        ] {
            if requested.is_some() && requested != authored {
                return Err(OoxmlError::Unsupported(format!(
                    "{lane} option conflicts with the first authored section"
                )));
            }
        }
    }
    let parent = out_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    let mut zip = ZipWriter::new(tmp.as_file_mut());
    let mut types = BTreeMap::new();
    let mut targets = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut total = 0;
    for asset in &book.assets {
        if !revayat_core::is_safe_filename(&asset.rel_path) {
            return Err(OoxmlError::Image("unsafe asset path".into()));
        }
        let path = options.assets_dir.join(&asset.rel_path);
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file() || meta.len() > MAX_PART {
            return Err(OoxmlError::Image(format!(
                "invalid input asset {}",
                asset.id
            )));
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(MAX_PART + 1)
            .read_to_end(&mut bytes)?;
        total += bytes.len() as u64;
        if total > 400 * 1024 * 1024 {
            return Err(OoxmlError::Limit("output assets".into()));
        }
        let (mime, _, width, height) = image_info(&bytes)?;
        if sha256_bytes(&bytes) != asset.sha256
            || (mime, width, height) != (asset.media_type.as_str(), asset.width_px, asset.height_px)
        {
            return Err(OoxmlError::Image(format!(
                "asset {} differs from Book IR",
                asset.id
            )));
        }
        let name = format!("word/media/{}", asset.rel_path);
        if !seen.insert(name.to_ascii_lowercase()) {
            return Err(OoxmlError::Image(format!(
                "duplicate asset name {}",
                asset.rel_path
            )));
        }
        opc::write_part(&mut zip, &name, &bytes)?;
        types.insert(name, mime.to_owned());
        targets.insert(asset.id.as_str(), format!("media/{}", asset.rel_path));
    }
    let note_ids = BTreeMap::from_iter(
        book.footnotes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), (i + 1, n.placement))),
    );
    let mut writer = Renderer::new(&targets, &note_ids, profile, illustrations);
    for chapter in &book.chapters {
        writer.set_anchors(&chapter.blocks);
    }
    let mut main = Relationships::default();
    main.add("styles", "styles.xml", false);
    main.add("fontTable", "fontTable.xml", false);
    if let Some(profile) = profile {
        main.add("customXml", "../customXml/revayat-font-profile.xml", false);
        opc::write_part(&mut zip, FONT_PROFILE_PART, profile.stamp())?;
        types.insert(FONT_PROFILE_PART.into(), "application/xml".into());
    }
    if let Some(settings) = crate::settings::xml(book.mirror_margins, profile.is_some()) {
        main.add("settings", "settings.xml", false);
        xml_part(
            &mut zip,
            &mut types,
            "word/settings.xml",
            "settings",
            settings,
        )?;
    }
    if let Some(illustrations) = illustrations {
        let mut packaged = BTreeSet::new();
        for image in illustrations.entries.values() {
            if !packaged.insert(&image.target) {
                continue;
            }
            let part = format!("word/{}", image.target);
            total += image.bytes.len() as u64;
            if total > 400 * 1024 * 1024 || !seen.insert(part.to_ascii_lowercase()) {
                return Err(OoxmlError::Image(
                    "localized asset exceeds package limits or collides with source media".into(),
                ));
            }
            opc::write_part(&mut zip, &part, &image.bytes)?;
            types.insert(part, "image/png".into());
        }
        main.add(
            "customXml",
            "../customXml/revayat-illustration-profile.xml",
            false,
        );
        opc::write_part(&mut zip, ILLUSTRATION_PROFILE_PART, illustrations.stamp())?;
        types.insert(ILLUSTRATION_PROFILE_PART.into(), "application/xml".into());
    }
    let mut sections = crate::sections::plan(book);
    let section_count = sections.len();
    if book.sections.is_empty()
        && let Some(first) = sections.first_mut()
    {
        first.furniture.header.clone_from(&options.header);
        first.furniture.footer.clone_from(&options.footer);
        first.furniture.footer_page = options.page_numbers;
    }
    let mut body = String::new();
    if !book.title.trim().is_empty() {
        let run = TextRun {
            text: book.title.clone(),
            ..TextRun::default()
        };
        let role = profile.map(|_| FontRole::Title);
        body.push_str(&writer.aligned(
            &writer.runs_with_role(&[run], &mut main, role)?,
            Some("RevayatBookTitle"),
            "",
            role,
        ));
    }
    if options.toc {
        body.push_str(&toc(book, &writer, &mut main)?);
    }
    let mut blocks = book.chapters.iter().flat_map(|ch| &ch.blocks).enumerate();
    let mut from = 0;
    for (index, section) in sections.iter().enumerate() {
        let refs = crate::furniture::write(
            &mut zip,
            &mut types,
            &mut main,
            &writer,
            index + 1,
            &section.furniture,
        )?;
        let properties = crate::sections::xml(section, &refs);
        let mut last_start = body.len();
        for (number, block) in blocks.by_ref().take(section.end - from) {
            last_start = body.len();
            // Only a page-starting section can replace an explicit page break.
            // The section kind belongs to the following section, not this one.
            if index + 1 < section_count
                && number + 1 == section.end
                && matches!(block, Block::PageBreak { .. })
                && matches!(
                    sections[index + 1].kind,
                    revayat_core::SectionKind::NextPage
                        | revayat_core::SectionKind::EvenPage
                        | revayat_core::SectionKind::OddPage
                )
            {
                body.push_str(&paragraph(
                    &writer.bookmarked(block.id(), ""),
                    Some("RevayatSectionPage"),
                ));
            } else {
                writer.blocks(&mut body, std::slice::from_ref(block), &mut main)?;
            }
        }
        if index + 1 == section_count {
            body.push_str(&properties);
        } else {
            crate::sections::boundary(&mut body, last_start, &properties);
        }
        from = section.end;
    }
    for placement in opc::NOTE_PLACEMENTS {
        let selected: Vec<_> = book
            .footnotes
            .iter()
            .enumerate()
            .filter(|(_, note)| note.placement == placement)
            .collect();
        if selected.is_empty() {
            continue;
        }
        let tag = opc::note_tag(placement);
        let plural = format!("{tag}s");
        let name = format!("{plural}.xml");
        main.add(&plural, &name, false);
        let mut notes = Relationships::default();
        let mut text = format!("<w:{plural} {}>", namespaces());
        let _ = write!(
            text,
            r#"<w:{tag} w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:{tag}><w:{tag} w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{tag}>"#
        );
        for (i, note) in selected {
            let _ = write!(
                text,
                r#"<w:{tag} w:id="{}"><w:p><w:pPr><w:bidi/><w:jc w:val="start"/></w:pPr><w:r><w:rPr>{FONT_RUN}<w:rtl/></w:rPr><w:{tag}Ref/></w:r></w:p>"#,
                i + 1
            );
            writer.blocks(&mut text, &note.blocks, &mut notes)?;
            let _ = write!(text, "</w:{tag}>");
        }
        let _ = write!(text, "</w:{plural}>");
        xml_part(&mut zip, &mut types, &format!("word/{name}"), &plural, text)?;
        if !notes.is_empty() {
            opc::write_part(&mut zip, &format!("word/_rels/{name}.rels"), notes.xml())?;
        }
    }
    if let Some(numbering) = writer.numbering.xml() {
        main.add("numbering", "numbering.xml", false);
        xml_part(
            &mut zip,
            &mut types,
            "word/numbering.xml",
            "numbering",
            numbering,
        )?;
    }
    let document = format!(
        "<w:document {}><w:body>{body}</w:body></w:document>",
        namespaces()
    );
    opc::parse(&document, "word/document.xml")?;
    xml_part(
        &mut zip,
        &mut types,
        "word/document.xml",
        "document.main",
        document,
    )?;
    xml_part(
        &mut zip,
        &mut types,
        "word/styles.xml",
        "styles",
        styles(&writer.numbering.styles()),
    )?;
    for (name, bytes) in fonts::font_parts(profile.is_some()) {
        if name.ends_with(".ttf") {
            types.insert(name.clone(), fonts::TTF_CONTENT_TYPE.to_owned());
        } else if name.ends_with(".odttf") {
            types.insert(name.clone(), fonts::ODTTF_CONTENT_TYPE.to_owned());
        }
        if name == "word/fontTable.xml" {
            types.insert(name.clone(), format!("{WORD}.fontTable+xml"));
        }
        opc::write_part(&mut zip, &name, bytes)?;
    }
    let core = format!(
        r#"<cp:coreProperties xmlns:cp="{CORE}" xmlns:dc="{DC}"><dc:title>{}</dc:title><dc:language>{}</dc:language></cp:coreProperties>"#,
        escape(&book.title),
        escape(&book.language)
    );
    opc::parse(&core, "docProps/core.xml")?;
    opc::write_part(&mut zip, "docProps/core.xml", core)?;
    types.insert(
        "docProps/core.xml".into(),
        "application/vnd.openxmlformats-package.core-properties+xml".into(),
    );
    opc::write_part(&mut zip, "word/_rels/document.xml.rels", main.xml())?;
    opc::write_part(
        &mut zip,
        "_rels/.rels",
        format!(
            r#"<Relationships xmlns="{PR}"><Relationship Id="rId1" Type="{R}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="{PR}/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
        ),
    )?;
    let mut manifest = format!(
        r#"<Types xmlns="{CT}"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#
    );
    for (name, mime) in types {
        manifest.push_str(&format!(
            r#"<Override PartName="/{}" ContentType="{}"/>"#,
            escape(&name),
            escape(&mime)
        ));
    }
    manifest.push_str("</Types>");
    opc::write_part(&mut zip, "[Content_Types].xml", manifest)?;
    zip.finish()?;
    tmp.as_file().sync_all()?;
    let sha256 = revayat_core::sha256_file(tmp.path())?;
    check_destination(out_path)?;
    tmp.persist(out_path)?;
    Ok(BuildReport {
        path: out_path.to_owned(),
        sha256,
        images: book.assets.len(),
        footnotes: book.footnotes.len(),
    })
}

pub(crate) fn xml_part<T: std::io::Write + std::io::Seek>(
    zip: &mut ZipWriter<T>,
    types: &mut BTreeMap<String, String>,
    name: &str,
    kind: &str,
    body: String,
) -> Result<(), OoxmlError> {
    let mime = if kind == "document.main" {
        MAIN_TYPE.to_owned()
    } else {
        format!("{WORD}.{kind}+xml")
    };
    types.insert(name.to_owned(), mime);
    opc::parse(&body, name)?;
    opc::write_part(zip, name, body)
}

fn namespaces() -> String {
    format!(
        r#"xmlns:w="{W}" xmlns:r="{R}" xmlns:wp="{WP}" xmlns:a="{A}" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture""#
    )
}

fn styles(numbered: &str) -> String {
    let mut out = format!(
        r#"<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr>{FONT_RUN}<w:sz w:val="23"/><w:szCs w:val="23"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:bidi/><w:jc w:val="start"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#
    );
    for i in 1..=9 {
        let _ = write!(
            out,
            r#"<w:style w:type="paragraph" w:styleId="Heading{i}"><w:name w:val="heading {i}"/><w:basedOn w:val="Normal"/><w:pPr><w:keepNext/><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:b/><w:bCs/></w:rPr></w:style>"#,
            i - 1
        );
    }
    out.push_str(r#"<w:style w:type="paragraph" w:styleId="RevayatBookTitle"><w:name w:val="Book Title"/><w:basedOn w:val="Normal"/><w:rPr><w:b/><w:bCs/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr></w:style><w:style w:type="character" w:styleId="RevayatVerbatim"><w:name w:val="Verbatim"/></w:style>"#);
    out.push_str(r#"<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:pPr><w:ind w:start="360"/></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Caption"><w:name w:val="Caption"/><w:basedOn w:val="Normal"/><w:rPr><w:sz w:val="20"/><w:szCs w:val="20"/></w:rPr></w:style>"#);
    out.push_str(numbered);
    out.push_str("</w:styles>");
    out
}

pub(crate) fn furniture(
    writer: &Renderer<'_>,
    tag: &str,
    text: &str,
    page: bool,
) -> Result<String, OoxmlError> {
    let run = TextRun {
        text: text.into(),
        ..TextRun::default()
    };
    let mut payload = writer.runs(&[run], &mut Relationships::default())?;
    if page {
        payload.push_str(r#"<w:fldSimple w:instr=" PAGE "><w:r><w:rPr><w:rtl/></w:rPr><w:t>1</w:t></w:r></w:fldSimple>"#);
    }
    Ok(format!(
        "<w:{tag} {}>{}</w:{tag}>",
        namespaces(),
        paragraph(&payload, None)
    ))
}

pub(crate) mod navigation;

fn toc(
    book: &BookDocument,
    writer: &Renderer<'_>,
    main: &mut Relationships,
) -> Result<String, OoxmlError> {
    let contents = navigation::contents(book)?;
    let mut content = String::new();
    if !contents.has_navigation_only_titles {
        content.push_str(r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> TOC \o "1-3" \h \z \u </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#);
    }
    for (anchor, text) in contents.entries {
        let run = TextRun {
            text,
            ..TextRun::default()
        };
        let _ = write!(
            content,
            r#"<w:hyperlink w:anchor="{anchor}">{}</w:hyperlink><w:r><w:br/></w:r>"#,
            writer.runs(&[run], main)?
        );
    }
    if !contents.has_navigation_only_titles {
        content.push_str(r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#);
    }
    Ok(paragraph(&content, Some("RevayatTOC")))
}
