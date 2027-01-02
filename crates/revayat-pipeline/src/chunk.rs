use std::{collections::BTreeSet, fmt::Write as _, path::Path};

use revayat_core::{
    BookDocument, InlineSpan, PublishedKind, published_digest, render_spans, sha256_bytes,
    split_text,
};
use serde::{Deserialize, Serialize};

use crate::{
    PipelineError,
    prompt::{PromptBinding, PromptOptions, PromptSource},
    storage,
    units::{SourceUnit, safe_id, source_units},
};

mod binding;
pub(crate) use binding::lock_work_chunks;
pub use binding::{build_work_worksheets, resolve_chunk_dir};

pub const MANIFEST_FILENAME: &str = "manifest.json";
pub const CHUNKS_DIR: &str = "chunks";
const SOURCE_FILENAME: &str = "source.json";
const CONTEXT_HEADER: &str = "<!-- revayat-novel: read-only context JSON follows -->";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChunkBudget {
    pub max_chars: usize,
    pub max_tokens: usize,
}

impl Default for ChunkBudget {
    fn default() -> Self {
        Self {
            max_chars: 6_000,
            max_tokens: 3_000,
        }
    }
}

impl ChunkBudget {
    fn check(self) -> Result<(), PipelineError> {
        if self.max_chars == 0 || self.max_tokens == 0 {
            return Err(PipelineError::Budget("limits must be positive".into()));
        }
        Ok(())
    }
    fn fits(self, chars: usize, tokens: usize) -> bool {
        chars <= self.max_chars && tokens <= self.max_tokens
    }
}

pub fn estimate_tokens(text: &str) -> usize {
    // shortcut: this is a byte/word estimate, use an exact tokenizer if a model requires one.
    text.len().div_ceil(4).max(text.split_whitespace().count())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorksheetUnit {
    pub id: String,
    pub kind: PublishedKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Worksheet {
    pub id: String,
    pub request: String,
    pub units: Vec<WorksheetUnit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
}

impl Worksheet {
    pub fn reply_filename(&self) -> String {
        format!("out_{}.md", self.id)
    }

    pub fn to_markdown(&self) -> String {
        let cap = 128
            + self.context.as_ref().map_or(0, |c| c.len() + 32)
            + self
                .units
                .iter()
                .map(|u| u.id.len() + u.text.len() + 16)
                .sum::<usize>();
        let mut out = String::with_capacity(cap);
        let _ = writeln!(
            out,
            "<!-- revayat-novel: request {} {} -->",
            self.id, self.request
        );
        if let Some(context) = &self.context {
            let _ = writeln!(out, "{CONTEXT_HEADER}\n{context}");
        }
        for unit in &self.units {
            let _ = writeln!(out, "@@ {} {}", unit.id, kind_name(unit.kind));
            for line in unit.text.split('\n') {
                if control(line) {
                    out.push('\\');
                }
                out.push_str(line);
                out.push('\n');
            }
        }
        out
    }

    pub fn from_markdown(text: &str) -> Result<Self, PipelineError> {
        let mut lines = text
            .split_terminator('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .peekable();
        let Some(header) = lines
            .next()
            .and_then(|line| line.strip_prefix("<!-- revayat-novel: request "))
            .and_then(|line| line.strip_suffix(" -->"))
        else {
            return Err(PipelineError::Worksheet(
                "missing worksheet request header".into(),
            ));
        };
        let Some((id, request)) = header.split_once(' ') else {
            return Err(PipelineError::Worksheet(
                "invalid worksheet request header".into(),
            ));
        };
        if !revayat_core::is_safe_filename(id)
            || !["sheet1:", "sheet2:", "sheet3:"]
                .iter()
                .any(|prefix| request.starts_with(prefix))
        {
            return Err(PipelineError::Worksheet(
                "invalid worksheet identity".into(),
            ));
        }
        let context = if lines.next_if_eq(&CONTEXT_HEADER).is_some() {
            let context = lines.next().ok_or_else(|| {
                PipelineError::Worksheet("invalid read-only context frame".into())
            })?;
            if request.starts_with("sheet1:")
                || !serde_json::from_str::<serde_json::Value>(context)
                    .is_ok_and(|value| value.is_object())
            {
                return Err(PipelineError::Worksheet(
                    "invalid read-only context frame".into(),
                ));
            }
            Some(context.into())
        } else {
            None
        };
        let mut units = Vec::<WorksheetUnit>::new();
        let mut seen = BTreeSet::new();
        let mut payload = Vec::new();
        for line in lines {
            if let Some(header) = line.strip_prefix("@@ ") {
                if let Some(unit) = units.last_mut() {
                    unit.text = payload.join("\n");
                    payload.clear();
                }
                let Some((id, kind)) = header.split_once(' ') else {
                    return Err(PipelineError::Worksheet("invalid unit header".into()));
                };
                if !safe_id(id) {
                    return Err(PipelineError::Worksheet(format!("invalid unit ID {id}")));
                }
                if !seen.insert(id) {
                    return Err(PipelineError::Duplicate(id.into()));
                }
                units.push(WorksheetUnit {
                    id: id.into(),
                    kind: parse_kind(kind)?,
                    text: String::new(),
                });
            } else if units.is_empty() || line.starts_with("<!-- revayat-novel:") {
                return Err(PipelineError::Worksheet(
                    "unexpected text outside a worksheet unit".into(),
                ));
            } else {
                payload.push(
                    line.strip_prefix('\\')
                        .filter(|line| control(line))
                        .unwrap_or(line),
                );
            }
        }
        if let Some(unit) = units.last_mut() {
            unit.text = payload.join("\n");
        }
        Ok(Self {
            id: id.into(),
            request: request.into(),
            units,
            context,
        })
    }
}

fn control(line: &str) -> bool {
    let line = line.trim_start_matches('\\');
    line.starts_with("@@ ") || line.starts_with("<!-- revayat-novel:")
}

fn kind_name(kind: PublishedKind) -> &'static str {
    match kind {
        PublishedKind::Title => "title",
        PublishedKind::ChapterTitle => "chapter_title",
        PublishedKind::Paragraph => "paragraph",
        PublishedKind::Heading => "heading",
        PublishedKind::Caption => "caption",
        PublishedKind::Footnote => "footnote",
        PublishedKind::Header => "header",
        PublishedKind::Footer => "footer",
    }
}

fn parse_kind(name: &str) -> Result<PublishedKind, PipelineError> {
    match name {
        "title" => Ok(PublishedKind::Title),
        "chapter_title" => Ok(PublishedKind::ChapterTitle),
        "paragraph" => Ok(PublishedKind::Paragraph),
        "heading" => Ok(PublishedKind::Heading),
        "caption" => Ok(PublishedKind::Caption),
        "footnote" => Ok(PublishedKind::Footnote),
        "header" => Ok(PublishedKind::Header),
        "footer" => Ok(PublishedKind::Footer),
        _ => Err(PipelineError::Worksheet(format!(
            "unknown worksheet unit kind {name}"
        ))),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorksheetManifest {
    pub revision: String,
    pub budget: ChunkBudget,
    pub sheets: Vec<Worksheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<PromptBinding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyState {
    Pending,
    Invalid,
    Answered,
    Merged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetStatus {
    pub id: String,
    pub state: ReplyState,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkStatus {
    pub pending: usize,
    pub answered: usize,
    pub merged: usize,
    pub invalid: usize,
    pub sheets: Vec<SheetStatus>,
}

pub(crate) fn create_sheet(
    id: String,
    binding: &str,
    units: Vec<WorksheetUnit>,
    context: Option<String>,
) -> Result<Worksheet, PipelineError> {
    let (version, bytes) = if units.iter().any(|unit| {
        unit.text.contains("[[run:")
            && revayat_core::parse_markup(&unit.text)
                .iter()
                .any(|span| span.protected_run.is_some())
    }) {
        (
            "sheet3",
            serde_json::to_vec(&(&id, binding, &units, &context))?,
        )
    } else if let Some(context) = &context {
        (
            "sheet2",
            serde_json::to_vec(&(&id, binding, &units, context))?,
        )
    } else {
        ("sheet1", serde_json::to_vec(&(&id, binding, &units))?)
    };
    Ok(Worksheet {
        id,
        request: format!("{version}:{}", sha256_bytes(&bytes)),
        units,
        context,
    })
}

pub(crate) fn write_sheet(dir: &Path, sheet: &Worksheet) -> Result<(), PipelineError> {
    storage::write(
        &dir.join(format!("{}.md", sheet.id)),
        sheet.to_markdown().as_bytes(),
    )?;
    storage::write_json(&dir.join(format!("{}.json", sheet.id)), sheet)
}

pub(crate) fn verify_issued_sheets<'a>(
    dir: &Path,
    sheets: impl IntoIterator<Item = &'a Worksheet>,
    reissue: bool,
) -> Result<(), PipelineError> {
    let mut missing = Vec::new();
    for sheet in sheets {
        let markdown = dir.join(format!("{}.md", sheet.id));
        match storage::read(&markdown) {
            Ok(bytes) if bytes == sheet.to_markdown().as_bytes() => {}
            Ok(_) => return Err(PipelineError::Stale(markdown)),
            Err(PipelineError::Missing(_)) if reissue => {
                missing.push((markdown.clone(), sheet, false));
            }
            Err(error) => return Err(error),
        }
        let json = markdown.with_extension("json");
        match storage::read_json::<Worksheet>(&json) {
            Ok(issued) if &issued == sheet => {}
            Ok(_) | Err(PipelineError::Json(_)) => return Err(PipelineError::Stale(json)),
            Err(PipelineError::Missing(_)) if reissue => missing.push((json, sheet, true)),
            Err(error) => return Err(error),
        }
    }
    for (path, sheet, json) in missing {
        if json {
            storage::write_json(&path, sheet)?;
        } else {
            storage::write(&path, sheet.to_markdown().as_bytes())?;
        }
    }
    Ok(())
}

pub(crate) fn read_reply(dir: &Path, sheet: &Worksheet) -> Result<Worksheet, PipelineError> {
    let markdown = dir.join(sheet.reply_filename());
    let json = markdown.with_extension("json");
    match (markdown.try_exists(), json.try_exists()) {
        (Ok(true), Ok(true)) => Err(PipelineError::Duplicate(sheet.id.clone())),
        (Ok(false), Ok(true)) => storage::read_json(&json),
        (Ok(_), Ok(false)) => {
            let bytes = storage::read(&markdown)?;
            let text = std::str::from_utf8(&bytes).map_err(|_| {
                PipelineError::Worksheet(format!("{} is not UTF-8", markdown.display()))
            })?;
            Worksheet::from_markdown(text)
        }
        (Err(error), _) => Err(crate::error::io_error("check", &markdown, error)),
        (_, Err(error)) => Err(crate::error::io_error("check", &json, error)),
    }
}

fn cost(units: &[WorksheetUnit], context: Option<&str>) -> (usize, usize) {
    // Exact zero-allocation mirror of Worksheet::to_markdown() for the fixed probe header:
    // "<!-- revayat-novel: request page-0000000000-00000000000000000000 sheet1:<64 zeros> -->\n"
    let header_len = 141;
    let header_words = 6;
    let (mut b, mut c, mut w) = (header_len, header_len, header_words);
    if let Some(ctx) = context {
        b += CONTEXT_HEADER.len() + 1 + ctx.len() + 1;
        c += CONTEXT_HEADER.chars().count() + 1 + ctx.chars().count() + 1;
        w += CONTEXT_HEADER.split_whitespace().count() + ctx.split_whitespace().count();
    }
    let (mut eb, mut ec, mut ew) = (header_len, header_len, header_words);
    for unit in units {
        let kind = kind_name(unit.kind);
        let hb = 3 + unit.id.len() + 1 + kind.len() + 1;
        let hc = 3 + unit.id.chars().count() + 1 + kind.chars().count() + 1;
        let hw = 1 + unit.id.split_whitespace().count() + 1;
        b += hb;
        c += hc;
        w += hw;
        for line in unit.text.split('\n') {
            let esc = usize::from(control(line));
            b += esc + line.len() + 1;
            c += esc + line.chars().count() + 1;
            w += line.split_whitespace().count();
        }
        if context.is_some() {
            eb += hb + 1;
            ec += hc + 1;
            ew += hw;
        }
    }
    let (mut chars, mut tokens) = (c, b.div_ceil(4).max(w));
    if context.is_some() {
        chars += ec;
        tokens += eb.div_ceil(4).max(ew);
    }
    (chars, tokens)
}

pub(crate) fn budget_fits(
    budget: ChunkBudget,
    units: &[WorksheetUnit],
    context: Option<&str>,
) -> bool {
    let (chars, tokens) = cost(units, context);
    units.iter().all(|unit| !unit.text.is_empty()) && budget.fits(chars, tokens)
}

pub(crate) fn plain_unit(unit: &SourceUnit) -> WorksheetUnit {
    WorksheetUnit {
        id: unit.id.clone(),
        kind: unit.kind,
        text: unit.text.clone(),
    }
}

pub(crate) fn parts(
    unit: &SourceUnit,
    budget: ChunkBudget,
    prompt: &PromptSource,
) -> Result<Vec<WorksheetUnit>, PipelineError> {
    let mut candidate = plain_unit(unit);
    let context = prompt.frame(std::slice::from_ref(&candidate))?;
    if budget_fits(budget, std::slice::from_ref(&candidate), context.as_deref()) {
        return Ok(vec![candidate]);
    }
    // Reserve a full segment header even when the eventual segment index is short.
    candidate.id = revayat_core::segment_id(&unit.id, usize::MAX);
    let fits = |text: &str| {
        budget_fits(
            budget,
            &[WorksheetUnit {
                text: text.into(),
                ..candidate.clone()
            }],
            context.as_deref(),
        )
    };
    let (overhead_chars, overhead_tokens) = cost(
        &[WorksheetUnit {
            text: String::new(),
            ..candidate.clone()
        }],
        context.as_deref(),
    );
    let mut parts = Vec::new();
    let mut buffer = Vec::<InlineSpan>::new();
    for span in revayat_core::parse_markup(&unit.text) {
        let mut fragments = vec![span.clone()];
        let rendered = render_spans(std::slice::from_ref(&span));
        if !fits(&rendered) {
            let markup = rendered
                .chars()
                .count()
                .saturating_sub(span.text.chars().count());
            let limit = budget
                .max_chars
                .saturating_sub(overhead_chars)
                .min(budget.max_tokens.saturating_sub(overhead_tokens))
                .saturating_sub(markup);
            if span.footnote.is_some() || span.verbatim || limit == 0 {
                return Err(PipelineError::Budget(format!(
                    "indivisible markup exceeds limits in {}",
                    unit.id
                )));
            }
            fragments = split_text(&span.text, limit)
                .into_iter()
                .map(|text| InlineSpan {
                    text: text.into(),
                    ..span.clone()
                })
                .collect();
        }
        for fragment in fragments {
            buffer.push(fragment);
            let candidate = render_spans(&buffer);
            if !fits(&candidate) {
                let Some(last) = buffer.pop() else {
                    return Err(PipelineError::Budget(unit.id.clone()));
                };
                if !buffer.is_empty() {
                    parts.push(render_spans(&buffer));
                }
                buffer = vec![last];
                let text = render_spans(&buffer);
                if !fits(&text) {
                    return Err(PipelineError::Budget(format!(
                        "indivisible text exceeds limits in {}",
                        unit.id
                    )));
                }
            }
        }
    }
    if !buffer.is_empty() {
        parts.push(render_spans(&buffer));
    }
    if parts
        .iter()
        .any(|text| revayat_core::prose(text).trim().is_empty())
    {
        return Err(PipelineError::Budget(format!(
            "limits isolate an untranslated marker in {}",
            unit.id
        )));
    }
    Ok(parts
        .into_iter()
        .enumerate()
        .map(|(i, text)| WorksheetUnit {
            id: revayat_core::segment_id(&unit.id, i + 1),
            kind: unit.kind,
            text,
        })
        .collect())
}

fn plan(
    book: &BookDocument,
    budget: ChunkBudget,
    prompt: &PromptSource,
) -> Result<WorksheetManifest, PipelineError> {
    budget.check()?;
    let revision = published_digest(book)?;
    let units = source_units(book)?;
    let owners = units
        .iter()
        .map(|unit| unit.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut groups = Vec::<Vec<WorksheetUnit>>::new();
    let mut active = Vec::new();
    let mut seen = BTreeSet::new();
    for unit in units.iter().filter(|unit| unit.eligible()) {
        if unit.kind == PublishedKind::ChapterTitle
            && !active.is_empty()
            && active
                .iter()
                .any(|unit: &WorksheetUnit| unit.kind != PublishedKind::Title)
        {
            groups.push(std::mem::take(&mut active));
        }
        for part in parts(unit, budget, prompt)? {
            if !seen.insert(part.id.clone())
                || (part.id != unit.id && owners.contains(part.id.as_str()))
            {
                return Err(PipelineError::Duplicate(part.id));
            }
            active.push(part);
            if !budget_fits(budget, &active, prompt.frame(&active)?.as_deref()) {
                let last = active
                    .pop()
                    .ok_or_else(|| PipelineError::Budget(unit.id.clone()))?;
                if active.is_empty()
                    || !budget_fits(
                        budget,
                        std::slice::from_ref(&last),
                        prompt.frame(std::slice::from_ref(&last))?.as_deref(),
                    )
                    || !budget_fits(budget, &active, prompt.frame(&active)?.as_deref())
                {
                    return Err(PipelineError::Budget(unit.id.clone()));
                }
                groups.push(std::mem::take(&mut active));
                active.push(last);
            }
        }
    }
    if !active.is_empty() {
        groups.push(active);
    }
    let binding = format!("{revision}:{}:{}", budget.max_chars, budget.max_tokens);
    let sheets = groups
        .into_iter()
        .enumerate()
        .map(|(i, units)| {
            let context = prompt.frame(&units)?;
            create_sheet(format!("chunk{:04}", i + 1), &binding, units, context)
        })
        .collect::<Result<_, _>>()?;
    Ok(WorksheetManifest {
        revision,
        budget,
        sheets,
        prompt: prompt.binding.clone(),
    })
}

pub fn build_worksheets(
    book: &BookDocument,
    out_dir: &Path,
    budget: ChunkBudget,
) -> Result<WorksheetManifest, PipelineError> {
    build_worksheets_with_prompt(book, out_dir, budget, &PromptOptions::default())
}

pub fn build_worksheets_with_prompt(
    book: &BookDocument,
    out_dir: &Path,
    budget: ChunkBudget,
    options: &PromptOptions,
) -> Result<WorksheetManifest, PipelineError> {
    let new = plan(book, budget, &PromptSource::build(book, options)?)?;
    storage::create_dir(out_dir)?;
    let path = out_dir.join(MANIFEST_FILENAME);
    let _guard = revayat_core::BookLock::acquire(&path)?;
    match storage::read_json::<WorksheetManifest>(&path) {
        Ok(old) if old != new => return Err(PipelineError::Stale(path)),
        Ok(old) => {
            if load_original_source(book, out_dir)? != *book {
                return Err(PipelineError::Stale(out_dir.join(SOURCE_FILENAME)));
            }
            verify_issued_sheets(out_dir, &old.sheets, old.prompt.is_none())?;
            return Ok(old);
        }
        Err(PipelineError::Missing(_)) => {}
        Err(error) => return Err(error),
    }
    for sheet in &new.sheets {
        write_sheet(out_dir, sheet)?;
    }
    storage::write_json(&out_dir.join(SOURCE_FILENAME), book)?;
    storage::write_json(&path, &new)?;
    Ok(new)
}

pub(crate) fn load_original_source(
    book: &BookDocument,
    dir: &Path,
) -> Result<BookDocument, PipelineError> {
    let path = dir.join(SOURCE_FILENAME);
    let source = revayat_core::load_book(&path)?;
    if source.source_sha256 != book.source_sha256 || source.source_format != book.source_format {
        return Err(PipelineError::Stale(path));
    }
    Ok(source)
}

pub(crate) fn load_original(
    book: &BookDocument,
    dir: &Path,
) -> Result<WorksheetManifest, PipelineError> {
    load_current(&load_original_source(book, dir)?, dir)
}

pub(crate) fn load_current(
    book: &BookDocument,
    dir: &Path,
) -> Result<WorksheetManifest, PipelineError> {
    let path = dir.join(MANIFEST_FILENAME);
    let manifest: WorksheetManifest = storage::read_json(&path)?;
    if manifest
        != plan(
            book,
            manifest.budget,
            &PromptSource::reopen(book, manifest.prompt.as_ref())?,
        )?
    {
        return Err(PipelineError::Stale(path));
    }
    verify_issued_sheets(dir, &manifest.sheets, false)?;
    Ok(manifest)
}

pub fn chunk_status(book: &BookDocument, dir: &Path) -> Result<ChunkStatus, PipelineError> {
    let source = load_original_source(book, dir)?;
    let manifest = load_current(&source, dir)?;
    let mut status = ChunkStatus {
        pending: 0,
        answered: 0,
        merged: 0,
        invalid: 0,
        sheets: Vec::new(),
    };
    let mut answers = Vec::new();
    for sheet in &manifest.sheets {
        let result = read_reply(dir, sheet).and_then(|reply| {
            crate::merge::adopt_translator_notes(&source, sheet, &reply)?;
            Ok(reply)
        });
        let (state, reason) = match result {
            Ok(reply) => {
                answers.push((sheet.clone(), reply));
                status.answered += 1;
                (ReplyState::Answered, None)
            }
            Err(PipelineError::Missing(_)) => {
                status.pending += 1;
                (ReplyState::Pending, None)
            }
            Err(error) => {
                status.invalid += 1;
                (ReplyState::Invalid, Some(error.to_string()))
            }
        };
        status.sheets.push(SheetStatus {
            id: sheet.id.clone(),
            state,
            reason,
        });
    }
    let complete = (answers.len() == manifest.sheets.len()).then_some(answers);
    if crate::merge::check_chunk_candidate(book, &source, &manifest, dir, complete)? {
        status.merged = std::mem::take(&mut status.answered);
        for sheet in &mut status.sheets {
            sheet.state = ReplyState::Merged;
        }
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_refuses_ambiguous_transport_and_invalid_utf8()
    -> Result<(), Box<dyn std::error::Error>> {
        let work = tempfile::tempdir()?;
        let sheet = create_sheet(
            "chunk0001".into(),
            "synthetic",
            vec![WorksheetUnit {
                id: "body".into(),
                kind: PublishedKind::Paragraph,
                text: "Prose\n@@ literal marker paragraph\n\\@@ authorial escape paragraph".into(),
            }],
            None,
        )?;
        let document = work.path().join(sheet.reply_filename());
        std::fs::write(&document, [0xff])?;
        assert!(
            read_reply(work.path(), &sheet)
                .is_err_and(|error| error.to_string().contains("not UTF-8"))
        );
        std::fs::write(&document, sheet.to_markdown())?;
        assert_eq!(read_reply(work.path(), &sheet)?, sheet);
        let json = document.with_extension("json");
        storage::write_json(&json, &sheet)?;
        assert!(matches!(
            read_reply(work.path(), &sheet),
            Err(PipelineError::Duplicate(_))
        ));
        std::fs::remove_file(document)?;
        assert_eq!(read_reply(work.path(), &sheet)?, sheet);
        Ok(())
    }

    #[test]
    fn cost_matches_rendered_markdown_fixture() {
        let ref_cost = |units: &[WorksheetUnit], context: Option<&str>| {
            let mut fixture = Worksheet {
                id: "page-0000000000-00000000000000000000".into(),
                request: format!("sheet1:{:064}", 0),
                units: units.to_vec(),
                context: context.map(str::to_owned),
            };
            let rendered = fixture.to_markdown();
            let (mut chars, mut tokens) = (rendered.chars().count(), estimate_tokens(&rendered));
            if context.is_some() {
                fixture.context = None;
                for unit in &mut fixture.units {
                    unit.text.clear();
                }
                let envelope = fixture.to_markdown();
                chars += envelope.chars().count();
                tokens += estimate_tokens(&envelope);
            }
            (chars, tokens)
        };
        let units = vec![
            WorksheetUnit {
                id: "u1".into(),
                kind: PublishedKind::Paragraph,
                text: "سلام دنیا\n@@ marker\n\\@@ escaped\n<!-- revayat-novel: x -->\n".into(),
            },
            WorksheetUnit {
                id: "u2".into(),
                kind: PublishedKind::ChapterTitle,
                text: "Chapter 1: Hello\t  world".into(),
            },
        ];
        for ctx in [None, Some(r#"{"glossary":["سلام"]}"#), Some("")] {
            assert_eq!(cost(&units, ctx), ref_cost(&units, ctx));
            assert_eq!(cost(&[], ctx), ref_cost(&[], ctx));
        }
    }
}
