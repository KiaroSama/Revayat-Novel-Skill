use std::collections::{BTreeMap, BTreeSet};

use revayat_core::{Block, BookDocument, TextRun, published_digest, sha256_bytes};
use serde::{Deserialize, Serialize};

use crate::{OoxmlError, opc::escape};

#[cfg(test)]
#[path = "profile/tests.rs"]
mod tests;

pub const FONT_PROFILE_FILENAME: &str = "font-profile.json";
pub const FONT_PROFILE_PART: &str = "customXml/revayat-font-profile.xml";
const SCHEMA: &str = "revayat-novel/font-profile@1";
const FONT_PACK: &str = "Vazirmatn-33.003-OFL-1.1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontRole {
    Title,
    ChapterOpening,
    Body,
    Spoken,
    Thought,
    Credits,
    Linked,
}

impl FontRole {
    const ALL: [Self; 7] = [
        Self::Title,
        Self::ChapterOpening,
        Self::Body,
        Self::Spoken,
        Self::Thought,
        Self::Credits,
        Self::Linked,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::ChapterOpening => "chapter_opening",
            Self::Body => "body",
            Self::Spoken => "spoken",
            Self::Thought => "thought",
            Self::Credits => "credits",
            Self::Linked => "linked",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Alignment {
    Start,
    Center,
}

impl Alignment {
    fn word(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Face {
    Light,
    Regular,
    Medium,
    Bold,
}

impl Face {
    fn family(self) -> &'static str {
        match self {
            Self::Light => "Vazirmatn Light",
            Self::Regular | Self::Bold => "Vazirmatn",
            Self::Medium => "Vazirmatn Medium",
        }
    }

    fn postscript(self) -> &'static str {
        match self {
            Self::Light => "Vazirmatn-Light",
            Self::Regular => "Vazirmatn-Regular",
            Self::Medium => "Vazirmatn-Medium",
            Self::Bold => "Vazirmatn-Bold",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceRole {
    evidence: String,
    family: Option<String>,
    size_half_points: Option<u16>,
    weight: Option<u16>,
    italic: Option<bool>,
    alignment: Option<Alignment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Role {
    source: SourceRole,
    face: Face,
    size_half_points: u16,
    italic: bool,
    alignment: Alignment,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FontProfile {
    schema: String,
    revision: String,
    font_pack: String,
    roles: BTreeMap<FontRole, Role>,
    #[serde(default)]
    blocks: BTreeMap<String, FontRole>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProfileRun {
    face: Face,
    pub(crate) half_points: u16,
    pub(crate) italic: bool,
}

impl ProfileRun {
    pub(crate) fn family(self) -> &'static str {
        self.face.family()
    }

    pub(crate) fn bold(self) -> bool {
        self.face == Face::Bold
    }
}

impl FontProfile {
    pub fn validate(&self, book: &BookDocument) -> Result<(), OoxmlError> {
        if self.schema != SCHEMA || self.font_pack != FONT_PACK {
            return Err(OoxmlError::Unsupported(
                "font profile requires the recognized version and licensed Vazirmatn pack".into(),
            ));
        }
        let revision = published_digest(book)?;
        if self.revision != revision {
            return Err(OoxmlError::Unsupported(format!(
                "font profile revision differs from Book IR ({revision})"
            )));
        }
        for key in FontRole::ALL {
            let role = self.roles.get(&key).ok_or_else(|| {
                OoxmlError::Unsupported(format!("font profile lacks the {} role", key.key()))
            })?;
            if !(14..=144).contains(&role.size_half_points)
                || role.source.evidence.trim().is_empty()
                || role.source.evidence.len() > 512
                || role.source.family.as_ref().is_some_and(|f| f.len() > 128)
            {
                return Err(OoxmlError::Unsupported(format!(
                    "invalid size or source evidence for the {} role",
                    key.key()
                )));
            }
            if role.alignment == Alignment::Center
                && !matches!(
                    key,
                    FontRole::Title | FontRole::ChapterOpening | FontRole::Credits
                )
            {
                return Err(OoxmlError::Unsupported(format!(
                    "center alignment is outside the {} role",
                    key.key()
                )));
            }
        }
        let mut ids = BTreeSet::new();
        walk_blocks(book, |block| {
            if !block.runs().is_empty() {
                ids.insert(block.id());
            }
        });
        if self.blocks.keys().any(|id| !ids.contains(id.as_str())) {
            return Err(OoxmlError::Unsupported(
                "font profile assigns an absent or non-text block".into(),
            ));
        }
        Ok(())
    }

    pub fn digest(&self) -> String {
        // Sorted typed fields and XML escaping give the profile identity an unambiguous order.
        let mut identity = format!(
            "<profile schema=\"{}\" revision=\"{}\" pack=\"{}\">",
            escape(&self.schema),
            escape(&self.revision),
            escape(&self.font_pack)
        );
        for (key, role) in &self.roles {
            use std::fmt::Write as _;
            let source = &role.source;
            let _ = write!(
                identity,
                "<role key=\"{}\" face=\"{}\" half-points=\"{}\" italic=\"{}\" alignment=\"{}\" source-family=\"{}\" source-size=\"{}\" source-weight=\"{}\" source-italic=\"{}\" source-alignment=\"{}\">{}</role>",
                key.key(),
                role.face.postscript(),
                role.size_half_points,
                role.italic,
                role.alignment.word(),
                escape(source.family.as_deref().unwrap_or_default()),
                source
                    .size_half_points
                    .map(|n| n.to_string())
                    .unwrap_or_default(),
                source.weight.map(|n| n.to_string()).unwrap_or_default(),
                source
                    .italic
                    .map(|b| if b { "true" } else { "false" })
                    .unwrap_or_default(),
                source.alignment.map(Alignment::word).unwrap_or_default(),
                escape(&source.evidence)
            );
        }
        for (id, role) in &self.blocks {
            use std::fmt::Write as _;
            let _ = write!(
                identity,
                "<assign block=\"{}\" role=\"{}\"/>",
                escape(id),
                role.key()
            );
        }
        identity.push_str("</profile>");
        format!("font1:{}", sha256_bytes(identity.as_bytes()))
    }

    pub(crate) fn stamp(&self) -> String {
        format!(
            r#"<revayat-font-profile schema="{SCHEMA}" digest="{}"/>"#,
            self.digest()
        )
    }

    pub(crate) fn block_role(&self, block: &Block) -> FontRole {
        self.blocks
            .get(block.id())
            .copied()
            .unwrap_or(if matches!(block, Block::Heading { .. }) {
                FontRole::ChapterOpening
            } else {
                FontRole::Body
            })
    }

    pub(crate) fn alignment(&self, role: FontRole) -> &'static str {
        self.roles[&role].alignment.word()
    }

    pub(crate) fn run(&self, role: FontRole, text: &TextRun) -> ProfileRun {
        let role = &self.roles[&Self::text_role(role, text)];
        ProfileRun {
            face: if text.bold { Face::Bold } else { role.face },
            half_points: role.size_half_points,
            italic: text.italic || role.italic,
        }
    }

    fn text_role(role: FontRole, text: &TextRun) -> FontRole {
        if text.hyperlink.is_some() {
            FontRole::Linked
        } else {
            role
        }
    }

    pub fn used_roles(&self, book: &BookDocument) -> Result<BTreeSet<FontRole>, OoxmlError> {
        self.validate(book)?;
        let mut roles = BTreeSet::new();
        if !book.title.trim().is_empty() {
            roles.insert(FontRole::Title);
        }
        walk_blocks(book, |block| {
            for run in block
                .runs()
                .iter()
                .filter(|run| !run.text.trim().is_empty())
            {
                roles.insert(Self::text_role(self.block_role(block), run));
            }
        });
        Ok(roles)
    }

    pub fn required_pdf_faces(
        &self,
        book: &BookDocument,
    ) -> Result<BTreeSet<&'static str>, OoxmlError> {
        self.validate(book)?;
        let mut faces = BTreeSet::new();
        if !book.title.trim().is_empty() {
            faces.insert(self.roles[&FontRole::Title].face.postscript());
        }
        walk_blocks(book, |block| {
            for run in block
                .runs()
                .iter()
                .filter(|run| !run.text.trim().is_empty())
            {
                faces.insert(self.run(self.block_role(block), run).face.postscript());
            }
        });
        Ok(faces)
    }
}

pub(crate) fn licensed_family(family: &str) -> bool {
    ["Vazirmatn", "Vazirmatn Light", "Vazirmatn Medium"].contains(&family)
}

fn walk_blocks<'a>(book: &'a BookDocument, mut visit: impl FnMut(&'a Block)) {
    fn walk<'a>(blocks: &'a [Block], visit: &mut impl FnMut(&'a Block)) {
        for block in blocks {
            visit(block);
            if let Block::Table { rows, .. } = block {
                for cell in rows.iter().flat_map(|row| &row.cells) {
                    walk(&cell.blocks, visit);
                }
            }
        }
    }
    for chapter in &book.chapters {
        walk(&chapter.blocks, &mut visit);
    }
    for note in &book.footnotes {
        walk(&note.blocks, &mut visit);
    }
}
