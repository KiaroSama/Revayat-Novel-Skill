use crate::{
    OoxmlError,
    fonts::{PERSIAN_FONT, validate_fonts},
    media::resolve_drawing,
    opc::{self, Package, R, Relationship, W, child, related, required, text_of},
    reader::{body, measure, on},
    render::bookmark,
    table::row_offsets,
};
use revayat_core::{
    Block, BookDocument, NotePlacement, Report, Severity, TableRow, TextRun, check_bidi_isolation,
    has_persian, isolate_persian_line,
};
use roxmltree::Node;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub fn check_docx(path: &Path, book: Option<&BookDocument>) -> Result<Report, OoxmlError> {
    if let Some(book) = book {
        book.validate()?;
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
    let mut report = Report::default();
    let mut seen_images = Vec::new();
    verify_layout(body, &mut report, &main);
    check_styles(&mut package, &rels, &mut report)?;
    let bookmarks: BTreeSet<&str> = body
        .descendants()
        .filter(|n| n.has_tag_name((W, "bookmarkStart")))
        .filter_map(|n| n.attribute((W, "name")))
        .collect();
    verify_links(body, &rels, &bookmarks, &mut report);
    inspect_media(&mut package, &rels, &types, body, &mut seen_images)?;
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
            verify_layout(n, &mut report, part);
            verify_links(n, &note_rels, &bookmarks, &mut report);
            inspect_media(&mut package, &note_rels, &types, n, &mut seen_images)?;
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
                    compare_text_blocks(*node, note.blocks.iter(), &mut report, &note.id);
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
            verify_layout(doc.root_element(), &mut report, &rel.target);
            verify_links(
                doc.root_element(),
                &package.relationships(&rel.target)?,
                &bookmarks,
                &mut report,
            );
        }
    }
    if let Some(book) = book {
        compare_text_blocks(
            body,
            book.chapters.iter().flat_map(|chapter| &chapter.blocks),
            &mut report,
            &main,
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
            .map(text_of)
            .collect();
        let title = (!book.title.trim().is_empty()).then(|| {
            rendered_text(&[TextRun {
                text: book.title.clone(),
                ..Default::default()
            }])
        });
        if titles.iter().ne(title.iter()) {
            problem(
                &mut report,
                "publication-text",
                &main,
                "published title differs from Book IR",
            );
        }
        if !crate::sections::verify(&mut package, &rels, body, book)? {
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
        compare_media(book, &seen_images, &mut report);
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
    report: &mut Report,
) -> Result<(), OoxmlError> {
    if let Some(font) = related(rels, "fontTable")? {
        if let Err(e) = validate_fonts(pkg, font) {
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
    if let Some(styles) = related(rels, "styles")? {
        let xml = pkg.xml(styles)?;
        let doc = opc::parse(&xml, styles)?;
        let fonts = child(doc.root_element(), W, "docDefaults")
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

fn verify_layout(root: Node<'_, '_>, report: &mut Report, part: &str) {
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
                if properties
                    .and_then(|n| child(n, W, "jc"))
                    .and_then(|n| n.attribute((W, "val")))
                    != Some("start")
                {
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
            if props
                .and_then(|p| child(p, W, "rFonts"))
                .and_then(|f| f.attribute((W, "cs")))
                != Some(PERSIAN_FONT)
            {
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

fn compare_text_blocks<'a>(
    root: Node<'_, '_>,
    blocks: impl Iterator<Item = &'a Block>,
    report: &mut Report,
    part: &str,
) {
    #[derive(PartialEq, Eq)]
    struct PublishedParagraph {
        anchor: String,
        text: String,
        style: Option<String>,
        caption: Option<String>,
    }
    fn expected_block(block: &Block, expected: &mut Vec<PublishedParagraph>) {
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
                    expected_block(block, expected);
                }
                return;
            }
        };
        expected.push(PublishedParagraph {
            anchor: bookmark(block.id()),
            text,
            style,
            caption,
        });
    }
    let mut expected = Vec::new();
    for block in blocks {
        expected_block(block, &mut expected);
    }
    for p in root
        .descendants()
        .filter(|node| node.has_tag_name((W, "p")))
    {
        if child(p, W, "bookmarkStart").is_some() || text_of(p).is_empty() {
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
        if !generated_caption && !matches!(style, Some("RevayatTOC" | "RevayatBookTitle")) {
            problem(
                report,
                "publication-text",
                part,
                "unexpected text outside a published block",
            );
        }
    }
    let actual: Vec<_> = root
        .descendants()
        .filter(|n| n.has_tag_name((W, "p")))
        .filter_map(|p| {
            let name = child(p, W, "bookmarkStart")?.attribute((W, "name"))?;
            let caption = p
                .next_sibling_element()
                .filter(|&node| {
                    paragraph_style(node) == Some("Caption")
                        && child(node, W, "bookmarkStart").is_none()
                })
                .map(text_of);
            if paragraph_style(p) == Some("RevayatSectionPage")
                && crate::sections::section_node(p).is_some()
                && text_of(p).is_empty()
            {
                return Some(PublishedParagraph {
                    anchor: name.to_owned(),
                    text: "\n".into(),
                    style: None,
                    caption: None,
                });
            }
            Some(PublishedParagraph {
                anchor: name.to_owned(),
                text: text_of(p),
                style: paragraph_style(p).map(str::to_owned),
                caption,
            })
        })
        .collect();
    if let Some((expected, actual)) = expected
        .iter()
        .zip(&actual)
        .find(|(expected, actual)| expected != actual)
    {
        let detail = if expected.anchor == actual.anchor {
            "published text, controls, or paragraph style differ from Book IR"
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
}

fn compare_table_rows<'a>(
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
        let rows: Vec<_> = actual
            .children()
            .filter(|n| n.has_tag_name((W, "tr")))
            .collect();
        changed |= expected.len() != rows.len();
        for (expected, actual) in expected.iter().zip(rows) {
            let offsets = row_offsets(actual)?;
            let header = child(actual, W, "trPr")
                .and_then(|p| child(p, W, "tblHeader"))
                .is_some_and(on);
            let spans = actual
                .children()
                .filter(|n| n.has_tag_name((W, "tc")))
                .filter_map(|cell| {
                    let properties = child(cell, W, "tcPr");
                    if properties
                        .and_then(|p| child(p, W, "vMerge"))
                        .is_some_and(|merge| merge.attribute((W, "val")) != Some("restart"))
                    {
                        return None;
                    }
                    Some(
                        properties
                            .and_then(|p| child(p, W, "gridSpan"))
                            .map_or(Ok(1), |span| measure(span, "val")),
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            changed |= offsets != (expected.grid_before, expected.grid_after)
                || header != expected.header
                || spans.into_iter().ne(expected
                    .cells
                    .iter()
                    .map(|cell| cell.grid_span.unwrap_or(1)));
        }
    }
    if changed {
        problem(
            report,
            "table-structure",
            part,
            "published table rows, offsets, or spans differ from Book IR",
        );
    }
    Ok(())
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

type ImageSignature = (Option<String>, String, u32, u32, u64, u64);
fn inspect_media(
    pkg: &mut Package,
    rels: &BTreeMap<String, Relationship>,
    types: &BTreeMap<String, String>,
    root: Node<'_, '_>,
    out: &mut Vec<ImageSignature>,
) -> Result<(), OoxmlError> {
    for m in resolve_drawing(pkg, rels, types, root)? {
        out.push((
            m.anchor,
            m.sha256,
            m.width_px,
            m.height_px,
            m.width_emu,
            m.height_emu,
        ));
    }
    Ok(())
}
fn compare_media(book: &BookDocument, seen: &[ImageSignature], report: &mut Report) {
    fn collect(
        blocks: &[Block],
        assets: &BTreeMap<&str, &revayat_core::AssetRecord>,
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
                        out.push((
                            Some(bookmark(id)),
                            asset.sha256.clone(),
                            asset.width_px,
                            asset.height_px,
                            *width_emu,
                            *height_emu,
                        ));
                    }
                }
                Block::Table { rows, .. } => {
                    for cell in rows.iter().flat_map(|r| &r.cells) {
                        collect(&cell.blocks, assets, out);
                    }
                }
                _ => {}
            }
        }
    }
    let assets = book.assets.iter().map(|a| (a.id.as_str(), a)).collect();
    let mut expected = Vec::new();
    for chapter in &book.chapters {
        collect(&chapter.blocks, &assets, &mut expected);
    }
    for placement in opc::NOTE_PLACEMENTS {
        for note in book
            .footnotes
            .iter()
            .filter(|note| note.placement == placement)
        {
            collect(&note.blocks, &assets, &mut expected);
        }
    }
    if seen != expected {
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
