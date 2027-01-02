use regex::{Regex, RegexSet};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::LazyLock};

const IDIOMS: &str = include_str!("../../../skills/persian/scripts/data/idioms.tsv");
const GLOSSARY: &str = include_str!("../../../skills/persian/scripts/data/glossary.tsv");
const PYTHON_WORD: &str = r"\pL\pN_";

struct CompiledBank {
    rows: Vec<Entry>,
    en_set: Result<RegexSet, regex::Error>,
    fa_terms: Vec<String>,
}

impl CompiledBank {
    fn load(raw: &str) -> Self {
        let rows = parse_tsv(raw);
        let patterns: Vec<String> = rows.iter().map(|row| en_pattern_source(&row.en)).collect();
        let en_set = RegexSet::new(patterns);
        let fa_terms = rows
            .iter()
            .map(|row| {
                row.fa
                    .split_once('/')
                    .map_or(row.fa.as_str(), |(first, _)| first)
                    .trim_matches(space)
                    .to_owned()
            })
            .collect();
        Self {
            rows,
            en_set,
            fa_terms,
        }
    }

    fn match_en(&self, text: &str) -> Result<Vec<Entry>, regex::Error> {
        let set = self.en_set.as_ref().map_err(Clone::clone)?;
        let mut seen = HashSet::new();
        Ok(set
            .matches(text)
            .into_iter()
            .filter_map(|idx| {
                let row = self.rows.get(idx)?;
                seen.insert(row.en.as_str()).then(|| row.clone())
            })
            .collect())
    }

    fn match_fa(&self, text: &str) -> Vec<Entry> {
        let mut seen = HashSet::new();
        self.rows
            .iter()
            .zip(&self.fa_terms)
            .filter_map(|(row, fa)| {
                if !row.fa.is_empty() && text.contains(fa.as_str()) && seen.insert(row.en.as_str())
                {
                    Some(row.clone())
                } else {
                    None
                }
            })
            .collect()
    }
}

static IDIOM_BANK: LazyLock<CompiledBank> = LazyLock::new(|| CompiledBank::load(IDIOMS));
static GLOSSARY_BANK: LazyLock<CompiledBank> = LazyLock::new(|| CompiledBank::load(GLOSSARY));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    EnglishToPersian,
    PersianToEnglish,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Entry {
    pub en: String,
    pub fa: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Brief {
    pub idioms: Vec<Entry>,
    pub glossary: Vec<Entry>,
}

fn space(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}')
}

pub fn parse_tsv(raw: &str) -> Vec<Entry> {
    raw.split(['\r', '\n'])
        .filter_map(|line| {
            if line.trim_start_matches(space).starts_with('#') {
                return None;
            }
            let mut fields = line.split('\t').map(|part| part.trim_matches(space));
            let en = fields.next().filter(|s| !s.is_empty())?;
            let fa = fields.next().filter(|s| !s.is_empty())?;
            Some(Entry {
                en: en.into(),
                fa: fa.into(),
                note: fields.next().unwrap_or_default().into(),
            })
        })
        .collect()
}

fn en_pattern_source(phrase: &str) -> String {
    let words: Vec<_> = phrase.split(space).filter(|s| !s.is_empty()).collect();
    let last = words.last().copied().unwrap_or_default();
    let uppercase = last.chars().any(char::is_uppercase) && !last.chars().any(char::is_lowercase);
    let phrase = words
        .iter()
        .map(|word| regex::escape(word))
        .collect::<Vec<_>>()
        .join(r"[\s\x1c-\x1f]+");
    let inflection = if last.chars().count() > 2 && !uppercase {
        "(?:es|s|ed|ing|d)?"
    } else {
        ""
    };
    let flags = if uppercase { "" } else { "(?i)" };
    format!("{flags}(?:^|[^{PYTHON_WORD}])(?:{phrase}{inflection})(?:$|[^{PYTHON_WORD}])")
}

pub fn en_pattern(phrase: &str) -> Result<Regex, regex::Error> {
    Regex::new(&en_pattern_source(phrase))
}

pub fn dedup<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Vec<&'a Entry> {
    let mut seen = HashSet::new();
    entries
        .into_iter()
        .filter(|row| seen.insert(row.en.as_str()))
        .collect()
}

pub fn find_en<'a>(rows: &'a [Entry], text: &str) -> Result<Vec<&'a Entry>, regex::Error> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let set = RegexSet::new(rows.iter().map(|row| en_pattern_source(&row.en)))?;
    Ok(dedup(
        set.matches(text)
            .into_iter()
            .filter_map(|idx| rows.get(idx)),
    ))
}

pub fn find_fa<'a>(rows: &'a [Entry], text: &str) -> Vec<&'a Entry> {
    dedup(rows.iter().filter(|row| {
        let fa = row
            .fa
            .split_once('/')
            .map_or(row.fa.as_str(), |(first, _)| first);
        !row.fa.is_empty() && text.contains(fa.trim_matches(space))
    }))
}

pub fn brief(text: &str, direction: Direction) -> Result<Brief, regex::Error> {
    let match_bank = |bank: &CompiledBank| match direction {
        Direction::EnglishToPersian => bank.match_en(text),
        Direction::PersianToEnglish => Ok(bank.match_fa(text)),
    };
    Ok(Brief {
        idioms: match_bank(&IDIOM_BANK)?,
        glossary: match_bank(&GLOSSARY_BANK)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bundled_banks_in_utf8() {
        assert!(!parse_tsv(IDIOMS).is_empty());
        assert!(
            parse_tsv(GLOSSARY)
                .iter()
                .any(|entry| entry.fa.contains('ی'))
        );
    }

    #[test]
    fn cached_regex_set_matches_per_row_lookup_exactly() -> Result<(), regex::Error> {
        let sample =
            "It was raining cats and dogs when he decided to break the ice and bit the bullet.";
        let got = brief(sample, Direction::EnglishToPersian)?;
        let expected_idioms: Vec<Entry> = {
            let rows = parse_tsv(IDIOMS);
            let mut hits = Vec::new();
            for row in &rows {
                if en_pattern(&row.en)?.is_match(sample) {
                    hits.push(row);
                }
            }
            dedup(hits).into_iter().cloned().collect()
        };
        let expected_glossary: Vec<Entry> = {
            let rows = parse_tsv(GLOSSARY);
            let mut hits = Vec::new();
            for row in &rows {
                if en_pattern(&row.en)?.is_match(sample) {
                    hits.push(row);
                }
            }
            dedup(hits).into_iter().cloned().collect()
        };
        assert_eq!(got.idioms, expected_idioms);
        assert_eq!(got.glossary, expected_glossary);
        Ok(())
    }
}
