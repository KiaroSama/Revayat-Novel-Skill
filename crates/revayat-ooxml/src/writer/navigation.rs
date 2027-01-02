use revayat_core::{Block, BookDocument, strip_bidi_controls};

use crate::{
    OoxmlError,
    opc::{Package, W, child, parse},
    reader::body,
    render::bookmark,
};
use std::path::Path;

pub(crate) struct Contents {
    pub entries: Vec<(String, String)>,
    pub has_navigation_only_titles: bool,
}

pub(crate) fn contents(book: &BookDocument) -> Result<Contents, OoxmlError> {
    let mut contents = Contents {
        entries: Vec::new(),
        has_navigation_only_titles: false,
    };
    for chapter in &book.chapters {
        let index = contents.entries.len();
        headings(&chapter.blocks, &mut contents.entries);
        let Some(title) = chapter.authored_navigation_title() else {
            continue;
        };
        let match_key = title_key(title);
        if contents.entries[index..]
            .iter()
            .any(|(_, heading)| title_key(heading) == match_key)
        {
            continue;
        }
        let first = chapter_start(&chapter.blocks).ok_or_else(|| {
            OoxmlError::Unsupported(format!(
                "chapter {} has a navigation title but no reachable body block",
                chapter.id
            ))
        })?;
        contents
            .entries
            .insert(index, (bookmark(first), title.into()));
        contents.has_navigation_only_titles = true;
    }
    Ok(contents)
}

/// Number of links in the static contents of a DOCX with authored navigation-only titles.
pub fn navigation_only_toc_links(path: &Path, book: &BookDocument) -> Result<usize, OoxmlError> {
    let contents = contents(book)?;
    if !contents.has_navigation_only_titles {
        return Ok(0);
    }
    let mut package = Package::open(path)?;
    let main = package.main_part()?;
    let xml = package.xml(&main)?;
    let document = parse(&xml, &main)?;
    let body = body(document.root_element())?;
    let has_toc = body.children().any(|node| {
        child(node, W, "pPr")
            .and_then(|properties| child(properties, W, "pStyle"))
            .and_then(|style| style.attribute((W, "val")))
            == Some("RevayatTOC")
    });
    Ok(if has_toc { contents.entries.len() } else { 0 })
}

pub(crate) fn title_key(title: &str) -> String {
    strip_bidi_controls(title)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn headings(blocks: &[Block], entries: &mut Vec<(String, String)>) {
    for block in blocks {
        match block {
            Block::Heading {
                id, level, runs, ..
            } if *level <= 3 => {
                entries.push((
                    bookmark(id),
                    runs.iter().map(|run| run.text.as_str()).collect(),
                ));
            }
            Block::Table { rows, .. } => {
                for cell in rows.iter().flat_map(|row| &row.cells) {
                    headings(&cell.blocks, entries);
                }
            }
            _ => {}
        }
    }
}

fn chapter_start(blocks: &[Block]) -> Option<&str> {
    blocks.iter().find_map(|block| match block {
        Block::Table { rows, .. } => rows
            .iter()
            .flat_map(|row| &row.cells)
            .find_map(|cell| chapter_start(&cell.blocks)),
        Block::PageBreak { .. } => None,
        block => Some(block.id()),
    })
}
