use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use revayat_core::{BookDocument, base_of, plain_text, sha256_bytes};
use revayat_persian::{
    glossary::{self, Glossary},
    glossentry,
};
use serde::{Deserialize, Serialize};

use crate::{
    PipelineError,
    chunk::WorksheetUnit,
    error::io_error,
    units::{SourceUnit, source_units},
};

const MAX_INPUT: u64 = 1024 * 1024;
const MAX_NEIGHBORS: u8 = 3;
const EXCERPT_CHARS: usize = 160;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromptOptions {
    pub glossary: Option<PathBuf>,
    pub voice: Option<PathBuf>,
    pub neighbors: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PromptFile {
    path: PathBuf,
    sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptBinding {
    glossary: Option<PromptFile>,
    voice: Option<PromptFile>,
    neighbors: u8,
}

impl PromptBinding {
    pub(crate) fn glossary_input(&self) -> Option<&Path> {
        self.glossary.as_ref().map(|file| file.path.as_path())
    }
}

fn read(path: &Path, kind: &'static str) -> Result<(PromptFile, String), PipelineError> {
    let path = path
        .canonicalize()
        .map_err(|error| io_error(kind, path, error))?;
    let file = File::open(&path).map_err(|error| io_error(kind, &path, error))?;
    if !file
        .metadata()
        .map_err(|error| io_error(kind, &path, error))?
        .is_file()
    {
        return Err(PipelineError::Workflow(format!("{kind}: expected a file")));
    }
    let mut bytes = Vec::new();
    file.take(MAX_INPUT + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| io_error(kind, &path, error))?;
    if bytes.len() as u64 > MAX_INPUT {
        return Err(PipelineError::Budget(format!(
            "{kind} exceeds the input size limit"
        )));
    }
    let sha256 = sha256_bytes(&bytes);
    let text = String::from_utf8(bytes)
        .map_err(|_| PipelineError::Workflow(format!("{kind} must be UTF-8")))?;
    Ok((PromptFile { path, sha256 }, text))
}

pub(crate) struct PromptSource {
    pub binding: Option<PromptBinding>,
    pub(crate) glossary: Option<Glossary>,
    voice: Option<String>,
    source_language: String,
    units: Vec<SourceUnit>,
    indices: BTreeMap<String, usize>,
}

impl PromptSource {
    pub fn build(book: &BookDocument, options: &PromptOptions) -> Result<Self, PipelineError> {
        if options.neighbors > MAX_NEIGHBORS {
            return Err(PipelineError::Budget(format!(
                "at most {MAX_NEIGHBORS} neighbors per side"
            )));
        }
        let glossary = options
            .glossary
            .as_deref()
            .map(|path| read(path, "read glossary"))
            .transpose()?;
        let voice = options
            .voice
            .as_deref()
            .map(|path| read(path, "read voice brief"))
            .transpose()?;
        let bound = options.neighbors != 0 || glossary.is_some() || voice.is_some();
        let binding = bound.then(|| PromptBinding {
            glossary: glossary.as_ref().map(|(file, _)| file.clone()),
            voice: voice.as_ref().map(|(file, _)| file.clone()),
            neighbors: options.neighbors,
        });
        let glossary = glossary
            .map(|(_, data)| {
                let mut parsed: Glossary = serde_json::from_str(&data).map_err(|_| {
                    PipelineError::Workflow("invalid worksheet glossary JSON".into())
                })?;
                if glossentry::validate(&parsed).is_err()
                    || !glossary::voice_problems(&parsed).is_empty()
                {
                    return Err(PipelineError::Workflow(
                        "invalid worksheet glossary policy or entries".into(),
                    ));
                }
                parsed.entries.retain(|entry| entry.locked);
                Ok(parsed)
            })
            .transpose()?;
        let units = if bound {
            source_units(book)?
        } else {
            Vec::new()
        };
        let indices = units
            .iter()
            .enumerate()
            .map(|(index, unit)| (unit.id.clone(), index))
            .collect();
        Ok(Self {
            binding,
            glossary,
            voice: voice.map(|(_, text)| text),
            source_language: book.language.clone(),
            units,
            indices,
        })
    }

    pub fn reopen(
        book: &BookDocument,
        binding: Option<&PromptBinding>,
    ) -> Result<Self, PipelineError> {
        let options = binding.map_or_else(PromptOptions::default, |binding| PromptOptions {
            glossary: binding.glossary.as_ref().map(|file| file.path.clone()),
            voice: binding.voice.as_ref().map(|file| file.path.clone()),
            neighbors: binding.neighbors,
        });
        let source = Self::build(book, &options)?;
        if source.binding.as_ref() != binding {
            return Err(PipelineError::Workflow(
                "worksheet glossary, voice, or context options changed".into(),
            ));
        }
        Ok(source)
    }

    fn index(&self, id: &str) -> Option<usize> {
        self.indices
            .get(id)
            .or_else(|| self.indices.get(base_of(id)))
            .copied()
    }

    fn neighbors(&self, owned: &[usize]) -> (Vec<usize>, Vec<usize>) {
        let (Some(first), Some(last)) = (owned.iter().min(), owned.iter().max()) else {
            return (Vec::new(), Vec::new());
        };
        let allowance = self
            .binding
            .as_ref()
            .map_or(0, |binding| usize::from(binding.neighbors));
        let before = (0..*first)
            .rev()
            .filter(|&i| self.units[i].eligible())
            .take(allowance)
            .collect::<Vec<_>>();
        let after = (last + 1..self.units.len())
            .filter(|&i| self.units[i].eligible())
            .take(allowance)
            .collect();
        (before.into_iter().rev().collect(), after)
    }

    pub fn frame(&self, units: &[WorksheetUnit]) -> Result<Option<String>, PipelineError> {
        let Some(binding) = &self.binding else {
            return Ok(None);
        };
        let owned = units
            .iter()
            .filter_map(|unit| self.index(&unit.id))
            .collect::<Vec<_>>();
        let (before, after) = self.neighbors(&owned);
        let excerpt = |index: usize, tail: bool| {
            let unit = &self.units[index];
            let text = plain_text(&unit.text);
            let skip = if tail {
                text.chars().count().saturating_sub(EXCERPT_CHARS)
            } else {
                0
            };
            (
                &unit.id,
                text.chars()
                    .skip(skip)
                    .take(EXCERPT_CHARS)
                    .collect::<String>(),
            )
        };
        let before = before
            .into_iter()
            .map(|index| excerpt(index, true))
            .collect::<Vec<_>>();
        let after = after
            .into_iter()
            .map(|index| excerpt(index, false))
            .collect::<Vec<_>>();
        let (terms, voices) = if let Some(glossary) = &self.glossary {
            let mut text = String::new();
            let owned = owned.into_iter().collect::<BTreeSet<_>>();
            for &index in &owned {
                text.push_str(&self.units[index].text);
                text.push('\n');
            }
            for (_, excerpt) in before.iter().chain(&after) {
                text.push_str(excerpt);
                text.push('\n');
            }
            let prose = glossary::prose_of(&text).map_err(|_| {
                PipelineError::Workflow("cannot select worksheet glossary terms".into())
            })?;
            let entries = glossary::entries_for_source(glossary, &prose, 0, &self.source_language);
            let ids = owned
                .into_iter()
                .map(|index| self.units[index].id.as_str())
                .collect::<Vec<_>>();
            let mut terms = glossary::render_term_table(&entries, &glossary.policy, &ids);
            let ambiguous = glossary::ambiguous_source_terms(
                glossary,
                &text,
                &self.source_language,
            )
            .map_err(|_| {
                PipelineError::Workflow("cannot review ambiguous worksheet glossary terms".into())
            })?;
            if !ambiguous.is_empty() {
                if !terms.is_empty() {
                    terms.push_str("\n\n");
                }
                terms.push_str("Check these ambiguous source terms in context. ");
                terms.push_str(&ambiguous.join(", "));
            }
            (
                terms,
                glossary::render_source_voice_cards(glossary, &text, &self.source_language)
                    .map_err(|_| {
                        PipelineError::Workflow("cannot select worksheet voice cards".into())
                    })?,
            )
        } else {
            (String::new(), String::new())
        };
        let data = serde_json::json!({
            "glossary_sha256": binding.glossary.as_ref().map(|file| file.sha256.as_str()),
            "voice_sha256": binding.voice.as_ref().map(|file| file.sha256.as_str()),
            "neighbors_per_side": binding.neighbors,
            "book_voice": self.glossary.as_ref().map(|glossary| glossary.policy.book_voice.as_str()),
            "terms": terms, "voice_cards": voices, "voice_brief": self.voice,
            "before": before, "after": after,
        });
        Ok(Some(serde_json::to_string(&data)?))
    }

    pub fn neighbor_ids(&self, units: &[WorksheetUnit]) -> Vec<&str> {
        let owned = units
            .iter()
            .filter_map(|unit| self.index(&unit.id))
            .collect::<Vec<_>>();
        let (before, after) = self.neighbors(&owned);
        before
            .into_iter()
            .chain(after)
            .map(|i| self.units[i].id.as_str())
            .collect()
    }
}
