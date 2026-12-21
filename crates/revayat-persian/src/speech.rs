use revayat_core::{Block, BookDocument, TextRun};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cue {
    Quotation,
    UnbalancedQuotation,
    Italic,
    BetweenCues,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Span {
    pub unit: String,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Candidate {
    pub id: usize,
    pub cue: Cue,
    pub spans: Vec<Span>,
}

#[derive(Default)]
struct Scanner {
    candidates: Vec<Candidate>,
    group_start: usize,
    pending: Option<Candidate>,
    depth: usize,
}

impl Scanner {
    fn flush(&mut self) {
        if let Some(mut candidate) = self.pending.take()
            && candidate
                .spans
                .iter()
                .any(|span| !span.text.trim().is_empty())
            && (candidate.cue != Cue::BetweenCues || self.candidates.len() > self.group_start)
        {
            candidate.id = self.candidates.len() + 1;
            self.candidates.push(candidate);
        }
    }

    fn boundary(&mut self) {
        if self.depth != 0 {
            if let Some(candidate) = &mut self.pending {
                candidate.cue = Cue::UnbalancedQuotation;
            }
            self.depth = 0;
        }
        self.flush();
        if self.candidates.len() > self.group_start
            && self
                .candidates
                .last()
                .is_some_and(|candidate| candidate.cue == Cue::BetweenCues)
        {
            self.candidates.pop();
        }
        self.group_start = self.candidates.len();
    }

    fn push(&mut self, cue: Cue, unit: &str, position: usize, ch: char) {
        if self
            .pending
            .as_ref()
            .is_some_and(|candidate| candidate.cue != cue)
        {
            self.flush();
        }
        let candidate = self.pending.get_or_insert_with(|| Candidate {
            id: 0,
            cue,
            spans: Vec::new(),
        });
        let end = position + ch.len_utf8();
        if let Some(part) = candidate
            .spans
            .last_mut()
            .filter(|part| part.unit == unit && part.end == position)
        {
            part.end = end;
            part.text.push(ch);
        } else {
            candidate.spans.push(Span {
                unit: unit.into(),
                start: position,
                end,
                text: ch.to_string(),
            });
        }
    }

    fn text(&mut self, unit: &str, offset: usize, text: &str, italic: bool) {
        for (position, ch) in text.char_indices() {
            if ch == '«' {
                self.depth += 1;
            }
            let cue = if self.depth > 0 {
                Cue::Quotation
            } else if ch == '»' {
                Cue::UnbalancedQuotation
            } else if italic {
                Cue::Italic
            } else {
                Cue::BetweenCues
            };
            self.push(cue, unit, offset + position, ch);
            if ch == '»' {
                self.depth = self.depth.saturating_sub(1);
                if self.depth == 0 {
                    self.flush();
                }
            }
        }
    }

    fn runs(&mut self, unit: &str, runs: &[TextRun]) {
        let mut offset = 0;
        for run in runs {
            if !run.verbatim && run.footnote_ref.is_none() && run.hyperlink.is_none() {
                self.text(unit, offset, &run.text, run.italic);
            }
            offset += run.text.len();
        }
    }

    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            match block {
                Block::Paragraph { id, runs, .. } => self.runs(id, runs),
                Block::PageBreak { .. } => {}
                Block::SceneBreak { .. } => self.boundary(),
                Block::Table { rows, .. } => {
                    self.boundary();
                    for cell in rows.iter().flat_map(|row| &row.cells) {
                        self.blocks(&cell.blocks);
                        self.boundary();
                    }
                }
                Block::Heading { .. } | Block::Image { .. } => {
                    self.boundary();
                    self.runs(block.id(), block.runs());
                    self.boundary();
                }
            }
        }
    }
}

pub fn candidates(book: &BookDocument) -> Vec<Candidate> {
    let mut scanner = Scanner::default();
    scanner.text("title", 0, &book.title, false);
    scanner.boundary();
    for chapter in &book.chapters {
        scanner.text(&chapter.id, 0, &chapter.title, false);
        scanner.boundary();
        scanner.blocks(&chapter.blocks);
        scanner.boundary();
    }
    for note in &book.footnotes {
        scanner.blocks(&note.blocks);
        scanner.boundary();
    }
    scanner.candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_groups_nested_quotations_without_joining_scenes() {
        let mut scanner = Scanner::default();
        scanner.text("first", 0, "«گفت «بیا»", false);
        scanner.text("second", 0, " و رفت.»", false);
        scanner.text("unfinished", 0, "«شاید", false);
        scanner.boundary();
        scanner.text("later", 0, "خانه.»", false);
        scanner.boundary();
        let candidates = scanner.candidates;
        assert_eq!(candidates.len(), 3);
        assert_eq!(candidates[0].cue, Cue::Quotation);
        assert_eq!(candidates[0].spans.len(), 2);
        assert_eq!(candidates[0].spans[1].unit, "second");
        assert_eq!(candidates[1].cue, Cue::UnbalancedQuotation);
        assert_eq!(candidates[1].spans[0].unit, "unfinished");
        assert_eq!(candidates[2].cue, Cue::UnbalancedQuotation);
        assert_eq!(candidates[2].spans[0].text, "»");
    }
}
