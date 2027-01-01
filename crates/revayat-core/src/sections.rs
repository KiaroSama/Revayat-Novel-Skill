use crate::{BookDocument, CoreError, PageGeometry, PageNumbering, PublishedKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Furniture {
    pub header: Option<String>,
    pub footer: Option<String>,
    pub header_page: bool,
    pub footer_page: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SectionKind {
    #[default]
    NextPage,
    Continuous,
    EvenPage,
    OddPage,
    NextColumn,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentSection {
    /// Stable source index, including when a book is partitioned.
    pub index: usize,
    /// Exclusive end in the flattened sequence of top-level body blocks.
    pub end: usize,
    /// Absent for old books and default decimal numbering without a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_numbering: Option<PageNumbering>,
    pub geometry: PageGeometry,
    pub kind: SectionKind,
    pub header_distance: u32,
    pub footer_distance: u32,
    pub gutter: u32,
    pub furniture: Furniture,
}

impl Default for DocumentSection {
    fn default() -> Self {
        Self {
            index: 0,
            end: 0,
            page_numbering: None,
            geometry: PageGeometry::default(),
            kind: SectionKind::NextPage,
            header_distance: 720,
            footer_distance: 720,
            gutter: 0,
            furniture: Furniture::default(),
        }
    }
}

impl DocumentSection {
    pub fn running_text(&self) -> impl Iterator<Item = (String, PublishedKind, &str)> {
        [
            (
                "header",
                PublishedKind::Header,
                self.furniture.header.as_deref(),
            ),
            (
                "footer",
                PublishedKind::Footer,
                self.furniture.footer.as_deref(),
            ),
        ]
        .into_iter()
        .filter_map(|(key, kind, value)| {
            value
                .filter(|t| !t.trim().is_empty())
                .map(|t| (format!("section-{}:{key}", self.index), kind, t))
        })
    }
}

impl BookDocument {
    pub(crate) fn validate_sections(&self) -> Result<(), CoreError> {
        let count: usize = self
            .chapters
            .iter()
            .map(|chapter| chapter.blocks.len())
            .sum();
        let mut previous = None;
        for section in &self.sections {
            let geometry = section.geometry;
            geometry.validate()?;
            if section
                .page_numbering
                .is_some_and(|numbering| !numbering.valid_start() || numbering.is_default())
            {
                return Err(CoreError::InvalidBook(
                    "invalid or redundant section page numbering".into(),
                ));
            }
            if section.end > count
                || previous.is_some_and(|(index, end)| section.index <= index || section.end < end)
            {
                return Err(CoreError::InvalidBook(
                    "invalid section order or boundary".into(),
                ));
            }
            if geometry
                .margin_inner_twips
                .saturating_add(geometry.margin_outer_twips)
                .saturating_add(section.gutter)
                >= geometry.width_twips
                || section.header_distance > geometry.height_twips
                || section.footer_distance > geometry.height_twips
            {
                return Err(CoreError::InvalidBook("invalid section spacing".into()));
            }
            previous = Some((section.index, section.end));
        }
        if self
            .sections
            .first()
            .is_some_and(|s| s.geometry != self.page_geometry)
            || self.sections.last().is_some_and(|s| s.end != count)
        {
            return Err(CoreError::InvalidBook(
                "section geometry or coverage differs from book".into(),
            ));
        }
        Ok(())
    }

    /// Rebase section offsets after selecting a subset. Running text belongs to its first block.
    pub fn select_sections(&mut self, source: &Self) {
        if source.sections.is_empty() {
            return;
        }
        let ids: std::collections::BTreeSet<_> = self
            .chapters
            .iter()
            .flat_map(|ch| &ch.blocks)
            .map(|b| b.id())
            .collect();
        let mut blocks = source.chapters.iter().flat_map(|ch| &ch.blocks);
        let mut start = 0;
        let mut kept = 0;
        self.sections.clear();
        for section in &source.sections {
            let mut owns = false;
            let before = kept;
            for (offset, block) in blocks
                .by_ref()
                .take(section.end.saturating_sub(start))
                .enumerate()
            {
                if ids.contains(block.id()) {
                    kept += 1;
                    owns |= offset == 0;
                }
            }
            start = section.end;
            if kept > before {
                let mut current = section.clone();
                current.end = kept;
                if !owns {
                    current.furniture = Furniture::default();
                    // A slice beginning partway through a section has no
                    // proven original page number. Do not restart it as if it
                    // contained the authored first block; keep only format.
                    if let Some(mut numbering) = current.page_numbering {
                        numbering.start = None;
                        current.page_numbering = (!numbering.is_default()).then_some(numbering);
                    }
                }
                self.sections.push(current);
            }
        }
        if let Some(first) = self.sections.first() {
            self.page_geometry = first.geometry;
        }
    }
}
