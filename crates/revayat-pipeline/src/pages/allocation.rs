use std::collections::{BTreeMap, BTreeSet};

use revayat_core::{Block, BookDocument, Chapter, ChapterProvenance, SourceFormat};

use crate::{PipelineError, units::walk};

struct PageRange<'a> {
    chapter: &'a Chapter,
    first_span: bool,
    blocks: &'a [Block],
}

fn page_ranges(book: &BookDocument) -> Result<BTreeMap<u32, Vec<PageRange<'_>>>, PipelineError> {
    let mut pages = BTreeMap::<u32, Vec<PageRange<'_>>>::new();
    for chapter in &book.chapters {
        let spans: Vec<_> = chapter
            .blocks
            .split(|block| matches!(block, Block::PageBreak { .. }))
            .collect();
        let explicit = chapter
            .provenance
            .as_ref()
            .map(|p| p.pages.as_slice())
            .unwrap_or_default();
        let start = chapter.index.max(1);
        if (book.source_format == SourceFormat::Pdf || explicit.len() > 1)
            && explicit.len() != spans.len()
        {
            return Err(PipelineError::Workflow(format!(
                "no block-to-page boundaries for chapter {}",
                chapter.id
            )));
        }
        for (i, blocks) in spans.into_iter().enumerate() {
            let offset =
                u32::try_from(i).map_err(|_| PipelineError::Workflow("too many pages".into()))?;
            let number = explicit
                .get(i)
                .map(|entry| entry.page_number)
                .or_else(|| {
                    explicit
                        .first()
                        .map_or(Some(start), |entry| Some(entry.page_number))
                        .and_then(|first| first.checked_add(offset))
                })
                .ok_or_else(|| PipelineError::Workflow("page numbering overflow".into()))?;
            pages.entry(number).or_default().push(PageRange {
                chapter,
                first_span: i == 0,
                blocks,
            });
        }
    }
    Ok(pages)
}

pub(super) fn page_numbers(book: &BookDocument) -> Result<Vec<u32>, PipelineError> {
    Ok(page_ranges(book)?.into_keys().collect())
}

fn materialize_page(
    book: &BookDocument,
    page_number: u32,
    first_page: bool,
    ranges: Vec<PageRange<'_>>,
) -> BookDocument {
    let chapters = ranges
        .into_iter()
        .map(|range| {
            #[cfg(test)]
            super::count_block_copies(range.blocks.len());
            let chapter = range.chapter;
            let provenance = chapter
                .provenance
                .as_ref()
                .map(|provenance| ChapterProvenance {
                    source_sha256: provenance.source_sha256.clone(),
                    source_locator: provenance.source_locator.clone(),
                    pages: provenance
                        .pages
                        .iter()
                        .filter(|entry| entry.page_number == page_number)
                        .cloned()
                        .collect(),
                    authored_navigation_title: provenance.authored_navigation_title,
                });
            Chapter {
                id: chapter.id.clone(),
                index: chapter.index,
                title: if range.first_span {
                    chapter.title.clone()
                } else {
                    String::new()
                },
                blocks: range.blocks.to_vec(),
                provenance,
            }
        })
        .collect();
    let mut page = BookDocument {
        schema_version: book.schema_version,
        source_format: book.source_format,
        source_sha256: book.source_sha256.clone(),
        title: if first_page {
            book.title.clone()
        } else {
            String::new()
        },
        language: book.language.clone(),
        page_geometry: book.page_geometry,
        mirror_margins: book.mirror_margins,
        sections: Vec::new(),
        chapters,
        footnotes: Vec::new(),
        assets: Vec::new(),
    };
    page.select_sections(book);
    let mut refs = BTreeSet::new();
    let mut assets = BTreeSet::new();
    for chapter in &page.chapters {
        walk(&chapter.blocks, &mut |block| {
            refs.extend(
                block
                    .runs()
                    .iter()
                    .filter_map(|run| run.footnote_ref.clone()),
            );
        });
    }
    page.footnotes.extend(
        book.footnotes
            .iter()
            .filter(|note| refs.contains(&note.id))
            .cloned(),
    );
    #[cfg(test)]
    super::count_block_copies(page.footnotes.iter().map(|note| note.blocks.len()).sum());
    let mut inspect_asset = |block: &Block| {
        if let Block::Image { asset_id, .. } = block {
            assets.insert(asset_id.clone());
        }
    };
    for chapter in &page.chapters {
        walk(&chapter.blocks, &mut inspect_asset);
    }
    for note in &page.footnotes {
        walk(&note.blocks, &mut inspect_asset);
    }
    page.assets.extend(
        book.assets
            .iter()
            .filter(|asset| assets.contains(&asset.id))
            .cloned(),
    );
    page
}

pub(super) fn page_books(
    book: &BookDocument,
) -> Result<BTreeMap<u32, BookDocument>, PipelineError> {
    Ok(page_ranges(book)?
        .into_iter()
        .enumerate()
        .map(|(index, (number, ranges))| {
            (number, materialize_page(book, number, index == 0, ranges))
        })
        .collect())
}

pub(super) fn page_subset(book: &BookDocument, page: u32) -> Result<BookDocument, PipelineError> {
    let mut ranges = page_ranges(book)?;
    let first = ranges
        .first_key_value()
        .is_some_and(|(number, _)| *number == page);
    let owned = ranges
        .remove(&page)
        .ok_or_else(|| PipelineError::Workflow(format!("unknown page {page}")))?;
    Ok(materialize_page(book, page, first, owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_pages_keep_the_document_mirror_margins_setting()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut book = BookDocument::new(
            SourceFormat::Docx,
            revayat_core::sha256_bytes(b"synthetic facing pages"),
            "Book",
            "fa",
        );
        for index in [1, 2] {
            book.chapters.push(Chapter {
                id: format!("chapter{index}"),
                index,
                blocks: vec![Block::Paragraph {
                    id: format!("marker{index}"),
                    runs: vec![revayat_core::TextRun {
                        text: "Marker".into(),
                        ..Default::default()
                    }],
                    style: None,
                    align: None,
                    page_break_before: None,
                    rtl: true,
                }],
                ..Default::default()
            });
        }
        assert!(!page_subset(&book, 2)?.mirror_margins);
        book.mirror_margins = true;
        let pages = page_books(&book)?;
        assert_eq!(pages.len(), 2);
        assert!(pages.values().all(|page| page.mirror_margins));
        assert!(page_subset(&book, 2)?.mirror_margins);
        Ok(())
    }
}
