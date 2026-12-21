use super::*;
use revayat_core::{PageState, PublishedKind, RUN_STATE_FILENAME, RunState, load_book};
use serde_json::json;

fn interrupted_merge(work: &Path, phase: &str) -> Result<merge::MergeReport, Box<dyn Error>> {
    let path = work.join("book.json");
    save_book(&path, &source())?;
    let plan = pages::build_with_prompt(
        work,
        chunk::ChunkBudget::default(),
        &revayat_pipeline::prompt::PromptOptions {
            neighbors: 2,
            ..Default::default()
        },
    )?;
    let before_book = fs::read(&path)?;
    let before_state = RunState::load(work)?;
    let mut reply = plan.jobs[0].sheet.clone();
    for unit in &mut reply.units {
        unit.text = if unit.id == "b1" {
            "**شب آرام بود.**[[fn:tr-1]]".into()
        } else {
            "فصل".into()
        };
    }
    reply.units.push(chunk::WorksheetUnit {
        id: "tr-1".into(),
        kind: PublishedKind::Footnote,
        text: "یادداشت مترجم".into(),
    });
    fs::write(
        work.join("pages").join(reply.reply_filename()),
        reply.to_markdown(),
    )?;
    let report = pages::merge(work, 1)?;
    assert_eq!(report.translator_notes, 1);
    let after_state = RunState::load(work)?;
    let after_book = fs::read(&path)?;
    let journal = work.join("pages/merge-0001-pending.json");
    let notes_path = work.join("pages/note-allocations.json");
    let notes_after: serde_json::Value = serde_json::from_slice(&fs::read(&notes_path)?)?;
    let bytes = serde_json::to_vec(&json!({
        "version": 1,
        "page": 1,
        "requests": [reply.request],
        "before_book": sha256_bytes(&before_book),
        "after_book": sha256_bytes(&after_book),
        "prior": before_state.pages[&1],
        "next": after_state.pages[&1],
        "report": report,
        "notes": { "before": { "version": 1, "sheets": {} }, "after": notes_after }
    }))?;
    fs::write(&journal, &bytes)?;
    if phase != "after-state" {
        before_state.save(work)?;
        fs::remove_file(&notes_path)?;
    }
    if phase == "before-book" {
        fs::write(&path, &before_book)?;
        assert!(
            pages::merge(work, 2)
                .is_err_and(|error| error.to_string().contains("pending merge for page 1"))
        );
        assert!(pages::edit_book_revision(work, |_| Ok(())).is_err());
        assert!(fs::read(&path)? == before_book);
    }
    if phase == "foreign-book" {
        let mut edited = load_book(&path)?;
        edited.chapters[1].title.push_str(" changed");
        save_book(&path, &edited)?;
        let live_book = fs::read(&path)?;
        let live_state = fs::read(work.join(RUN_STATE_FILENAME))?;
        assert!(pages::merge(work, 1).is_err());
        assert_eq!(fs::read(&path)?, live_book);
        assert_eq!(fs::read(work.join(RUN_STATE_FILENAME))?, live_state);
        assert_eq!(fs::read(&journal)?, bytes);
        assert!(!notes_path.exists());
        return Ok(report);
    }
    assert_eq!(pages::merge(work, 1)?, report);
    assert_eq!(fs::read(&path)?, after_book);
    assert_eq!(load_book(&path)?.footnotes.len(), 1);
    assert_eq!(RunState::load(work)?, after_state);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(&notes_path)?)?,
        notes_after
    );
    assert!(!journal.exists());
    assert_eq!(pages::status(work)?.pages[&1], PageState::Merged);
    assert_eq!(RunState::load(work)?.pages[&1].attempts, 1);
    Ok(report)
}

#[test]
fn page_journal_case() -> Result<(), Box<dyn Error>> {
    for phase in ["after-book", "before-book", "after-state"] {
        let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        interrupted_merge(temp.path(), phase)?;
    }
    Ok(())
}

#[test]
fn page_journal_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    interrupted_merge(temp.path(), "foreign-book")?;
    Ok(())
}

#[test]
fn repair_budget_case() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let book = work.join("book.json");
    save_book(&book, &source())?;
    let plan = pages::build(work, chunk::ChunkBudget::default())?;
    let before = fs::read(&book)?;
    let state = fs::read(work.join(RUN_STATE_FILENAME))?;
    let lock = revayat_core::BookLock::acquire(&book)?;
    for _ in 0..revayat_core::MAX_REPAIR_ATTEMPTS {
        assert!(matches!(
            pages::merge(work, 1),
            Err(revayat_pipeline::PipelineError::Core(
                revayat_core::CoreError::LockBusy(_)
            ))
        ));
        assert!(fs::read(work.join(RUN_STATE_FILENAME))? == state);
    }
    drop(lock);
    assert!(matches!(
        pages::merge(work, 1),
        Err(revayat_pipeline::PipelineError::Missing(_))
    ));
    assert!(fs::read(work.join(RUN_STATE_FILENAME))? == state);
    assert!(fs::read(&book)? == before);
    answer(&work.join("pages"), &plan.jobs[0].sheet)?;
    pages::merge(work, 1)?;
    assert_eq!(RunState::load(work)?.pages[&1].attempts, 1);
    Ok(())
}

#[test]
fn repair_budget_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let book = work.join("book.json");
    save_book(&book, &source())?;
    let plan = pages::build(work, chunk::ChunkBudget::default())?;
    let sheet = &plan.jobs[0].sheet;
    let before = fs::read(&book)?;
    fs::write(
        work.join("pages").join(sheet.reply_filename()),
        b"invalid reply",
    )?;
    assert!(pages::merge(work, 1).is_err());
    assert_eq!(RunState::load(work)?.pages[&1].attempts, 1);
    assert!(fs::read(&book)? == before);
    answer(&work.join("pages"), sheet)?;
    pages::merge(work, 1)?;
    assert_eq!(RunState::load(work)?.pages[&1].attempts, 2);
    Ok(())
}

fn accepted_pages(work: &Path) -> Result<(), Box<dyn Error>> {
    save_book(work.join("book.json"), &source())?;
    accept_built_pages(work)
}

fn accept_built_pages(work: &Path) -> Result<(), Box<dyn Error>> {
    let plan = pages::build(work, chunk::ChunkBudget::default())?;
    for job in &plan.jobs {
        answer(&work.join("pages"), &job.sheet)?;
        pages::merge(work, job.page)?;
        let preview = pages::preview(work, job.page)?;
        pages::review(
            work,
            job.page,
            &pages::VisualReview {
                preview_sha256: preview.sha256,
                visual_sha256: None,
                layout_matches: true,
                text_readable: true,
                direction_correct: true,
                images_preserved: true,
                notes_preserved: true,
            },
        )?;
        pages::accept(work, job.page)?;
    }
    Ok(())
}

#[test]
fn page_edits_shared_section_and_noop() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let mut book = source();
    book.sections.push(revayat_core::DocumentSection {
        end: 2,
        furniture: revayat_core::Furniture {
            header: Some("Letters".into()),
            ..Default::default()
        },
        ..Default::default()
    });
    save_book(work.join("book.json"), &book)?;
    accept_built_pages(work)?;
    let before = RunState::load(work)?;
    pages::edit_book_revision(work, |book| {
        book.sections[0].furniture.header = Some("نامه‌ها".into());
        Ok(())
    })?;
    let updated = RunState::load(work)?;
    for page in [1, 2] {
        assert_eq!(updated.pages[&page].state, PageState::Merged);
        assert_eq!(updated.pages[&page].attempts, before.pages[&page].attempts);
        assert!(updated.pages[&page].render.is_none() && updated.pages[&page].qa.is_none());
        pages::preview(work, page)?;
    }
    let after_preview = fs::read(work.join(RUN_STATE_FILENAME))?;
    pages::edit_book_revision(work, |_| Ok(()))?;
    assert!(fs::read(work.join(RUN_STATE_FILENAME))? == after_preview);
    Ok(())
}

#[test]
fn page_edits_falint_recovers_after_book_write() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    accepted_pages(work)?;
    let path = work.join("book.json");
    pages::edit_book_revision(work, |book| {
        let Block::Paragraph { runs, .. } = &mut book.chapters[0].blocks[0] else {
            return Err(revayat_pipeline::PipelineError::Workflow(
                "expected paragraph".into(),
            ));
        };
        runs[0].text = "كتاب.".into();
        Ok(())
    })?;
    let before_book = fs::read(&path)?;
    let before_state = RunState::load(work)?;
    let normalize = |book: &mut BookDocument| {
        revayat_persian::falint::fix_book(book, &Default::default())
            .map_err(|error| revayat_pipeline::PipelineError::Workflow(error.to_string()))
    };
    assert_eq!(pages::edit_book_revision(work, normalize)?.changed_count, 1);
    let after_book = fs::read(&path)?;
    let after_state = RunState::load(work)?;
    let journal = work.join("editorial-edit-pending.json");
    fs::write(
        &journal,
        serde_json::to_vec(&json!({
            "version": 1,
            "before_book": sha256_bytes(&before_book),
            "after_book": sha256_bytes(&after_book),
            "before_state": before_state,
            "after_state": after_state
        }))?,
    )?;
    before_state.save(work)?;
    assert_eq!(pages::edit_book_revision(work, normalize)?.changed_count, 0);
    assert_eq!(RunState::load(work)?, after_state);
    assert!(fs::read(&path)? == after_book);
    assert!(!journal.exists());
    Ok(())
}

#[test]
fn page_edits_fluency_recovers_before_book_write() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    accepted_pages(work)?;
    let book = work.join("book.json");
    let review = work.join("fluency/review.json");
    let before_book = fs::read(&book)?;
    let before_state = RunState::load(work)?;
    let before = revayat_core::published_digest(&load_book(&book)?)?;
    let meaning = editorial::meaning::sheets(work)?;
    editorial::meaning::record(work, claims(&meaning), vec![])?;
    let fluency = editorial::fluency::sheets(work, &[])?;
    editorial::fluency::record(
        work,
        claims(&fluency),
        vec![editorial::FluencyEdit {
            id: "b1".into(),
            text: "**شب ساکت بود.**".into(),
        }],
    )?;
    let proposal = fs::read(&review)?;
    let report = editorial::fluency::apply(work)?;
    let after_book = fs::read(&book)?;
    let after_state = RunState::load(work)?;
    let after = revayat_core::published_digest(&load_book(&book)?)?;
    let pages_pending = work.join("editorial-edit-pending.json");
    let fluency_pending = work.join("fluency/apply-pending.json");
    fs::write(
        &pages_pending,
        serde_json::to_vec(&json!({
            "version": 1,
            "before_book": sha256_bytes(&before_book),
            "after_book": sha256_bytes(&after_book),
            "before_state": before_state,
            "after_state": after_state,
        }))?,
    )?;
    fs::write(
        &fluency_pending,
        serde_json::to_vec(&json!({
            "before": before,
            "after": after,
            "proposal": serde_json::from_slice::<serde_json::Value>(&proposal)?,
            "report": report,
        }))?,
    )?;
    fs::write(&book, &before_book)?;
    fs::write(&review, proposal)?;
    before_state.save(work)?;

    assert!(pages::status(work).is_err());
    assert!(pages::preview(work, 1).is_err());
    let valid = fs::read(&fluency_pending)?;
    let mut changed: serde_json::Value = serde_json::from_slice(&valid)?;
    changed["after"] = json!("unrelated revision");
    let inconsistent = serde_json::to_vec(&changed)?;
    fs::write(&fluency_pending, &inconsistent)?;
    let page_receipt = fs::read(&pages_pending)?;
    assert!(matches!(
        editorial::fluency::apply(work),
        Err(revayat_pipeline::PipelineError::Stale(_))
    ));
    assert_eq!(fs::read(&fluency_pending)?, inconsistent);
    assert_eq!(fs::read(&pages_pending)?, page_receipt);
    assert_eq!(fs::read(&book)?, before_book);
    assert_eq!(RunState::load(work)?, before_state);
    fs::write(&fluency_pending, valid)?;

    assert_eq!(editorial::fluency::apply(work)?, report);
    assert_eq!(fs::read(&book)?, after_book);
    assert_eq!(RunState::load(work)?, after_state);
    assert!(!pages_pending.exists());
    assert!(!fluency_pending.exists());
    assert_eq!(after_state.pages[&1].state, PageState::Merged);
    assert_eq!(after_state.pages[&2], before_state.pages[&2]);
    assert!(pages::accept(work, 1).is_err());
    pages::preview(work, 1)?;
    Ok(())
}

#[test]
fn page_edits_case() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    accepted_pages(work)?;
    let original = fs::read(work.join("pages/source-book.json"))?;
    let before = RunState::load(work)?;
    let meaning = editorial::meaning::sheets(work)?;
    editorial::meaning::record(work, claims(&meaning), vec![])?;
    let fluency = editorial::fluency::sheets(work, &[])?;
    editorial::fluency::record(
        work,
        claims(&fluency),
        vec![editorial::FluencyEdit {
            id: "b1".into(),
            text: "**شب ساکت بود.**".into(),
        }],
    )?;
    editorial::fluency::apply(work)?;
    let updated = RunState::load(work)?;
    assert_eq!(updated.pages[&2], before.pages[&2]);
    assert_ne!(updated.pages[&1].translation, before.pages[&1].translation);
    assert_eq!(updated.pages[&1].attempts, before.pages[&1].attempts);
    assert_eq!(pages::status(work)?.pages[&1], PageState::Merged);
    assert_eq!(pages::status(work)?.pages[&2], PageState::Accepted);
    assert!(pages::accept(work, 1).is_err());
    pages::preview(work, 1)?;
    assert!(fs::read(work.join("pages/source-book.json"))? == original);
    Ok(())
}

#[test]
fn page_edits_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    accepted_pages(work)?;
    let path = work.join("book.json");
    let mut book = load_book(&path)?;
    let Block::Paragraph { runs, .. } = &mut book.chapters[0].blocks[0] else {
        return Err("expected source paragraph".into());
    };
    runs[0].text = "شب ساکت بود.".into();
    save_book(&path, &book)?;
    assert!(pages::preview(work, 1).is_err());
    assert_eq!(pages::status(work)?.pages[&2], PageState::Accepted);
    Ok(())
}
