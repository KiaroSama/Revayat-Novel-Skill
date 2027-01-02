use std::{collections::BTreeMap, fs, io::Write, path::Path};

use revayat_core::{
    AssetRecord, Block, BookDocument, Chapter, DocumentSection, Footnote, FootnoteOrigin,
    NotePlacement, SourceFormat, TextRun, sha256_file,
};
use roxmltree::Node;

use crate::{
    OoxmlError,
    lists::NativeNumbering,
    media::{Media, resolve_drawing},
    opc::{self, Package, R, Relationship, RunStyles, W, child, related, required, text_of},
    render::safe_hyperlink,
};

pub fn read_docx(path: &Path, assets_dir: &Path) -> Result<BookDocument, OoxmlError> {
    let mut package = Package::open(path)?;
    let main = package.main_part()?;
    let xml = package.xml(&main)?;
    let doc = opc::parse(&xml, &main)?;
    let body = body(doc.root_element())?;
    let rels = package.relationships(&main)?;
    let types = package.content_types()?;
    let (title, lang) = metadata(&mut package, path)?;
    let numbering_xml = NativeNumbering::xml(&mut package, &rels)?;
    let numbering = numbering_xml
        .as_deref()
        .map(|xml| opc::parse(xml, "numbering part"))
        .transpose()?;
    let styles_xml = RunStyles::xml(&mut package, &rels)?;
    let styles = styles_xml
        .as_deref()
        .map(|xml| opc::parse(xml, "styles part"))
        .transpose()?;
    let mut book = BookDocument::new(SourceFormat::Docx, sha256_file(path)?, title, lang);
    book.mirror_margins = crate::settings::read_mirror_margins(&mut package, &rels)?;
    let mut anchors = BTreeMap::new();
    for n in body
        .descendants()
        .filter(|n| n.has_tag_name((W, "bookmarkStart")))
    {
        if let Ok(name) = required(n, Some(W), "name") {
            if name == "_GoBack" {
                continue;
            }
            let para = n
                .ancestors()
                .find(|a| a.has_tag_name((W, "p")))
                .ok_or_else(|| OoxmlError::Unsupported("bookmark outside paragraph".into()))?;
            if anchors.insert(name.to_owned(), block_id(para, 0)).is_some() {
                return Err(OoxmlError::Package(format!("duplicate bookmark {name}")));
            }
        }
    }
    let mut intake = Intake {
        package: &mut package,
        types,
        assets: BTreeMap::new(),
        anchors,
        notes: Vec::new(),
        book_title: book.title.clone(),
        sections: Vec::new(),
        numbering: NativeNumbering::new(numbering.as_ref().map(|doc| doc.root_element()))?,
        styles: RunStyles::new(styles.as_ref().map(|doc| doc.root_element()))?,
    };
    let mut blocks = intake.blocks(body, &rels)?;
    if blocks.is_empty() {
        return Err(OoxmlError::Package("no supported book content".into()));
    }
    if !body
        .last_element_child()
        .is_some_and(|n| n.has_tag_name((W, "sectPr")))
    {
        intake.sections.push(DocumentSection {
            end: blocks.len(),
            index: intake.sections.len(),
            ..Default::default()
        });
    }
    book.page_geometry = intake.sections[0].geometry;
    book.sections = std::mem::take(&mut intake.sections);
    materialize_notes(
        book_partition(&mut blocks, &mut book)?,
        &mut intake,
        &rels,
        &mut book,
    )?;
    book.assets = intake
        .assets
        .values()
        .map(|(record, _)| record.clone())
        .collect();
    book.validate()?;
    if !intake.assets.is_empty() {
        fs::create_dir_all(assets_dir)?;
        if !fs::symlink_metadata(assets_dir)?.is_dir() {
            return Err(OoxmlError::Image("unsafe asset output directory".into()));
        }
        // Check all occupied destinations before publishing any of the extracted assets.
        for (record, _) in intake.assets.values() {
            let target = assets_dir.join(&record.rel_path);
            match fs::symlink_metadata(&target) {
                Ok(meta)
                    if meta.is_file()
                        && meta.len() <= opc::MAX_PART
                        && sha256_file(&target)? == record.sha256 => {}
                Ok(_) => {
                    return Err(OoxmlError::Image(format!(
                        "asset destination already differs: {}",
                        record.rel_path
                    )));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        for (record, bytes) in intake.assets.values() {
            let target = assets_dir.join(&record.rel_path);
            if target.exists() {
                continue;
            }
            let mut tmp = tempfile::NamedTempFile::new_in(assets_dir)?;
            tmp.write_all(bytes)?;
            tmp.persist_noclobber(&target)?;
        }
    }
    Ok(book)
}

pub(crate) fn body<'a, 'input>(root: Node<'a, 'input>) -> Result<Node<'a, 'input>, OoxmlError> {
    if !root.has_tag_name((W, "document")) {
        return Err(OoxmlError::Package("expected Word document".into()));
    }
    child(root, W, "body").ok_or_else(|| OoxmlError::Package("missing Word body".into()))
}

pub(crate) fn measure(n: Node<'_, '_>, name: &str) -> Result<u32, OoxmlError> {
    required(n, Some(W), name)?.parse().map_err(|_| {
        OoxmlError::Unsupported(format!("non-integer or negative Word measure {name}"))
    })
}

pub(crate) fn on(n: Node<'_, '_>) -> bool {
    !matches!(n.attribute((W, "val")), Some("0" | "false" | "off"))
}

/// Preserve direct paragraph pagination rather than infer effective style inheritance.
pub(crate) fn page_break_before(n: Node<'_, '_>) -> Result<Option<bool>, OoxmlError> {
    let mut properties = n
        .children()
        .filter(|p| p.has_tag_name((W, "pPr")))
        .flat_map(|p| {
            p.children()
                .filter(|v| v.has_tag_name((W, "pageBreakBefore")))
        });
    let Some(property) = properties.next() else {
        return Ok(None);
    };
    if properties.next().is_some() {
        return Err(OoxmlError::Unsupported("duplicate pageBreakBefore".into()));
    }
    match property.attribute((W, "val")) {
        None | Some("1" | "true" | "on") => Ok(Some(true)),
        Some("0" | "false" | "off") => Ok(Some(false)),
        Some(_) => Err(OoxmlError::Unsupported(
            "invalid pageBreakBefore value".into(),
        )),
    }
}

fn metadata(pkg: &mut Package, path: &Path) -> Result<(String, String), OoxmlError> {
    const DC: &str = "http://purl.org/dc/elements/1.1/";
    let default = || {
        path.file_stem()
            .map_or_else(|| "Untitled".into(), |p| p.to_string_lossy().into_owned())
    };
    let rels = pkg.relationships("")?;
    let kind = format!("{}/metadata/core-properties", opc::PR);
    let core = rels.values().find(|r| r.kind == kind && !r.external);
    let Some(core) = core else {
        return Ok((default(), "und".into()));
    };
    let xml = pkg.xml(&core.target)?;
    let doc = opc::parse(&xml, &core.target)?;
    let text = |tag| {
        child(doc.root_element(), DC, tag)
            .and_then(|n| n.text())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    Ok((
        text("title").unwrap_or_else(default),
        text("language").unwrap_or_else(|| "und".into()),
    ))
}

type NoteAnchors = BTreeMap<String, (String, String)>;
fn book_partition(
    blocks: &mut Vec<Block>,
    book: &mut BookDocument,
) -> Result<NoteAnchors, OoxmlError> {
    let mut current = Chapter {
        id: "ch1".into(),
        index: 1,
        title: book.title.clone(),
        ..Chapter::default()
    };
    for block in blocks.drain(..) {
        if let Block::Heading { level: 1, runs, .. } = &block {
            let title = runs.iter().map(|r| r.text.as_str()).collect();
            if !current.blocks.is_empty() {
                let index = current.index + 1;
                book.chapters.push(current);
                current = Chapter {
                    id: format!("ch{index}"),
                    index,
                    ..Chapter::default()
                };
            }
            current.title = title;
        }
        current.blocks.push(block);
    }
    book.chapters.push(current);
    let mut out = BTreeMap::new();
    for chapter in &book.chapters {
        capture_notes(&chapter.blocks, &chapter.id, &mut out)?;
    }
    Ok(out)
}

fn capture_notes(blocks: &[Block], chapter: &str, out: &mut NoteAnchors) -> Result<(), OoxmlError> {
    for b in blocks {
        for reference in b.runs().iter().filter_map(|r| r.footnote_ref.as_ref()) {
            if out
                .insert(reference.clone(), (chapter.into(), b.id().into()))
                .is_some()
            {
                return Err(OoxmlError::Package(format!(
                    "duplicate note occurrence {reference}"
                )));
            }
        }
        if let Block::Table { rows, .. } = b {
            for cell in rows.iter().flat_map(|r| &r.cells) {
                capture_notes(&cell.blocks, chapter, out)?;
            }
        }
    }
    Ok(())
}

fn materialize_notes(
    anchors: NoteAnchors,
    intake: &mut Intake<'_>,
    rels: &BTreeMap<String, Relationship>,
    book: &mut BookDocument,
) -> Result<(), OoxmlError> {
    let note_ids = std::mem::take(&mut intake.notes);
    for placement in opc::NOTE_PLACEMENTS {
        let tag = opc::note_tag(placement);
        let plural = format!("{tag}s");
        if !note_ids.iter().any(|note| note.placement == placement) {
            continue;
        }
        let part = related(rels, &plural)?
            .ok_or_else(|| OoxmlError::Package(format!("missing {plural} part")))?;
        let xml = intake.package.xml(part)?;
        let doc = opc::parse(&xml, part)?;
        if !doc.root_element().has_tag_name((W, plural.as_str())) {
            return Err(OoxmlError::Package(format!("expected {plural} root")));
        }
        let bodies = opc::note_bodies(doc.root_element(), tag)?;
        let note_rels = intake.package.relationships(part)?;
        for note in note_ids.iter().filter(|note| note.placement == placement) {
            let (chapter, block) = anchors.get(&note.canonical).ok_or_else(|| {
                OoxmlError::Package(format!("missing note anchor {}", note.canonical))
            })?;
            let n = bodies.get(note.original.as_str()).ok_or_else(|| {
                OoxmlError::Package(format!("missing {tag} body {}", note.original))
            })?;
            intake.numbering.reset();
            let mut blocks = intake.blocks(*n, &note_rels)?;
            if blocks.iter().all(|block| matches!(block, Block::Paragraph { runs, .. } if runs.iter().all(|run| run.text.trim().is_empty() && run.footnote_ref.is_none()))) {
                return Err(OoxmlError::Package(format!("referenced {tag} body is empty")));
            }
            prefix_note_blocks(&mut blocks, &note.canonical);
            book.footnotes.push(Footnote {
                id: note.canonical.clone(),
                number: note.number,
                blocks,
                origin_chapter: Some(chapter.clone()),
                anchor_block: Some(block.clone()),
                origin: FootnoteOrigin::Source,
                placement,
            });
        }
    }
    if !intake.notes.is_empty() {
        return Err(OoxmlError::Unsupported("nested footnote reference".into()));
    }
    book.footnotes.sort_by_key(|n| n.number);
    Ok(())
}

fn prefix_note_blocks(blocks: &mut [Block], prefix: &str) {
    for block in blocks {
        let id = match block {
            Block::Paragraph { id, .. }
            | Block::Heading { id, .. }
            | Block::Image { id, .. }
            | Block::PageBreak { id }
            | Block::SceneBreak { id } => id,
            Block::Table { id, rows } => {
                for cell in rows.iter_mut().flat_map(|row| &mut row.cells) {
                    prefix_note_blocks(&mut cell.blocks, prefix);
                }
                id
            }
        };
        *id = format!("{prefix}-{id}");
    }
}

struct NoteOccurrence {
    placement: NotePlacement,
    original: String,
    canonical: String,
    number: u32,
}

pub(crate) struct Intake<'a> {
    package: &'a mut Package,
    types: BTreeMap<String, String>,
    assets: BTreeMap<String, (AssetRecord, Vec<u8>)>,
    anchors: BTreeMap<String, String>,
    notes: Vec<NoteOccurrence>,
    book_title: String,
    sections: Vec<DocumentSection>,
    numbering: NativeNumbering<'a, 'a>,
    styles: RunStyles<'a, 'a>,
}

pub(crate) fn block_id(n: Node<'_, '_>, instance: usize) -> String {
    let lane = if n.ancestors().any(|a| a.has_tag_name((W, "footnotes"))) {
        "n"
    } else {
        "b"
    };
    format!("{lane}{}-{instance}", n.id().get())
}

impl Intake<'_> {
    pub(crate) fn blocks(
        &mut self,
        container: Node<'_, '_>,
        rels: &BTreeMap<String, Relationship>,
    ) -> Result<Vec<Block>, OoxmlError> {
        let mut blocks = Vec::new();
        for n in container.children().filter(Node::is_element) {
            match n.tag_name().name() {
                "p" if n.has_tag_name((W, "p")) => self.paragraph(n, rels, &mut blocks)?,
                "tbl" if n.has_tag_name((W, "tbl")) => blocks.push(self.table(n, rels)?),
                "sectPr" | "tcPr" if n.tag_name().namespace() == Some(W) => {}
                _ => {
                    return Err(OoxmlError::Unsupported(format!(
                        "unrepresented block {}",
                        n.tag_name().name()
                    )));
                }
            }
            if container.has_tag_name((W, "body"))
                && let Some(section) = crate::sections::section_node(n)
            {
                if n == section && n.next_sibling_element().is_some() {
                    return Err(OoxmlError::Package("nonterminal body section".into()));
                }
                self.sections.push(crate::sections::read(
                    self.package,
                    rels,
                    section,
                    self.sections.len(),
                    blocks.len(),
                )?);
            }
        }
        Ok(blocks)
    }

    fn paragraph(
        &mut self,
        n: Node<'_, '_>,
        rels: &BTreeMap<String, Relationship>,
        out: &mut Vec<Block>,
    ) -> Result<(), OoxmlError> {
        let ppr = child(n, W, "pPr");
        let page_break_before = page_break_before(n)?;
        let require_no_page_break = || {
            if page_break_before.is_some() {
                Err(OoxmlError::Unsupported(format!(
                    "pageBreakBefore on unrepresented or split paragraph {}",
                    block_id(n, 0)
                )))
            } else {
                Ok(())
            }
        };
        let style = ppr
            .and_then(|p| child(p, W, "pStyle"))
            .and_then(|p| p.attribute((W, "val")));
        let native_list = self.numbering.paragraph(n)?;
        let numbering_context = || {
            OoxmlError::Unsupported(format!(
                "numbering on incompatible paragraph {}",
                block_id(n, 0)
            ))
        };
        if native_list.is_some()
            && matches!(
                style,
                Some(
                    "RevayatSectionBoundary"
                        | "RevayatSectionPage"
                        | "RevayatBookTitle"
                        | "RevayatSceneBreak"
                        | "Caption"
                )
            )
        {
            return Err(numbering_context());
        }
        if matches!(style, Some("RevayatSectionBoundary" | "RevayatSectionPage"))
            && crate::sections::section_node(n).is_some()
            && n.children().filter(Node::is_element).all(|v| {
                v.has_tag_name((W, "pPr"))
                    || v.has_tag_name((W, "bookmarkStart"))
                    || v.has_tag_name((W, "bookmarkEnd"))
            })
        {
            require_no_page_break()?;
            if style == Some("RevayatSectionPage") {
                out.push(Block::PageBreak { id: block_id(n, 0) });
            }
            return Ok(());
        }
        if style == Some("RevayatBookTitle")
            && text_of(n)
                == crate::docqa::rendered_text(&[TextRun {
                    text: self.book_title.clone(),
                    ..Default::default()
                }])
        {
            require_no_page_break()?;
            return Ok(());
        }
        if (style == Some("RevayatTOC")
            || n.descendants().any(|a| {
                a.has_tag_name((W, "instrText"))
                    && a.text().is_some_and(|t| t.trim_start().starts_with("TOC "))
            }))
            && n.descendants().any(|a| a.has_tag_name((W, "fldChar")))
        {
            if native_list.is_some() {
                return Err(numbering_context());
            }
            require_no_page_break()?;
            return Ok(());
        }
        if style == Some("RevayatSceneBreak") && text_of(n) == "***" {
            require_no_page_break()?;
            out.push(Block::SceneBreak { id: block_id(n, 0) });
            return Ok(());
        }
        let children = n.children().filter(Node::is_element);
        if let Some(node) = children.clone().find(|node| {
            node.tag_name().namespace() != Some(W)
                || !matches!(
                    node.tag_name().name(),
                    "r" | "hyperlink" | "pPr" | "bookmarkStart" | "bookmarkEnd" | "proofErr"
                )
        }) {
            return Err(OoxmlError::Unsupported(format!(
                "paragraph element {}",
                node.tag_name().name()
            )));
        }
        let content = children.filter(|node| matches!(node.tag_name().name(), "r" | "hyperlink"));
        if style == Some("Caption")
            && child(n, W, "bookmarkStart").is_none()
            && let Some(Block::Image { caption, .. }) = out.last_mut()
            && caption.is_empty()
        {
            require_no_page_break()?;
            for run in content {
                for e in self.events(run, rels)? {
                    if let Event::Text(t) = e {
                        caption.push(t);
                    } else {
                        return Err(OoxmlError::Unsupported("non-text image caption".into()));
                    }
                }
            }
            return Ok(());
        }
        let level = style
            .and_then(|s| s.strip_prefix("Heading"))
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| (1..=9).contains(n))
            .or_else(|| {
                ppr.and_then(|p| child(p, W, "outlineLvl"))
                    .and_then(|p| p.attribute((W, "val")))
                    .and_then(|n| n.parse::<u8>().ok())
                    .filter(|n| *n < 9)
                    .map(|n| n + 1)
            });
        if level.is_some() && native_list.is_some() {
            return Err(numbering_context());
        }
        let list_style = native_list.map(revayat_core::ListStyle::paragraph_style);
        let style = list_style.as_deref().or(style);
        let mut runs = Vec::new();
        let sequence = std::cell::Cell::new(0);
        let mut recognizable = false;
        let flush = |out: &mut Vec<Block>, runs: &mut Vec<TextRun>, empty: bool| {
            if empty || !runs.is_empty() {
                let id = block_id(n, sequence.get());
                sequence.set(sequence.get() + 1);
                let runs = std::mem::take(runs);
                if let Some(level) = level {
                    out.push(Block::Heading {
                        id,
                        level,
                        runs,
                        page_break_before,
                    });
                } else {
                    let align = ppr
                        .and_then(|p| child(p, W, "jc"))
                        .and_then(|p| p.attribute((W, "val")))
                        .map(str::to_owned);
                    out.push(Block::Paragraph {
                        id,
                        runs,
                        style: style.map(str::to_owned),
                        align,
                        rtl: ppr.and_then(|p| child(p, W, "bidi")).is_some_and(on),
                        page_break_before,
                    });
                }
            }
        };
        for node in content {
            for event in self.events(node, rels)? {
                recognizable = true;
                match event {
                    Event::Text(t) => runs.push(t),
                    Event::Image(m) => {
                        require_no_page_break()?;
                        if native_list.is_some() {
                            return Err(numbering_context());
                        }
                        flush(out, &mut runs, false);
                        out.push(self.image(&m, block_id(n, sequence.get()))?);
                        sequence.set(sequence.get() + 1);
                    }
                    Event::Break => {
                        require_no_page_break()?;
                        if native_list.is_some() {
                            return Err(numbering_context());
                        }
                        flush(out, &mut runs, false);
                        out.push(Block::PageBreak {
                            id: block_id(n, sequence.get()),
                        });
                        sequence.set(sequence.get() + 1);
                    }
                }
            }
        }
        let marker = n
            .descendants()
            .any(|a| a.has_tag_name((W, "footnoteRef")) || a.has_tag_name((W, "endnoteRef")));
        flush(out, &mut runs, !recognizable && !marker);
        if sequence.get() == 0 {
            require_no_page_break()?;
        }
        Ok(())
    }

    fn events(
        &mut self,
        n: Node<'_, '_>,
        rels: &BTreeMap<String, Relationship>,
    ) -> Result<Vec<Event>, OoxmlError> {
        let mut result = Vec::new();
        if n.has_tag_name((W, "hyperlink")) {
            let link = if let Some(anchor) = n.attribute((W, "anchor")) {
                format!(
                    "#{}",
                    self.anchors
                        .get(anchor)
                        .ok_or_else(|| OoxmlError::Package(format!(
                            "missing hyperlink bookmark {anchor}"
                        )))?
                )
            } else {
                let id = required(n, Some(R), "id")?;
                rels.get(id)
                    .filter(|r| {
                        r.external
                            && r.kind == format!("{R}/hyperlink")
                            && safe_hyperlink(&r.target)
                    })
                    .ok_or_else(|| OoxmlError::Unsupported(format!("invalid hyperlink {id}")))?
                    .target
                    .clone()
            };
            for run in n.children().filter(Node::is_element) {
                if !run.has_tag_name((W, "r")) {
                    return Err(OoxmlError::Unsupported("non-run hyperlink content".into()));
                }
                self.run_events(run, rels, Some(&link), &mut result)?;
            }
        } else {
            self.run_events(n, rels, None, &mut result)?;
        }
        Ok(result)
    }

    fn run_events(
        &mut self,
        n: Node<'_, '_>,
        rels: &BTreeMap<String, Relationship>,
        link: Option<&str>,
        out: &mut Vec<Event>,
    ) -> Result<(), OoxmlError> {
        let appearance = self.styles.for_run(n)?;
        let with_link = |mut run: TextRun| {
            run.hyperlink = link.map(str::to_owned);
            Event::Text(run)
        };
        for c in n.children().filter(Node::is_element) {
            if c.tag_name().namespace() != Some(W) {
                return Err(OoxmlError::Unsupported(format!(
                    "run element {}",
                    c.tag_name().name()
                )));
            }
            if c.has_tag_name((W, "br")) {
                match c.attribute((W, "type")) {
                    None | Some("textWrapping" | "page") => {}
                    Some("column") => {
                        return Err(OoxmlError::Unsupported(
                            "column break in Word paragraph: native column-break preservation is not supported".into(),
                        ));
                    }
                    Some(_) => {
                        return Err(OoxmlError::Unsupported(
                            "unknown Word paragraph break type".into(),
                        ));
                    }
                }
            }
            match c.tag_name().name() {
                "t" | "tab" | "cr" | "br" if c.attribute((W, "type")) != Some("page") => {
                    let text = match c.tag_name().name() {
                        "t" => c.text().unwrap_or_default(),
                        "tab" => "\t",
                        _ => "\n",
                    };
                    if !text.is_empty() {
                        out.extend(appearance.text_runs(text).into_iter().map(with_link));
                    }
                }
                "br" => out.push(Event::Break),
                "drawing" => {
                    let items = resolve_drawing(self.package, rels, &self.types, c)?;
                    if items.is_empty() {
                        return Err(OoxmlError::Unsupported("unrepresented drawing".into()));
                    }
                    out.extend(items.into_iter().map(Event::Image));
                }
                "footnoteReference" | "endnoteReference" => {
                    let id = required(c, Some(W), "id")?;
                    let number = u32::try_from(self.notes.len() + 1)
                        .map_err(|_| OoxmlError::Limit("note occurrences".into()))?;
                    let canonical = format!("fn{number:04}");
                    self.notes.push(NoteOccurrence {
                        placement: opc::note_placement(c)
                            .ok_or_else(|| OoxmlError::Package("unknown note placement".into()))?,
                        original: id.into(),
                        canonical: canonical.clone(),
                        number,
                    });
                    out.push(with_link(TextRun {
                        footnote_ref: Some(canonical),
                        ..appearance.template(false)
                    }));
                }
                "noBreakHyphen" | "softHyphen" => {
                    let text = if c.has_tag_name((W, "noBreakHyphen")) {
                        "\u{2011}"
                    } else {
                        "\u{00ad}"
                    };
                    out.extend(appearance.text_runs(text).into_iter().map(with_link));
                }
                "rPr" | "footnoteRef" | "endnoteRef" | "lastRenderedPageBreak" => {}
                _ => {
                    return Err(OoxmlError::Unsupported(format!(
                        "unrepresented run element {}",
                        c.tag_name().name()
                    )));
                }
            }
        }
        Ok(())
    }

    fn image(&mut self, m: &Media, id: String) -> Result<Block, OoxmlError> {
        if self.assets.len() >= 4096 {
            return Err(OoxmlError::Limit("embedded image count".into()));
        }
        let (record, _) = self.assets.entry(m.sha256.clone()).or_insert_with(|| {
            (
                AssetRecord {
                    id: format!("image-{}", m.sha256),
                    media_type: m.media_type.into(),
                    sha256: m.sha256.clone(),
                    width_px: m.width_px,
                    height_px: m.height_px,
                    rel_path: format!("image-{}.{}", m.sha256, m.extension),
                    original_bytes_preserved: true,
                },
                m.bytes.clone(),
            )
        });
        Ok(Block::Image {
            id,
            asset_id: record.id.clone(),
            width_emu: m.width_emu,
            height_emu: m.height_emu,
            caption: Vec::new(),
        })
    }
}

enum Event {
    Text(TextRun),
    Image(Media),
    Break,
}
