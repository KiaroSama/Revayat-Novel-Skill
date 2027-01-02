use super::*;
use revayat_core::{Chapter, TextRun};

#[test]
fn page_allocation_counts_only_owned_blocks() -> Result<(), Box<dyn std::error::Error>> {
    let mut identities = Vec::new();
    let mut copies = Vec::new();
    for pages in [2, 12] {
        let mut book = BookDocument::new(
            SourceFormat::Text,
            sha256_bytes(b"fixture"),
            "Letters",
            "en",
        );
        let mut blocks = Vec::new();
        for index in 0..pages {
            if index != 0 {
                blocks.push(Block::PageBreak {
                    id: format!("break{index}"),
                });
            }
            blocks.push(Block::Heading {
                page_break_before: None,
                id: format!("heading{index}"),
                level: 1,
                runs: vec![TextRun {
                    text: "A letter.".into(),
                    ..Default::default()
                }],
            });
        }
        book.chapters.push(Chapter {
            id: "chapter".into(),
            index: 1,
            blocks,
            ..Default::default()
        });
        PAGE_BLOCK_COPIES.with(|copied| copied.set(0));
        identities.push(page_subset(&book, 1)?.to_json()?);
        copies.push(PAGE_BLOCK_COPIES.with(std::cell::Cell::get));
    }
    assert_eq!(identities[0], identities[1]);
    assert_eq!(copies, [1, 1]);
    Ok(())
}
