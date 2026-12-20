use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use revayat_core::{Block, BookDocument, FootnoteOrigin, base_of, load_book};

use crate::{
    PipelineError,
    chunk::{self, ChunkBudget, Worksheet},
    storage,
    units::{source_units, walk},
};

pub(crate) struct PageWorksheets {
    pub first: Worksheet,
    pub additional: Vec<Worksheet>,
    pub unit_ids: Vec<String>,
}

pub(crate) fn sheets(
    subset: &BookDocument,
    page: u32,
    binding: &str,
    budget: ChunkBudget,
) -> Result<PageWorksheets, PipelineError> {
    let mut groups = Vec::new();
    let mut active = Vec::new();
    for unit in source_units(subset)?.iter().filter(|unit| unit.eligible()) {
        for part in chunk::parts(unit, budget)? {
            active.push(part);
            if !chunk::budget_fits(budget, &active) {
                let last = active
                    .pop()
                    .ok_or_else(|| PipelineError::Budget(unit.id.clone()))?;
                if active.is_empty() {
                    return Err(PipelineError::Budget(unit.id.clone()));
                }
                groups.push(std::mem::take(&mut active));
                active.push(last);
            }
        }
    }
    if groups.is_empty() || !active.is_empty() {
        groups.push(active);
    }
    let unit_ids = groups
        .iter()
        .flatten()
        .map(|unit| unit.id.clone())
        .collect();
    let mut sheets = groups.into_iter().enumerate().map(|(index, units)| {
        if !chunk::budget_fits(budget, &units) {
            return Err(PipelineError::Budget(format!(
                "page {page} exceeds the worksheet limits"
            )));
        }
        chunk::create_sheet(sheet_id(page, index), binding, units)
    });
    let first = sheets
        .next()
        .transpose()?
        .ok_or_else(|| PipelineError::Budget("missing page worksheet".into()))?;
    Ok(PageWorksheets {
        first,
        additional: sheets.collect::<Result<_, _>>()?,
        unit_ids,
    })
}

pub(crate) fn sheet_id(page: u32, index: usize) -> String {
    if index == 0 {
        format!("page-{page:04}")
    } else {
        format!("page-{page:04}-{index:03}")
    }
}

pub(crate) fn snapshot(work: &Path) -> PathBuf {
    work.join("pages").join("source-book.json")
}

pub(crate) fn save_snapshot(work: &Path, book: &BookDocument) -> Result<(), PipelineError> {
    let path = snapshot(work);
    if path
        .try_exists()
        .map_err(|error| crate::error::io_error("check", &path, error))?
    {
        if load_book(&path)? != *book {
            return Err(PipelineError::Stale(path));
        }
        return Ok(());
    }
    storage::write_json(&path, book)
}

pub(crate) fn restore_source(
    book: &mut BookDocument,
    source: &BookDocument,
    unit_ids: &[String],
) -> Result<(), PipelineError> {
    let known: BTreeSet<_> = source_units(source)?
        .into_iter()
        .map(|unit| unit.id)
        .collect();
    let ids: BTreeSet<_> = unit_ids
        .iter()
        .map(|id| {
            if known.contains(id) {
                id.as_str()
            } else {
                base_of(id)
            }
        })
        .collect();
    let mut original = BTreeMap::new();
    let mut remember = |block: &Block| {
        if ids.contains(block.id()) {
            original.insert(block.id().to_owned(), block.clone());
        }
    };
    for chapter in &source.chapters {
        walk(&chapter.blocks, &mut remember);
    }
    for note in &source.footnotes {
        walk(&note.blocks, &mut remember);
    }
    if ids.contains("title") {
        book.title.clone_from(&source.title);
    }
    book.footnotes.retain(|note| {
        note.origin != FootnoteOrigin::Translator
            || note
                .anchor_block
                .as_deref()
                .is_none_or(|anchor| !ids.contains(anchor))
    });
    for chapter in &mut book.chapters {
        if ids.contains(chapter.id.as_str())
            && let Some(before) = source
                .chapters
                .iter()
                .find(|before| before.id == chapter.id)
        {
            chapter.title.clone_from(&before.title);
        }
        restore_blocks(&mut chapter.blocks, &mut original);
    }
    for note in &mut book.footnotes {
        restore_blocks(&mut note.blocks, &mut original);
    }
    if !original.is_empty() {
        return Err(PipelineError::Workflow(
            "cannot restore all original page units".into(),
        ));
    }
    Ok(())
}

fn restore_blocks(blocks: &mut [Block], original: &mut BTreeMap<String, Block>) {
    for block in blocks {
        if let Some(before) = original.remove(block.id()) {
            *block = before;
        } else if let Block::Table { rows, .. } = block {
            for cell in rows.iter_mut().flat_map(|row| &mut row.cells) {
                restore_blocks(&mut cell.blocks, original);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use revayat_core::{
        Chapter, Footnote, SourceFormat, TableCell, TableRow, TextRun, sha256_bytes,
    };

    fn text(id: &str, contents: &str, note: Option<&str>) -> Block {
        Block::Paragraph {
            id: id.into(),
            runs: vec![TextRun {
                text: contents.into(),
                footnote_ref: note.map(str::to_owned),
                ..Default::default()
            }],
            style: None,
            align: None,
            rtl: false,
        }
    }

    #[test]
    fn restores_nested_source_and_removes_only_notes_owned_by_the_retried_page()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut source = BookDocument::new(
            SourceFormat::Text,
            sha256_bytes(b"synthetic"),
            "Original title",
            "en",
        );
        let table = |cell: Block| Block::Table {
            id: "table".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    blocks: vec![cell],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        };
        source.chapters.push(Chapter {
            id: "chapter".into(),
            index: 1,
            title: "Source chapter".into(),
            blocks: vec![
                table(text("cell", "Read this source cell.", Some("fn0001"))),
                text("later", "Different page.", None),
            ],
            ..Default::default()
        });
        source.footnotes.push(Footnote {
            id: "fn0001".into(),
            number: 1,
            origin_chapter: Some("chapter".into()),
            anchor_block: Some("cell".into()),
            blocks: vec![text("old-note", "Source note.", None)],
            ..Default::default()
        });
        let mut target = source.clone();
        target.title = "نامه".into();
        target.chapters[0].title = "فصل".into();
        target.chapters[0].blocks[0] = table(text("cell", "یادداشت تازه", Some("fn0002")));
        target.chapters[0].blocks[1] = text("later", "ترجمهٔ صفحهٔ بعد", Some("fn0003"));
        target.footnotes[0].blocks[0] = text("old-note", "پانویس منبع", None);
        for (number, anchor) in [(2, "cell"), (3, "later")] {
            target.footnotes.push(Footnote {
                id: format!("fn{number:04}"),
                number,
                origin_chapter: Some("chapter".into()),
                anchor_block: Some(anchor.into()),
                origin: FootnoteOrigin::Translator,
                blocks: vec![text(&format!("note-{number}"), "پانویس مترجم", None)],
                ..Default::default()
            });
        }
        let later = target.chapters[0].blocks[1].clone();
        restore_source(
            &mut target,
            &source,
            &[
                "title".into(),
                "chapter".into(),
                "cell#1".into(),
                "old-note".into(),
            ],
        )?;
        assert_eq!(
            target.chapters[0].blocks,
            [source.chapters[0].blocks[0].clone(), later]
        );
        assert_eq!(target.title, source.title);
        assert_eq!(target.chapters[0].title, source.chapters[0].title);
        assert_eq!(target.footnotes[0], source.footnotes[0]);
        assert_eq!(target.footnotes[1].id, "fn0003");
        assert_eq!(target.footnotes.len(), 2);
        target.validate()?;
        Ok(())
    }

    #[test]
    fn snapshot_is_idempotent_and_refuses_replacement() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let mut source = BookDocument::new(
            SourceFormat::Text,
            sha256_bytes(b"synthetic source"),
            "A title",
            "en",
        );
        save_snapshot(root.path(), &source)?;
        let path = snapshot(root.path());
        let original = std::fs::read(&path)?;
        save_snapshot(root.path(), &source)?;
        source.title.push('!');
        assert!(matches!(
            save_snapshot(root.path(), &source),
            Err(PipelineError::Stale(_))
        ));
        assert_eq!(std::fs::read(path)?, original);
        Ok(())
    }
}
