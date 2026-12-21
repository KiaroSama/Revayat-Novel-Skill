use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    Block, BookDocument, CoreError, Footnote, FootnoteOrigin, TextRun,
    bookir::{is_sha256, walk_blocks},
    error::io_error,
};

pub fn sha256_bytes(bytes: &[u8]) -> String {
    hex_digest(&Sha256::digest(bytes))
}

fn hex_digest(digest: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digest.len() * 2);
    for &byte in digest {
        out.push(char::from(DIGITS[usize::from(byte >> 4)]));
        out.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    out
}

pub fn sha256_file(path: impl AsRef<Path>) -> Result<String, CoreError> {
    let path = path.as_ref();
    let mut file = File::open(path).map_err(|error| io_error("open for hashing", path, error))?;
    hash_reader(&mut file).map_err(|error| io_error("hash", path, error))
}

fn hash_reader(reader: &mut impl Read) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return Ok(hex_digest(&hash.finalize())),
            Ok(count) => hash.update(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageProvenance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<crate::PageGeometry>,
    pub page_number: u32,
    pub source_sha256: String,
}

impl PageProvenance {
    pub fn validate(&self) -> Result<(), CoreError> {
        if let Some(page) = self.geometry {
            page.validate()?;
        }
        if self.page_number == 0 || !is_sha256(&self.source_sha256) {
            return Err(CoreError::InvalidBook(
                "page provenance requires a one-based page number and SHA-256".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChapterProvenance {
    pub source_sha256: String,
    #[serde(default)]
    pub source_locator: Option<String>,
    #[serde(default)]
    pub pages: Vec<PageProvenance>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub authored_navigation_title: bool,
}

impl ChapterProvenance {
    pub fn validate(&self) -> Result<(), CoreError> {
        if !is_sha256(&self.source_sha256)
            || self
                .pages
                .windows(2)
                .any(|pages| pages[0].page_number >= pages[1].page_number)
        {
            return Err(CoreError::InvalidBook(
                "chapter provenance requires SHA-256 and increasing page numbers".into(),
            ));
        }
        self.pages.iter().try_for_each(PageProvenance::validate)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublishedKind {
    Title,
    ChapterTitle,
    Header,
    Footer,
    Paragraph,
    Heading,
    Caption,
    Footnote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedUnit {
    pub id: String,
    pub kind: PublishedKind,
    pub text: String,
    pub chapter_id: Option<String>,
    pub footnote_origin: Option<FootnoteOrigin>,
}

pub enum PublishedText<'a> {
    Plain(&'a str),
    Runs(&'a [TextRun]),
}

pub fn visit_published_text(
    book: &BookDocument,
    mut visit: impl FnMut(&str, PublishedKind, PublishedText<'_>, Option<&str>, Option<&Footnote>),
) {
    let mut add = |id: &str,
                   kind,
                   text: PublishedText<'_>,
                   chapter: Option<&str>,
                   note: Option<&Footnote>| {
        let empty = match &text {
            PublishedText::Plain(text) => text.trim().is_empty(),
            PublishedText::Runs(runs) => runs.iter().all(|run| run.text.trim().is_empty()),
        };
        if !empty {
            visit(id, kind, text, chapter, note);
        }
    };
    add(
        "title",
        PublishedKind::Title,
        PublishedText::Plain(&book.title),
        None,
        None,
    );
    for section in &book.sections {
        for (id, kind, text) in section.running_text() {
            add(&id, kind, PublishedText::Plain(text), None, None);
        }
    }
    for chapter in &book.chapters {
        let owner = Some(chapter.id.as_str());
        add(
            &chapter.id,
            PublishedKind::ChapterTitle,
            PublishedText::Plain(&chapter.title),
            owner,
            None,
        );
        walk_blocks(&chapter.blocks, &mut |block| {
            let kind = match block {
                Block::Paragraph { .. } => PublishedKind::Paragraph,
                Block::Heading { .. } => PublishedKind::Heading,
                Block::Image { .. } => PublishedKind::Caption,
                Block::Table { .. } | Block::PageBreak { .. } | Block::SceneBreak { .. } => return,
            };
            add(
                block.id(),
                kind,
                PublishedText::Runs(block.runs()),
                owner,
                None,
            );
        });
    }
    for note in &book.footnotes {
        walk_blocks(&note.blocks, &mut |block| {
            add(
                block.id(),
                PublishedKind::Footnote,
                PublishedText::Runs(block.runs()),
                note.origin_chapter.as_deref(),
                Some(note),
            );
        });
    }
}

pub fn published_units(book: &BookDocument) -> Vec<PublishedUnit> {
    let mut units = Vec::new();
    visit_published_text(book, |id, kind, text, chapter, note| {
        let text = match text {
            PublishedText::Plain(text) => text.to_owned(),
            PublishedText::Runs(runs) => runs.iter().map(|run| run.text.as_str()).collect(),
        };
        units.push(PublishedUnit {
            id: id.into(),
            kind,
            text,
            chapter_id: chapter.map(str::to_owned),
            footnote_origin: note.map(|note| note.origin),
        });
    });
    units
}

pub fn published_digest(book: &BookDocument) -> Result<String, CoreError> {
    // A layout, note anchor, or source asset change can alter the delivered book without changing its prose.
    let bytes = book.to_json()?;
    Ok(format!("pub3:{}", sha256_bytes(bytes.as_bytes())))
}
