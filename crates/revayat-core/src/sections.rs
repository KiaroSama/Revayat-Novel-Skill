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

/// Explicit equal-width columns in a Word section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionColumns {
    pub count: u32,
    pub spacing_twips: u32,
    pub separator: bool,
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
    /// An authored page-level vertical alignment; absence preserves the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical_alignment: Option<SectionVerticalAlignment>,
    pub header_distance: u32,
    pub footer_distance: u32,
    pub gutter: u32,
    pub furniture: Furniture,
    /// Absent for older books and sections without explicit column properties.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<SectionColumns>,
}

impl Default for DocumentSection {
    fn default() -> Self {
        Self {
            index: 0,
            end: 0,
            page_numbering: None,
            geometry: PageGeometry::default(),
            kind: SectionKind::NextPage,
            vertical_alignment: None,
            header_distance: 720,
            footer_distance: 720,
            gutter: 0,
            furniture: Furniture::default(),
            columns: None,
        }
    }
}

/// Word section-level vertical alignment for page content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SectionVerticalAlignment {
    Top,
    Center,
    Both,
    Bottom,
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
            if let Some(columns) = section.columns {
                let available = u64::from(geometry.width_twips)
                    - u64::from(geometry.margin_inner_twips)
                    - u64::from(geometry.margin_outer_twips)
                    - u64::from(section.gutter);
                // Word supports 1–45 columns. Reserve at least one twip for
                // each text column after subtracting all inter-column gaps.
                if !(1..=45).contains(&columns.count)
                    || u64::from(columns.count)
                        + u64::from(columns.count.saturating_sub(1))
                            * u64::from(columns.spacing_twips)
                        > available
                {
                    return Err(CoreError::InvalidBook("invalid section columns".into()));
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_section_json_serializes_identically_without_columns() -> Result<(), serde_json::Error> {
        let old = concat!(
            "{\"index\":0,\"end\":0,\"geometry\":{",
            "\"width_twips\":9354,\"height_twips\":13323,",
            "\"margin_top_twips\":1240,\"margin_bottom_twips\":1240,",
            "\"margin_inner_twips\":1240,\"margin_outer_twips\":1000,",
            "\"orientation\":\"portrait\"},\"kind\":\"nextPage\",",
            "\"header_distance\":720,\"footer_distance\":720,\"gutter\":0,",
            "\"furniture\":{\"header\":null,\"footer\":null,",
            "\"header_page\":false,\"footer_page\":false}}"
        );
        let section: DocumentSection = serde_json::from_str(old)?;
        assert_eq!(section, DocumentSection::default());
        assert_eq!(serde_json::to_string(&section)?, old);
        Ok(())
    }

    #[test]
    fn column_validation_preserves_geometry() -> Result<(), serde_json::Error> {
        let mut book = BookDocument::new(
            crate::SourceFormat::Docx,
            crate::sha256_bytes(b"synthetic columns"),
            "",
            "fa",
        );
        book.sections.push(DocumentSection {
            columns: Some(SectionColumns {
                count: 2,
                spacing_twips: 360,
                separator: true,
            }),
            ..Default::default()
        });
        assert!(book.validate_sections().is_ok());
        let encoded = serde_json::to_string(&book.sections[0])?;
        let decoded: DocumentSection = serde_json::from_str(&encoded)?;
        assert_eq!(decoded, book.sections[0]);
        for (count, spacing) in [(0, 0), (46, 0), (2, u32::MAX), (45, 1000)] {
            book.sections[0].columns = Some(SectionColumns {
                count,
                spacing_twips: spacing,
                separator: false,
            });
            assert!(book.validate_sections().is_err());
        }
        Ok(())
    }
}
