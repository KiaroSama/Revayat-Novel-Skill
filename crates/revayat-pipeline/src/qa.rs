use std::{collections::BTreeMap, path::Path};

use revayat_core::{
    BookDocument, Report, RunState, Severity, SignoffState, has_persian, layout::non_prose,
    load_book, prose, published_digest, sha256_file, strip_bidi_controls,
};
use serde::Serialize;

use crate::{
    PipelineError,
    editorial::{glossary_findings, original_inventory},
    pages::check_signoff,
    units::{check_preservation, source_units},
};

#[derive(Debug, Clone, Serialize)]
pub struct QaReport {
    pub report: Report,
    pub signoff: Option<SignoffState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
}

impl QaReport {
    pub fn ok(&self) -> bool {
        self.report
            .findings
            .iter()
            .all(|finding| finding.severity != Severity::Error)
    }
}

fn has_persian_prose(text: &str) -> bool {
    non_prose(text).is_none()
        && text
            .split_whitespace()
            .any(|word| non_prose(word).is_none() && has_persian(word))
}

fn check_source_copy(report: &mut Report, id: &str, source: &str, target: &str, language: &str) {
    let source = strip_bidi_controls(source);
    let target = strip_bidi_controls(target);
    let words = source.split_whitespace();
    if source.trim().is_empty() || !words.clone().eq(target.split_whitespace()) {
        return;
    }

    let primary = language
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let (severity, code, detail) = if !has_persian_prose(&source) {
        (
            Severity::Error,
            "copied-source",
            "The translation matches non-Persian source text",
        )
    } else if matches!(primary.as_str(), "fa" | "fas" | "per" | "pes" | "prs") {
        return;
    } else if words.count() == 1 {
        (
            Severity::Warning,
            "possible-copied-name",
            "A shared spelling may be a name. Review it in context.",
        )
    } else if matches!(primary.as_str(), "" | "und" | "mul" | "zxx" | "unknown") {
        (
            Severity::Error,
            "copied-source-language-undecided",
            "The prose matches the source. Confirm the source language and review the translation.",
        )
    } else {
        (
            Severity::Error,
            "copied-source",
            "The prose matches the declared foreign-language source. Review the translation.",
        )
    };
    report.add(severity, code, id, detail);
}

pub fn qa_check(book: &BookDocument) -> QaReport {
    let mut report = Report::default();
    if let Err(error) = book.validate() {
        report.add(Severity::Error, "invalid-book", "book", error.to_string());
    }
    report.findings.extend(revayat_core::check_note_graph(book));
    report.count("chapters", book.chapters.len());
    report.count("assets", book.assets.len());
    if book.chapters.is_empty() {
        report.add(
            Severity::Error,
            "empty-book",
            "book",
            "No chapters to deliver",
        );
    }
    for asset in &book.assets {
        if !asset.original_bytes_preserved {
            report.add(
                Severity::Error,
                "asset-not-preserved",
                &asset.id,
                "The record does not attest to the original bytes",
            );
        }
    }
    match source_units(book) {
        Ok(units) => {
            report.count("units", units.len());
            if !units
                .iter()
                .any(|unit| has_persian_prose(&prose(&unit.text)))
            {
                report.add(
                    Severity::Error,
                    "untranslated-book",
                    "book",
                    "No Persian prose was found",
                );
            }
            for unit in units {
                let prose = prose(&unit.text);
                if unit.kind == revayat_core::PublishedKind::Title && prose.trim().is_empty() {
                    report.add(
                        Severity::Error,
                        "missing-title",
                        &unit.id,
                        "The book title is empty",
                    );
                } else if unit.eligible()
                    && non_prose(&prose).is_none()
                    && !has_persian_prose(&prose)
                    && prose.split_whitespace().count() >= 2
                {
                    report.add(
                        Severity::Error,
                        "untranslated-unit",
                        &unit.id,
                        "Text has no Persian letters",
                    );
                }
                for mut finding in revayat_core::check_bidi_isolation(&prose) {
                    finding.unit = unit.id.clone();
                    report.findings.push(finding);
                }
            }
        }
        Err(error) => report.add(Severity::Error, "invalid-units", "book", error.to_string()),
    }
    QaReport {
        report,
        signoff: None,
        revision: None,
    }
}

pub fn qa_work_dir(work: &Path) -> Result<QaReport, PipelineError> {
    let book = load_book(work.join(revayat_core::BOOK_FILENAME))?;
    let mut qa = qa_content(work, &book)?;
    let revision = published_digest(&book)?;
    let signoff = check_signoff(work, &book, &RunState::load(work)?, &revision);
    qa.revision = Some(revision);
    if signoff != SignoffState::Approved {
        qa.report.add(
            Severity::Error,
            "incomplete-signoff",
            "book",
            format!("{signoff:?}"),
        );
    }
    qa.signoff = Some(signoff);
    Ok(qa)
}

pub(crate) fn qa_content(work: &Path, book: &BookDocument) -> Result<QaReport, PipelineError> {
    let mut qa = qa_check(book);
    if book.source_format == revayat_core::SourceFormat::Pdf
        && book
            .assets
            .iter()
            .any(|asset| !asset.original_bytes_preserved)
    {
        match revayat_ingest::verify_pdf_derivations(work, book) {
            Ok(verified) => qa.report.findings.retain(|finding| {
                finding.code != "asset-not-preserved" || !verified.contains(finding.unit.as_str())
            }),
            Err(_) => qa.report.add(Severity::Error, "invalid-image-derivation", "book", "Image derivatives could not be verified against the retained PDF and current review"),
        }
    }
    let originals = original_inventory(work)?;
    let live = source_units(book)?;
    let live: BTreeMap<_, _> = live.iter().map(|unit| (unit.id.as_str(), unit)).collect();
    if originals.units.is_empty() {
        qa.report.add(
            Severity::Error,
            "unknown-source-coverage",
            "book",
            "No source worksheets are available to check coverage",
        );
    }
    for (binding, ids) in &originals.prompts {
        let Some(glossary) = crate::prompt::PromptSource::reopen(book, Some(binding))?.glossary
        else {
            continue;
        };
        let source = originals
            .units
            .iter()
            .filter(|(id, _)| ids.contains(*id))
            .map(|(id, text)| (id.clone(), text.clone()))
            .collect();
        for finding in glossary_findings(book, &source, &glossary)? {
            qa.report
                .add(Severity::Error, "worksheet-glossary", "book", finding);
        }
    }
    for (id, before) in originals.units {
        #[cfg(test)]
        QA_LOOKUPS.with(|count| count.set(count.get() + 1));
        let Some(after) = live.get(id.as_str()) else {
            qa.report.add(
                Severity::Error,
                "missing-unit",
                id,
                "The source unit is no longer in the book",
            );
            continue;
        };
        if let Err(error) = check_preservation(&id, &before, &after.text) {
            qa.report.add(
                Severity::Error,
                "translation-structure",
                &id,
                error.to_string(),
            );
        }
        let source_prose = prose(&before);
        let target_prose = prose(&after.text);
        if let Some(kind) = non_prose(&source_prose) {
            if !kind.preserves(&source_prose, &target_prose) {
                qa.report.add(
                    Severity::Error,
                    "nonprose-changed",
                    &id,
                    "The number or protected identifier differs from the source",
                );
            }
        } else {
            check_source_copy(
                &mut qa.report,
                &id,
                &source_prose,
                &target_prose,
                &book.language,
            );
        }
    }
    for asset in &book.assets {
        let path = work.join("assets").join(&asset.rel_path);
        if !sha256_file(&path).is_ok_and(|hash| hash == asset.sha256) {
            qa.report.add(
                Severity::Error,
                "asset-byte-mismatch",
                &asset.id,
                "Original asset bytes are missing or differ",
            );
        }
    }
    Ok(qa)
}

#[cfg(test)]
thread_local! {
    static QA_LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod index_tests {
    use super::*;
    use revayat_core::{Block, Chapter, SourceFormat, TextRun, save_book, sha256_bytes};

    #[test]
    fn qa_index_counts_one_lookup_per_original() -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = temp.path();
        let mut book =
            BookDocument::new(SourceFormat::Text, sha256_bytes(b"fixture"), "Book", "en");
        book.chapters.push(Chapter {
            id: "chapter".into(),
            index: 1,
            blocks: (0..20)
                .map(|index| Block::Heading {
                    page_break_before: None,
                    id: format!("unit{index:02}"),
                    level: 1,
                    runs: vec![TextRun {
                        text: "An original heading.".into(),
                        ..Default::default()
                    }],
                })
                .collect(),
            ..Default::default()
        });
        save_book(work.join("book.json"), &book)?;
        crate::chunk::build_worksheets(&book, &work.join("chunks"), Default::default())?;
        let expected = original_inventory(work)?.units.len();
        assert_eq!(expected, 21);
        QA_LOOKUPS.with(|count| count.set(0));
        qa_content(work, &book)?;
        assert_eq!(QA_LOOKUPS.with(std::cell::Cell::get), expected);
        Ok(())
    }
}
