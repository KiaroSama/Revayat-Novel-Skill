use crate::{
    OoxmlError,
    fonts::{PERSIAN_FONT, validate_fonts},
    illustration::IllustrationProfile,
    lists::NativeNumbering,
    media::MediaMetadataCache,
    opc::{self, Package, R, Relationship, RunStyles, W, child, related, required, text_of},
    profile::{FONT_PROFILE_PART, FontProfile, licensed_family},
    reader::{body, on},
    render::bookmark,
};
use revayat_core::{
    Block, BookDocument, NotePlacement, Report, Severity, TextRun, check_bidi_isolation,
    has_persian, isolate_persian_line,
};
use roxmltree::Node;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

mod compare;
use compare::{RunComparison, compare_table_rows, compare_text_blocks, compare_title};

pub fn check_docx(path: &Path, book: Option<&BookDocument>) -> Result<Report, OoxmlError> {
    check_docx_with_profile(path, book, None)
}

pub fn check_docx_with_profile(
    path: &Path,
    book: Option<&BookDocument>,
    profile: Option<&FontProfile>,
) -> Result<Report, OoxmlError> {
    check_docx_with_profiles(path, book, profile, None)
}

pub fn check_docx_with_profiles(
    path: &Path,
    book: Option<&BookDocument>,
    profile: Option<&FontProfile>,
    illustrations: Option<&IllustrationProfile>,
) -> Result<Report, OoxmlError> {
    if let Some(book) = book {
        book.validate()?;
    }
    if let Some(profile) = profile {
        profile.validate(
            book.ok_or_else(|| OoxmlError::Unsupported("font profile QA requires Book IR".into()))?,
        )?;
    }
    if let Some(illustrations) = illustrations {
        illustrations.validate_revision(book.ok_or_else(|| {
            OoxmlError::Unsupported("illustration profile QA requires Book IR".into())
        })?)?;
    }
    let mut package = Package::open(path)?;
    let main = package.main_part()?;
    let types = package.content_types()?;
    for part in package
        .names()
        .filter(|n| opc::xml_part(n))
        .map(str::to_owned)
        .collect::<Vec<_>>()
    {
        package.xml(&part)?;
        if part != "[Content_Types].xml" && !types.contains_key(&part) {
            return Err(OoxmlError::Package(format!("undeclared XML part {part}")));
        }
        if let Some(owner) = rel_owner(&part) {
            package.relationships(&owner)?;
        }
    }
    let xml = package.xml(&main)?;
    let doc = opc::parse(&xml, &main)?;
    let body = body(doc.root_element())?;
    let rels = package.relationships(&main)?;
    let numbering_xml = if book.is_some() {
        NativeNumbering::xml(&mut package, &rels)?
    } else {
        None
    };
    let numbering = numbering_xml
        .as_deref()
        .map(|xml| opc::parse(xml, "numbering part"))
        .transpose()?;
    let mut lists = NativeNumbering::new(numbering.as_ref().map(|doc| doc.root_element()))?;
    let styles_part = related(&rels, "styles")?;
    let styles_xml = styles_part.map(|part| package.xml(part)).transpose()?;
    let styles_doc = styles_xml
        .as_deref()
        .zip(styles_part)
        .map(|(xml, part)| opc::parse(xml, part))
        .transpose()?;
    let styles_root = styles_doc.as_ref().map(|doc| doc.root_element());
    let styles = RunStyles::new(styles_root)?;
    let mut report = Report::default();
    match (profile, package.contains(FONT_PROFILE_PART)) {
        (None, true) => problem(
            &mut report,
            "font-profile-required",
            &main,
            "check this edition against the independently approved font profile",
        ),
        (Some(profile), stamped) => {
            let related = rels.values().any(|rel| {
                !rel.external
                    && rel.target == FONT_PROFILE_PART
                    && rel.kind == format!("{R}/customXml")
            });
            if !stamped || !related || package.xml(FONT_PROFILE_PART)? != profile.stamp() {
                problem(
                    &mut report,
                    "font-profile-stamp",
                    &main,
                    "DOCX profile identity differs from the approved font profile",
                );
            }
        }
        (None, false) => {}
    }
    crate::illustration::check_package(&mut package, &rels, &main, illustrations, &mut report)?;
    let mut seen_images = Vec::new();
    let mut media_cache = MediaMetadataCache::default();
    verify_layout(body, &mut report, &main, profile.is_some());
    check_styles(
        &mut package,
        &rels,
        styles_part.zip(styles_root),
        profile.is_some(),
        &mut report,
    )?;
    let bookmarks: BTreeSet<&str> = body
        .descendants()
        .filter(|n| n.has_tag_name((W, "bookmarkStart")))
        .filter_map(|n| n.attribute((W, "name")))
        .collect();
    verify_links(body, &rels, &bookmarks, &mut report);
    inspect_media(
        &mut media_cache,
        &mut package,
        &rels,
        &types,
        body,
        &mut seen_images,
    )?;
    let refs = body
        .descendants()
        .filter_map(|node| Some((opc::note_placement(node)?, node.attribute((W, "id"))?)));
    let mut defined = BTreeSet::new();
    for placement in opc::NOTE_PLACEMENTS {
        let tag = opc::note_tag(placement);
        let name = format!("{tag}s");
        let Some(part) = related(&rels, &name)? else {
            continue;
        };
        let notes = package.xml(part)?;
        let doc = opc::parse(&notes, part)?;
        let root = doc.root_element();
        if !root.has_tag_name((W, name.as_str())) {
            return Err(OoxmlError::Package(format!("expected {name} root")));
        }
        let bodies = opc::note_bodies(root, tag)?;
        defined.extend(bodies.keys().map(|s| (placement, (*s).to_owned())));
        let note_rels = package.relationships(part)?;
        let mut ordered: Vec<_> = bodies.iter().collect();
        ordered.sort_by_key(|(id, _)| id.parse::<i64>().ok());
        for (_, &n) in ordered {
            verify_layout(n, &mut report, part, profile.is_some());
            verify_links(n, &note_rels, &bookmarks, &mut report);
            inspect_media(
                &mut media_cache,
                &mut package,
                &note_rels,
                &types,
                n,
                &mut seen_images,
            )?;
            if n.descendants()
                .any(|child| opc::note_placement(child).is_some())
            {
                problem(
                    &mut report,
                    "nested-footnote",
                    part,
                    "note contains another note reference",
                );
            }
        }
        if let Some(book) = book {
            for (index, note) in book
                .footnotes
                .iter()
                .enumerate()
                .filter(|(_, note)| note.placement == placement)
            {
                if let Some(node) = bodies.get((index + 1).to_string().as_str()) {
                    compare_text_blocks(
                        *node,
                        note.blocks.iter(),
                        &mut report,
                        &note.id,
                        &mut lists,
                        RunComparison {
                            styles: &styles,
                            rels: &note_rels,
                            profile,
                        },
                    );
                    compare_table_rows(*node, note.blocks.iter(), &mut report, &note.id)?;
                }
            }
        }
    }
    let mut seen_refs = BTreeSet::new();
    for (placement, id) in refs {
        if !defined.contains(&(placement, id.to_owned())) {
            problem(
                &mut report,
                "missing-footnote",
                id,
                "reference has no note body",
            );
        }
        if !seen_refs.insert((placement, id)) {
            problem(
                &mut report,
                "duplicate-footnote-reference",
                id,
                "note was referenced more than once",
            );
        }
    }
    if body
        .descendants()
        .any(|n| opc::note_placement(n).is_some() && required(n, Some(W), "id").is_err())
    {
        problem(
            &mut report,
            "invalid-footnote-id",
            &main,
            "note reference has no ID",
        );
    }
    for (placement, id) in &defined {
        if !seen_refs.contains(&(*placement, id.as_str())) {
            problem(
                &mut report,
                "orphan-footnote",
                id,
                "note body has no reference",
            );
        }
    }
    for kind in ["header", "footer"] {
        for rel in rels
            .values()
            .filter(|r| r.kind == format!("{R}/{kind}") && !r.external)
        {
            let xml = package.xml(&rel.target)?;
            let doc = opc::parse(&xml, &rel.target)?;
            verify_layout(doc.root_element(), &mut report, &rel.target, false);
            verify_links(
                doc.root_element(),
                &package.relationships(&rel.target)?,
                &bookmarks,
                &mut report,
            );
        }
    }
    if let Some(book) = book {
        let mut tocs = body
            .children()
            .filter(|&node| paragraph_style(node) == Some("RevayatTOC"));
        if let Some(toc) = tocs.next() {
            let contents = crate::writer::navigation::contents(book)?;
            if contents.has_navigation_only_titles {
                let expected = contents.entries.iter().map(|(anchor, title)| {
                    (
                        Some(anchor.as_str()),
                        crate::writer::navigation::title_key(title),
                    )
                });
                let actual = toc
                    .descendants()
                    .filter(|node| node.has_tag_name((W, "hyperlink")))
                    .map(|node| {
                        (
                            node.attribute((W, "anchor")),
                            crate::writer::navigation::title_key(&text_of(node)),
                        )
                    });
                if tocs.next().is_some()
                    || actual.ne(expected)
                    || toc
                        .descendants()
                        .any(|node| node.has_tag_name((W, "fldChar")))
                {
                    problem(
                        &mut report,
                        "publication-navigation",
                        &main,
                        "table of contents differs from the authored navigation and visible headings",
                    );
                }
            }
        }
        compare_text_blocks(
            body,
            book.chapters.iter().flat_map(|chapter| &chapter.blocks),
            &mut report,
            &main,
            &mut lists,
            RunComparison {
                styles: &styles,
                rels: &rels,
                profile,
            },
        );
        compare_table_rows(
            body,
            book.chapters.iter().flat_map(|chapter| &chapter.blocks),
            &mut report,
            &main,
        )?;
        let titles: Vec<_> = body
            .children()
            .filter(|&node| paragraph_style(node) == Some("RevayatBookTitle"))
            .collect();
        for &node in &titles {
            compare_title(
                node,
                &book.title,
                RunComparison {
                    styles: &styles,
                    rels: &rels,
                    profile,
                },
                &mut report,
            )?;
        }
        let title = (!book.title.trim().is_empty()).then(|| {
            rendered_text(&[TextRun {
                text: book.title.clone(),
                ..Default::default()
            }])
        });
        if titles.into_iter().map(text_of).ne(title) {
            problem(
                &mut report,
                "publication-text",
                &main,
                "published title differs from Book IR",
            );
        }
        if crate::settings::read_mirror_margins(&mut package, &rels)? != book.mirror_margins
            || !crate::sections::verify(&mut package, &rels, body, book)?
        {
            problem(
                &mut report,
                "page-geometry",
                &main,
                "published geometry differs from Book IR",
            );
        }
        if book.footnotes.len() != defined.len() {
            problem(
                &mut report,
                "footnote-count",
                &main,
                "published note count differs from Book IR",
            );
        }
        compare_note_anchors(book, body, &mut report);
        compare_media(book, illustrations, &seen_images, &mut report);
    }
    report.count("footnotes", defined.len());
    report.count(
        "endnotes",
        defined
            .iter()
            .filter(|(p, _)| *p == NotePlacement::Endnote)
            .count(),
    );
    report.count("images", seen_images.len());
    Ok(report)
}

fn check_styles(
    pkg: &mut Package,
    rels: &BTreeMap<String, Relationship>,
    styles: Option<(&str, Node<'_, '_>)>,
    profiled: bool,
    report: &mut Report,
) -> Result<(), OoxmlError> {
    if let Some(font) = related(rels, "fontTable")? {
        if let Err(e) = validate_fonts(pkg, font, profiled) {
            problem(report, "font-embedding", font, e.to_string());
        }
    } else {
        problem(
            report,
            "font-embedding",
            "fontTable",
            "missing font table relationship",
        );
    }
    if let Some((styles, root)) = styles {
        let fonts = child(root, W, "docDefaults")
            .and_then(|n| child(n, W, "rPrDefault"))
            .and_then(|n| child(n, W, "rPr"))
            .and_then(|n| child(n, W, "rFonts"));
        if !fonts.is_some_and(|f| {
            ["ascii", "hAnsi", "cs"]
                .into_iter()
                .all(|a| f.attribute((W, a)) == Some(PERSIAN_FONT))
        }) {
            problem(
                report,
                "font-default",
                styles,
                "default Persian face is not Vazirmatn",
            );
        }
    } else {
        problem(
            report,
            "font-default",
            "styles",
            "missing styles relationship",
        );
    }
    Ok(())
}

fn rel_owner(part: &str) -> Option<String> {
    let suffix = part.strip_suffix(".rels")?;
    if let Some(base) = suffix.strip_prefix("_rels/") {
        return Some(base.to_owned());
    }
    let (path, base) = suffix.rsplit_once("/_rels/")?;
    Some(format!("{path}/{base}"))
}

fn verify_layout(root: Node<'_, '_>, report: &mut Report, part: &str, profiled: bool) {
    for n in root.descendants().filter(Node::is_element) {
        if n.has_tag_name((W, "tc"))
            && !n
                .children()
                .rfind(Node::is_element)
                .is_some_and(|last| last.has_tag_name((W, "p")))
        {
            problem(
                report,
                "table-cell-terminal-paragraph",
                part,
                "table cell must end in a paragraph",
            );
        }
        if n.has_tag_name((W, "t"))
            && n.text()
                .is_some_and(|text| text.contains(['\r', '\n', '\t']))
        {
            problem(
                report,
                "raw-run-control",
                part,
                "Word text contains a raw line break or tab",
            );
        }
        if n.has_tag_name((W, "p")) {
            let text = text_of(n);
            if has_persian(&text) {
                let properties = child(n, W, "pPr");
                if !properties.and_then(|n| child(n, W, "bidi")).is_some_and(on) {
                    problem(report, "no-rtl", part, "Persian paragraph lacks bidi");
                }
                let alignment = properties
                    .and_then(|n| child(n, W, "jc"))
                    .and_then(|n| n.attribute((W, "val")));
                if alignment != Some("start") && !(profiled && alignment == Some("center")) {
                    problem(
                        report,
                        "rtl-alignment",
                        part,
                        "Persian paragraph needs logical start alignment",
                    );
                }
            }
            for finding in check_bidi_isolation(&text) {
                problem(report, &finding.code, part, finding.detail);
            }
        }
        if n.has_tag_name((W, "r")) && has_persian(&text_of(n)) {
            let props = child(n, W, "rPr");
            if !props.and_then(|p| child(p, W, "rtl")).is_some_and(on) {
                problem(report, "no-rtl-run", part, "Persian run lacks rtl");
            }
            let family = props
                .and_then(|p| child(p, W, "rFonts"))
                .and_then(|f| f.attribute((W, "cs")));
            if family != Some(PERSIAN_FONT) && !(profiled && family.is_some_and(licensed_family)) {
                problem(
                    report,
                    "font-run",
                    part,
                    "Persian run lacks Vazirmatn complex-script font",
                );
            }
        }
        if n.has_tag_name((W, "sectPr")) && !child(n, W, "bidi").is_some_and(on) {
            problem(report, "no-section-rtl", part, "section lacks bidi");
        }
        if n.has_tag_name((W, "tbl"))
            && !child(n, W, "tblPr")
                .and_then(|p| child(p, W, "bidiVisual"))
                .is_some_and(on)
        {
            problem(report, "no-table-rtl", part, "table lacks bidiVisual");
        }
    }
}

fn paragraph_style<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.has_tag_name((W, "p"))
        .then(|| child(node, W, "pPr"))
        .flatten()
        .and_then(|properties| child(properties, W, "pStyle"))
        .and_then(|style| style.attribute((W, "val")))
}

pub(crate) fn rendered_text(runs: &[TextRun]) -> String {
    let mut text = String::new();
    for run in runs {
        text.push_str(&run.text.replace("\r\n", "\n").replace('\r', "\n"));
    }
    text.split('\n')
        .map(isolate_persian_line)
        .collect::<Vec<_>>()
        .join("\n")
}

fn verify_links(
    root: Node<'_, '_>,
    rels: &BTreeMap<String, Relationship>,
    anchors: &BTreeSet<&str>,
    report: &mut Report,
) {
    for n in root
        .descendants()
        .filter(|n| n.has_tag_name((W, "hyperlink")))
    {
        if let Some(anchor) = n.attribute((W, "anchor")) {
            if !anchors.contains(anchor) {
                problem(
                    report,
                    "missing-bookmark",
                    anchor,
                    "internal link is unresolved",
                );
            }
        } else if !n
            .attribute((R, "id"))
            .and_then(|id| rels.get(id))
            .is_some_and(|r| {
                r.external
                    && r.kind == format!("{R}/hyperlink")
                    && crate::render::safe_hyperlink(&r.target)
            })
        {
            problem(
                report,
                "invalid-hyperlink",
                "link",
                "external hyperlink relationship is unresolved",
            );
        }
    }
}

struct ImageSignature {
    anchor: Option<String>,
    digest: String,
    pixels: [u32; 2],
    geometry: [u64; 2],
    description: Option<String>,
    inline_geometry: bool,
}
fn inspect_media(
    cache: &mut MediaMetadataCache,
    pkg: &mut Package,
    rels: &BTreeMap<String, Relationship>,
    types: &BTreeMap<String, String>,
    root: Node<'_, '_>,
    out: &mut Vec<ImageSignature>,
) -> Result<(), OoxmlError> {
    for m in cache.resolve(pkg, rels, types, root)? {
        out.push(ImageSignature {
            anchor: m.anchor,
            digest: m.sha256,
            pixels: [m.width_px, m.height_px],
            geometry: [m.width_emu, m.height_emu],
            description: m.description,
            inline_geometry: m.inline_geometry,
        });
    }
    Ok(())
}
fn compare_media(
    book: &BookDocument,
    illustrations: Option<&IllustrationProfile>,
    seen: &[ImageSignature],
    report: &mut Report,
) {
    fn collect(
        blocks: &[Block],
        assets: &BTreeMap<&str, &revayat_core::AssetRecord>,
        illustrations: Option<&IllustrationProfile>,
        out: &mut Vec<ImageSignature>,
    ) {
        for block in blocks {
            match block {
                Block::Image {
                    id,
                    asset_id,
                    width_emu,
                    height_emu,
                    ..
                } => {
                    if let Some(asset) = assets.get(asset_id.as_str()) {
                        let illustration =
                            illustrations.and_then(|profile| profile.entries.get(id));
                        out.push(ImageSignature {
                            anchor: Some(bookmark(id)),
                            digest: illustration
                                .map_or(&asset.sha256, |entry| &entry.sha256)
                                .clone(),
                            pixels: [asset.width_px, asset.height_px],
                            geometry: [*width_emu, *height_emu],
                            description: illustration.map(|entry| entry.description.clone()),
                            inline_geometry: illustration.is_some(),
                        });
                    }
                }
                Block::Table { rows, .. } => {
                    for cell in rows.iter().flat_map(|r| &r.cells) {
                        collect(&cell.blocks, assets, illustrations, out);
                    }
                }
                _ => {}
            }
        }
    }
    let assets = book.assets.iter().map(|a| (a.id.as_str(), a)).collect();
    let mut expected = Vec::new();
    for chapter in &book.chapters {
        collect(&chapter.blocks, &assets, illustrations, &mut expected);
    }
    for placement in opc::NOTE_PLACEMENTS {
        for note in book
            .footnotes
            .iter()
            .filter(|note| note.placement == placement)
        {
            collect(&note.blocks, &assets, illustrations, &mut expected);
        }
    }
    if seen.len() != expected.len()
        || seen.iter().zip(expected).any(|(actual, expected)| {
            actual.anchor != expected.anchor
                || actual.digest != expected.digest
                || actual.pixels != expected.pixels
                || actual.geometry != expected.geometry
                || (expected.inline_geometry
                    && (!actual.inline_geometry || actual.description != expected.description))
        })
    {
        problem(
            report,
            "image-integrity",
            "media",
            "image placement, order, bytes, dimensions, or geometry differ from Book IR",
        );
    }
}

fn compare_note_anchors(book: &BookDocument, body: Node<'_, '_>, report: &mut Report) {
    fn count(text: &str) -> usize {
        text.chars()
            .filter(|ch| !matches!(ch, '\u{200f}' | '\u{2067}' | '\u{2069}'))
            .count()
    }
    fn collect(
        blocks: &[Block],
        notes: &BTreeMap<&str, (NotePlacement, String)>,
        out: &mut Vec<(NotePlacement, String, String, usize)>,
    ) {
        for block in blocks {
            if let Block::Table { rows, .. } = block {
                for cell in rows.iter().flat_map(|row| &row.cells) {
                    collect(&cell.blocks, notes, out);
                }
            }
            let mut offset = 0;
            for run in block.runs() {
                let text = run.text.replace("\r\n", "\n").replace('\r', "\n");
                if let Some((placement, id)) =
                    run.footnote_ref.as_deref().and_then(|id| notes.get(id))
                {
                    out.push((
                        *placement,
                        id.clone(),
                        bookmark(block.id()),
                        offset + count(text.split('\n').next().unwrap_or_default()),
                    ));
                }
                offset += count(&text);
            }
        }
    }
    let notes = book
        .footnotes
        .iter()
        .enumerate()
        .map(|(index, note)| (note.id.as_str(), (note.placement, (index + 1).to_string())))
        .collect();
    let mut expected = Vec::new();
    for chapter in &book.chapters {
        collect(&chapter.blocks, &notes, &mut expected);
    }
    let mut actual = Vec::new();
    for paragraph in body
        .descendants()
        .filter(|node| node.has_tag_name((W, "p")))
    {
        let anchor = child(paragraph, W, "bookmarkStart")
            .or_else(|| {
                (paragraph_style(paragraph) == Some("Caption"))
                    .then(|| paragraph.prev_sibling_element())
                    .flatten()
                    .and_then(|image| child(image, W, "bookmarkStart"))
            })
            .and_then(|marker| marker.attribute((W, "name")))
            .unwrap_or_default();
        let mut offset = 0;
        for n in paragraph.descendants().filter(Node::is_element) {
            match n.tag_name().name() {
                "t" if n.has_tag_name((W, "t")) => offset += count(n.text().unwrap_or_default()),
                "br" | "tab" | "cr" if n.tag_name().namespace() == Some(W) => offset += 1,
                _ => {
                    if let Some(placement) = opc::note_placement(n) {
                        actual.push((
                            placement,
                            n.attribute((W, "id")).unwrap_or_default().to_owned(),
                            anchor.into(),
                            offset,
                        ));
                    }
                }
            }
        }
    }
    if expected != actual {
        problem(
            report,
            "wrong-footnote-anchor",
            "document",
            "published note references differ in order, block, or inline position from Book IR",
        );
    }
}

fn problem(r: &mut Report, code: &str, unit: &str, detail: impl AsRef<str>) {
    r.add(Severity::Error, code, unit, detail);
}
