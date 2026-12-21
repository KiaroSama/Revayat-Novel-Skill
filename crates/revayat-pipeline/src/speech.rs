use std::{collections::BTreeSet, path::Path};

use revayat_core::{BOOK_FILENAME, BookLock, load_book, published_digest};
use revayat_persian::speech::{Candidate, candidates};
use serde::{Deserialize, Serialize};

use crate::{PipelineError, storage};

const REVIEW_FILENAME: &str = "speech-review.json";

#[derive(Serialize)]
pub struct View {
    request: String,
    candidates: Vec<Candidate>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Review {
    request: String,
    reviewer: String,
    decisions: Vec<Decision>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    candidate: usize,
    classification: Classification,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Classification {
    Spoken,
    InnerThought,
    Narrative,
    Title,
    Unknown,
}

#[derive(Serialize)]
pub struct Status {
    request: String,
    classified: usize,
    pub unknown: usize,
}

pub fn view(work: &Path) -> Result<View, PipelineError> {
    let book = load_book(work.join(BOOK_FILENAME))?;
    Ok(View {
        request: format!("speech1:{}", published_digest(&book)?),
        candidates: candidates(&book),
    })
}

fn validate(view: &View, review: &Review, path: &Path) -> Result<Status, PipelineError> {
    if review.request != view.request {
        return Err(PipelineError::Stale(path.into()));
    }
    if review.reviewer.trim().is_empty() || review.reviewer.chars().any(char::is_control) {
        return Err(PipelineError::Workflow(
            "speech review requires a reviewer name".into(),
        ));
    }
    let expected: BTreeSet<_> = view
        .candidates
        .iter()
        .map(|candidate| candidate.id)
        .collect();
    let provided: BTreeSet<_> = review
        .decisions
        .iter()
        .map(|decision| decision.candidate)
        .collect();
    if provided != expected || provided.len() != review.decisions.len() {
        return Err(PipelineError::Workflow(
            "speech review requires exactly one decision per candidate".into(),
        ));
    }
    let unknown = review
        .decisions
        .iter()
        .filter(|decision| decision.classification == Classification::Unknown)
        .count();
    Ok(Status {
        request: view.request.clone(),
        classified: review.decisions.len() - unknown,
        unknown,
    })
}

pub fn record(work: &Path, submitted: &Path) -> Result<Status, PipelineError> {
    let review = storage::read_json(submitted)?;
    let _lock = BookLock::acquire(work.join(BOOK_FILENAME))?;
    let status = validate(&view(work)?, &review, submitted)?;
    storage::write_json(&work.join(REVIEW_FILENAME), &review)?;
    Ok(status)
}

pub fn status(work: &Path) -> Result<Status, PipelineError> {
    let path = work.join(REVIEW_FILENAME);
    let review = storage::read_json(&path)?;
    validate(&view(work)?, &review, &path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use revayat_persian::speech::Cue;

    #[test]
    fn speech_review_validates_reviewer_and_exact_candidate_ids() {
        let view = View {
            request: "current".into(),
            candidates: vec![Candidate {
                id: 1,
                cue: Cue::Quotation,
                spans: Vec::new(),
            }],
        };
        let mut review = Review {
            request: "current".into(),
            reviewer: "Reader".into(),
            decisions: vec![Decision {
                candidate: 1,
                classification: Classification::Title,
            }],
        };
        let path = Path::new("review.json");
        assert!(
            validate(&view, &review, path)
                .is_ok_and(|status| status.classified == 1 && status.unknown == 0)
        );
        review.decisions[0].candidate = 2;
        assert!(validate(&view, &review, path).is_err());
        review.decisions[0].candidate = 1;
        review.reviewer.clear();
        assert!(validate(&view, &review, path).is_err());
    }
}
