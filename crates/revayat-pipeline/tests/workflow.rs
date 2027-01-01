use std::{error::Error, fs, path::Path};

use revayat_core::{
    Block, BookDocument, Chapter, ChapterProvenance, PageProvenance, SignoffState, SourceFormat,
    TextRun, TranslationStage, save_book, sha256_bytes,
};
use revayat_pipeline::{batch, chunk, doctor, editorial, merge, pages, qa, render};
use revayat_pipeline::{
    editorial::{EditorialManifest, ReviewClaims},
    stages::{EvidenceFile, StageEvidence},
};

#[path = "workflow/qa_index.rs"]
mod qa_index;

#[path = "workflow/page_journal.rs"]
mod page_journal;
#[path = "workflow/qa_text.rs"]
mod qa_text;
#[path = "workflow/shard_inventory.rs"]
mod shard_inventory;

fn claims(manifest: &EditorialManifest) -> ReviewClaims {
    ReviewClaims {
        request: manifest.request.clone(),
        sheets: manifest
            .sheets
            .iter()
            .map(|sheet| sheet.request.clone())
            .collect(),
        reviewed: manifest.units.iter().map(|unit| unit.id.clone()).collect(),
    }
}

fn source() -> BookDocument {
    let hash = sha256_bytes(b"synthetic source");
    let mut book = BookDocument::new(SourceFormat::Text, &hash, "Book", "en");
    for index in 1..=2 {
        book.chapters.push(Chapter {
            id: format!("ch{index}"),
            index,
            title: format!("Chapter {index}"),
            provenance: Some(ChapterProvenance {
                source_sha256: hash.clone(),
                source_locator: None,
                authored_navigation_title: false,
                pages: vec![PageProvenance {
                    geometry: None,
                    page_number: index,
                    source_sha256: hash.clone(),
                }],
            }),
            blocks: vec![Block::Paragraph {
                page_break_before: None,
                id: format!("b{index}"),
                style: None,
                align: None,
                rtl: false,
                runs: vec![TextRun {
                    text: "The night was very quiet! ".repeat(3),
                    bold: true,
                    ..Default::default()
                }],
            }],
        });
    }
    book
}

fn answer(dir: &Path, sheet: &chunk::Worksheet) -> Result<(), Box<dyn Error>> {
    let mut reply = sheet.clone();
    for unit in &mut reply.units {
        unit.text = if unit.text.starts_with("**") {
            "**\u{200f}\u{2067}شب آرام بود.\u{2069}**"
        } else {
            "\u{200f}\u{2067}فصل\u{2069}"
        }
        .into();
    }
    fs::write(dir.join(sheet.reply_filename()), reply.to_markdown())?;
    Ok(())
}

#[test]
fn worksheets_are_bounded_and_bound_to_the_source() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let mut book = source();
    let limit = chunk::ChunkBudget {
        max_chars: 214,
        max_tokens: 65,
    };
    let manifest = chunk::build_worksheets(&book, temp.path(), limit)?;
    assert!(manifest.sheets.len() > 2);
    for sheet in &manifest.sheets {
        assert!(
            sheet.to_markdown().chars().count() <= limit.max_chars
                && chunk::estimate_tokens(&sheet.to_markdown()) <= limit.max_tokens
        );
        assert_eq!(
            chunk::Worksheet::from_markdown(&sheet.to_markdown())?,
            *sheet
        );
        assert_eq!(
            serde_json::from_str::<chunk::Worksheet>(&serde_json::to_string(sheet)?)?,
            *sheet
        );
    }
    assert_eq!(
        chunk::chunk_status(&book, temp.path())?.pending,
        manifest.sheets.len()
    );
    book.chapters[0].title.push('!');
    assert!(chunk::chunk_status(&book, temp.path()).is_err());
    Ok(())
}

#[test]
fn strict_merge_keeps_prior_bytes_when_a_reply_is_missing() -> Result<(), Box<dyn Error>> {
    let work = tempfile::tempdir()?;
    let path = work.path().join("book.json");
    let book = source();
    save_book(&path, &book)?;
    let chunks = work.path().join("chunks");
    let sheets = chunk::build_worksheets(&book, &chunks, chunk::ChunkBudget::default())?;
    answer(&chunks, &sheets.sheets[0])?;
    let prior = fs::read(&path)?;
    assert!(merge::merge_work_dir(work.path()).is_err());
    assert_eq!(fs::read(&path)?, prior);
    for sheet in &sheets.sheets[1..] {
        answer(&chunks, sheet)?;
    }
    merge::merge_work_dir(work.path())?;
    assert_ne!(fs::read(path)?, prior);
    Ok(())
}

#[test]
fn strict_merge_preserves_source_notes_and_rejects_duplicate_local_anchors()
-> Result<(), Box<dyn Error>> {
    let work = tempfile::tempdir()?;
    let mut book = source();
    let Block::Paragraph { runs, .. } = &mut book.chapters[0].blocks[0] else {
        return Err("invalid test block".into());
    };
    runs.push(TextRun {
        footnote_ref: Some("fn0001".into()),
        ..Default::default()
    });
    book.footnotes.push(revayat_core::Footnote {
        id: "fn0001".into(),
        number: 1,
        origin_chapter: Some("ch1".into()),
        anchor_block: Some("b1".into()),
        blocks: vec![Block::Paragraph {
            page_break_before: None,
            id: "source-note".into(),
            runs: vec![TextRun {
                text: "Source note".into(),
                ..Default::default()
            }],
            style: None,
            align: None,
            rtl: false,
        }],
        ..Default::default()
    });
    let path = work.path().join("book.json");
    save_book(&path, &book)?;
    let chunks = work.path().join("chunks");
    let manifest = chunk::build_worksheets(&book, &chunks, chunk::ChunkBudget::default())?;
    let mut replies = Vec::new();
    for sheet in manifest.sheets {
        let mut reply = sheet.clone();
        let mut local = false;
        for unit in &mut reply.units {
            unit.text = match unit.id.as_str() {
                "b1" => {
                    local = true;
                    "**شب آرام بود.**[[fn:fn0001]][[fn:tr-1]]"
                }
                "b2" => "**باد آرام بود.**",
                _ => "فصل",
            }
            .into();
        }
        if local {
            reply.units.push(chunk::WorksheetUnit {
                id: "tr-1".into(),
                kind: revayat_core::PublishedKind::Footnote,
                text: "یادداشت مترجم".into(),
            });
        }
        if let Some(unit) = reply.units.iter_mut().find(|unit| unit.id == "b1") {
            unit.text.push_str("[[fn:tr-1]]");
            fs::write(chunks.join(sheet.reply_filename()), reply.to_markdown())?;
            let Some(unit) = reply.units.iter_mut().find(|unit| unit.id == "b1") else {
                return Err("missing test unit".into());
            };
            unit.text.truncate(unit.text.len() - "[[fn:tr-1]]".len());
        } else {
            fs::write(chunks.join(sheet.reply_filename()), reply.to_markdown())?;
        }
        replies.push(reply);
    }
    let before = fs::read(&path)?;
    assert_eq!(chunk::chunk_status(&book, &chunks)?.invalid, 1);
    assert!(merge::merge_work_dir(work.path()).is_err());
    assert_eq!(fs::read(&path)?, before);
    for reply in &replies {
        fs::write(chunks.join(reply.reply_filename()), reply.to_markdown())?;
    }
    assert_eq!(merge::merge_work_dir(work.path())?.translator_notes, 1);
    let merged = revayat_core::load_book(&path)?;
    assert!(chunk::chunk_status(&merged, &chunks)?.merged > 0);
    assert!(revayat_core::check_note_graph(&merged).is_empty());
    assert_eq!(merged.footnotes.len(), 2);
    assert_eq!(
        merged.footnotes[1].origin,
        revayat_core::FootnoteOrigin::Translator
    );
    let reply = replies
        .iter_mut()
        .find(|sheet| sheet.units.iter().any(|unit| unit.id == "tr-1"))
        .ok_or("missing test note reply")?;
    let note = reply
        .units
        .iter_mut()
        .find(|unit| unit.id == "tr-1")
        .ok_or("missing test note")?;
    note.text = "یادداشت اصلاح‌شدهٔ مترجم".into();
    fs::write(chunks.join(reply.reply_filename()), reply.to_markdown())?;
    merge::merge_work_dir(work.path())?;
    let corrected = revayat_core::load_book(&path)?;
    assert_eq!(corrected.footnotes[1].id, merged.footnotes[1].id);
    assert_ne!(corrected.footnotes[1].blocks, merged.footnotes[1].blocks);
    let mut edited = corrected;
    edited.title.push('!');
    save_book(&path, &edited)?;
    let before = fs::read(&path)?;
    assert!(merge::merge_work_dir(work.path()).is_err());
    assert_eq!(fs::read(&path)?, before);
    Ok(())
}

#[test]
fn batch_refuses_missing_duplicate_and_stale_shards() -> Result<(), Box<dyn Error>> {
    let work = tempfile::tempdir()?;
    let book = source();
    save_book(work.path().join("book.json"), &book)?;
    let plan = batch::plan_shards(&book, work.path(), 100)?;
    assert_eq!(plan.shards.len(), 2);
    let dirs: Vec<_> = plan
        .shards
        .iter()
        .map(|shard| work.path().join(&shard.work_dir))
        .collect();
    let original = fs::read(work.path().join("book.json"))?;
    assert!(batch::merge_shards(work.path(), &dirs[..1]).is_err());
    assert!(batch::merge_shards(work.path(), &[dirs[0].clone(), dirs[0].clone()]).is_err());
    assert_eq!(fs::read(work.path().join("book.json"))?, original);
    for dir in &dirs {
        let shard = revayat_core::load_book(dir.join("book.json"))?;
        let chunks = dir.join("chunks");
        let sheets = chunk::build_worksheets(&shard, &chunks, chunk::ChunkBudget::default())?;
        for sheet in &sheets.sheets {
            answer(&chunks, sheet)?;
        }
        merge::merge_work_dir(dir)?;
    }
    batch::merge_shards(work.path(), &dirs)?;
    let merged = fs::read(work.path().join("book.json"))?;
    assert_ne!(merged, original);
    assert!(batch::merge_shards(work.path(), &dirs).is_err());
    assert_eq!(fs::read(work.path().join("book.json"))?, merged);
    let books = batch::plan_books(&dirs, &work.path().join("books"))?;
    assert_eq!(books.shards.len(), 2);
    assert!(batch::plan_books(&[dirs[0].clone(), dirs[0].clone()], work.path()).is_err());
    Ok(())
}

#[test]
fn pages_require_current_evidence_and_all_six_stages() -> Result<(), Box<dyn Error>> {
    let work = tempfile::tempdir()?;
    let book = source();
    save_book(work.path().join("book.json"), &book)?;
    let plan = pages::build(work.path(), chunk::ChunkBudget::default())?;
    assert_eq!(pages::next(work.path())?.map(|job| job.page), Some(1));
    assert!(pages::accept(work.path(), 1).is_err());
    let evidence = work.path().join("evidence.txt");
    fs::write(&evidence, "review evidence")?;
    assert!(
        pages::record_stage(
            work.path(),
            TranslationStage::IndependentReview,
            &evidence,
            0
        )
        .is_err()
    );
    for entry in &plan.jobs {
        answer(&work.path().join("pages"), &entry.sheet)?;
    }
    pages::merge(work.path(), 1)?;
    pages::merge(work.path(), 2)?;
    for page in [1, 2] {
        let preview = pages::preview(work.path(), page)?;
        let mut review = pages::VisualReview {
            preview_sha256: preview.sha256,
            visual_sha256: None,
            layout_matches: true,
            text_readable: true,
            direction_correct: false,
            images_preserved: true,
            notes_preserved: true,
        };
        assert_eq!(
            pages::review(work.path(), page, &review)?,
            revayat_core::PageState::Failed
        );
        assert!(pages::accept(work.path(), page).is_err());
        review.direction_correct = true;
        assert_eq!(
            pages::review(work.path(), page, &review)?,
            revayat_core::PageState::QaPassed
        );
        assert_eq!(
            pages::accept(work.path(), page)?,
            revayat_core::PageState::Accepted
        );
    }
    assert!(pages::next(work.path())?.is_none());
    assert!(
        pages::record_stage(
            work.path(),
            TranslationStage::InitialTranslation,
            &evidence,
            0
        )
        .is_err()
    );
    let ready = revayat_core::load_book(work.path().join("book.json"))?;
    let revision = revayat_core::published_digest(&ready)?;
    let initial = StageEvidence {
        stage: TranslationStage::InitialTranslation,
        revision: revision.clone(),
        document: None,
        rendering: None,
        reviewed_pages: vec![],
    };
    fs::write(&evidence, serde_json::to_vec(&initial)?)?;
    pages::record_stage(work.path(), initial.stage, &evidence, 0)?;
    let docx = work.path().join("book.docx");
    revayat_ooxml::build_docx(&ready, &docx, &Default::default())?;
    let mut later = StageEvidence {
        stage: TranslationStage::TypesettingLayout,
        document: Some(EvidenceFile::capture(&docx)?),
        ..initial
    };
    let evidence2 = work.path().join("stage-layout.json");
    fs::write(&evidence2, serde_json::to_vec(&later)?)?;
    pages::record_stage(work.path(), later.stage, &evidence2, 0)?;
    assert_eq!(
        pages::status(work.path())?.signoff,
        SignoffState::Pending(TranslationStage::IndependentReview)
    );
    assert!(!qa::qa_work_dir(work.path())?.ok());
    later.stage = TranslationStage::IndependentReview;
    let review_evidence = work.path().join("stage-review.json");
    fs::write(&review_evidence, serde_json::to_vec(&later)?)?;
    assert!(pages::record_stage(work.path(), later.stage, &review_evidence, 0).is_err());
    let meaning = editorial::meaning::sheets(work.path())?;
    editorial::meaning::record(work.path(), claims(&meaning), vec![])?;
    let fluency = editorial::fluency::sheets(work.path(), &[])?;
    let mut incomplete = claims(&fluency);
    incomplete.sheets.clear();
    assert!(editorial::fluency::record(work.path(), incomplete, vec![]).is_err());
    editorial::fluency::record(work.path(), claims(&fluency), vec![])?;
    pages::record_stage(work.path(), later.stage, &review_evidence, 0)?;
    fs::write(&evidence, "changed evidence")?;
    assert_eq!(
        pages::status(work.path())?.signoff,
        SignoffState::Rejected(TranslationStage::InitialTranslation)
    );
    Ok(())
}

#[test]
fn negative_review_case() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let mut review = preview_for_visual_review(work)?;
    review.direction_correct = false;
    assert_eq!(
        pages::review(work, 1, &review)?,
        revayat_core::PageState::Failed
    );
    assert_eq!(
        pages::status(work)?.pages[&1],
        revayat_core::PageState::Failed
    );
    assert_eq!(pages::next(work)?.map(|job| job.page), Some(1));
    assert!(pages::accept(work, 1).is_err());
    fs::write(work.join("pages/review-0001.json"), b"replaced")?;
    assert_eq!(
        pages::status(work)?.pages[&1],
        revayat_core::PageState::Merged
    );
    assert!(pages::accept(work, 1).is_err());
    review.direction_correct = true;
    assert_eq!(
        pages::review(work, 1, &review)?,
        revayat_core::PageState::QaPassed
    );
    assert_eq!(pages::accept(work, 1)?, revayat_core::PageState::Accepted);
    Ok(())
}

#[test]
fn negative_review_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let review = preview_for_visual_review(work)?;
    pages::review(work, 1, &review)?;
    pages::accept(work, 1)?;
    assert_eq!(
        pages::status(work)?.pages[&1],
        revayat_core::PageState::Accepted
    );
    fs::write(work.join("previews/page-0001.docx"), b"replaced preview")?;
    assert_eq!(
        pages::status(work)?.pages[&1],
        revayat_core::PageState::Merged
    );
    assert!(pages::accept(work, 1).is_err());
    Ok(())
}

fn preview_for_visual_review(work: &Path) -> Result<pages::VisualReview, Box<dyn Error>> {
    save_book(work.join("book.json"), &source())?;
    let plan = pages::build(work, chunk::ChunkBudget::default())?;
    answer(&work.join("pages"), &plan.jobs[0].sheet)?;
    pages::merge(work, 1)?;
    let preview = pages::preview(work, 1)?;
    Ok(pages::VisualReview {
        preview_sha256: preview.sha256,
        visual_sha256: None,
        layout_matches: true,
        text_readable: true,
        direction_correct: true,
        images_preserved: true,
        notes_preserved: true,
    })
}

#[test]
fn pdf_page_plan_refuses_missing_source_before_creating_manifest() -> Result<(), Box<dyn Error>> {
    let work = tempfile::tempdir()?;
    let mut book = source();
    book.source_format = SourceFormat::Pdf;
    save_book(work.path().join("book.json"), &book)?;
    assert!(
        pages::build(work.path(), chunk::ChunkBudget::default())
            .is_err_and(|error| error.to_string().contains("source-missing"))
    );
    assert!(!work.path().join("pages/manifest.json").exists());
    Ok(())
}

#[test]
fn page_merge_retry_is_bounded_and_restores_only_its_own_source() -> Result<(), Box<dyn Error>> {
    let work = tempfile::tempdir()?;
    let book_path = work.path().join("book.json");
    save_book(&book_path, &source())?;
    let plan = pages::build(work.path(), chunk::ChunkBudget::default())?;
    for job in &plan.jobs {
        answer(&work.path().join("pages"), &job.sheet)?;
        pages::merge(work.path(), job.page)?;
    }
    let before = revayat_core::load_book(&book_path)?;
    let sheet = &plan.jobs[0].sheet;
    let reply_path = work.path().join("pages").join(sheet.reply_filename());
    let current = fs::read_to_string(&reply_path)?;
    fs::write(&reply_path, current.replace("شب آرام بود.", "شب ساکت بود."))?;
    pages::merge(work.path(), 1)?;
    let after = revayat_core::load_book(&book_path)?;
    assert_ne!(before.chapters[0], after.chapters[0]);
    assert_eq!(before.chapters[1], after.chapters[1]);
    let merged_bytes = fs::read(&book_path)?;
    fs::write(&reply_path, "invalid reply")?;
    assert!(pages::merge(work.path(), 1).is_err());
    fs::write(&reply_path, current)?;
    assert!(
        pages::merge(work.path(), 1).is_err_and(|error| error.to_string().contains("exhausted"))
    );
    assert_eq!(merged_bytes, fs::read(&book_path)?);
    let state = revayat_core::RunState::load(work.path())?;
    assert_eq!(state.pages[&1].attempts, revayat_core::MAX_REPAIR_ATTEMPTS);
    assert_eq!(
        state.pages[&1].last_failure.as_deref(),
        Some("merge-refused")
    );
    assert_eq!(state.pages[&2].attempts, 1);
    Ok(())
}

#[test]
fn editorial_is_bound_to_revision_and_retains_emphasis_and_locked_terms()
-> Result<(), Box<dyn Error>> {
    let work = tempfile::tempdir()?;
    let book = source();
    save_book(work.path().join("book.json"), &book)?;
    chunk::build_worksheets(
        &book,
        &work.path().join("chunks"),
        chunk::ChunkBudget::default(),
    )?;
    let meaning = editorial::meaning::sheets(work.path())?;
    let mut wrong = claims(&meaning);
    wrong.request = "foreign".into();
    assert!(editorial::meaning::record(work.path(), wrong, vec![]).is_err());
    editorial::meaning::record(work.path(), claims(&meaning), vec![])?;
    let locks = vec!["night".to_string()];
    let manifest = editorial::fluency::sheets(work.path(), &locks)?;
    let id = "b1".to_string();
    let bad = editorial::FluencyEdit {
        id: id.clone(),
        text: "changed night".into(),
    };
    assert!(editorial::fluency::record(work.path(), claims(&manifest), vec![bad]).is_err());
    let good = editorial::FluencyEdit {
        id,
        text: "**Quiet night, still night, long night.**".into(),
    };
    editorial::fluency::record(work.path(), claims(&manifest), vec![good])?;
    let proposal_path = work.path().join("fluency/review.json");
    let proposal = fs::read(&proposal_path)?;
    let report = editorial::fluency::apply(work.path())?;
    let published = work.path().join("book.json");
    let applied_book = fs::read(&published)?;
    let after = revayat_core::published_digest(&BookDocument::from_json(&applied_book)?)?;
    let journal = work.path().join("fluency/apply-pending.json");
    fs::write(
        &journal,
        serde_json::to_vec(&serde_json::json!({
            "before": manifest.revision,
            "after": after,
            "proposal": serde_json::from_slice::<serde_json::Value>(&proposal)?,
            "report": report,
        }))?,
    )?;
    fs::write(&proposal_path, proposal)?;
    assert_eq!(
        editorial::fluency::status(work.path())?,
        editorial::EditorialStatus::Pending
    );
    assert_eq!(editorial::fluency::apply(work.path())?, report);
    assert_eq!(fs::read(&published)?, applied_book);
    assert!(!journal.exists());
    assert!(editorial::fluency::apply(work.path()).is_err());
    let meaning = editorial::meaning::sheets(work.path())?;
    editorial::meaning::record(work.path(), claims(&meaning), vec![])?;
    assert_eq!(
        editorial::meaning::status(work.path())?,
        editorial::EditorialStatus::Accepted
    );
    Ok(())
}

#[test]
fn meaning_replay_preserves_history_and_repeated_unresolved_wording_stops()
-> Result<(), Box<dyn Error>> {
    let work = tempfile::tempdir()?;
    let book = source();
    save_book(work.path().join("book.json"), &book)?;
    chunk::build_worksheets(
        &book,
        &work.path().join("chunks"),
        chunk::ChunkBudget::default(),
    )?;
    let manifest = editorial::meaning::sheets(work.path())?;
    let response = vec![revayat_core::Finding::new(
        revayat_core::Severity::Error,
        "negation",
        "b1",
        "The clause needs a negative verb",
    )];
    let record = work.path().join("meaning/review.json");
    assert_eq!(
        editorial::meaning::record(work.path(), claims(&manifest), response.clone())?,
        editorial::EditorialStatus::ChangesRequested
    );
    let before = fs::read(&record)?;
    assert_eq!(
        editorial::meaning::record(work.path(), claims(&manifest), response)?,
        editorial::EditorialStatus::ChangesRequested
    );
    assert_eq!(fs::read(&record)?, before);
    let repeated = vec![revayat_core::Finding::new(
        revayat_core::Severity::Error,
        "negation",
        "b1",
        "The same verb remains affirmative",
    )];
    assert_eq!(
        editorial::meaning::record(work.path(), claims(&manifest), repeated)?,
        editorial::EditorialStatus::Refused
    );
    assert_eq!(
        editorial::meaning::status(work.path())?,
        editorial::EditorialStatus::Refused
    );
    Ok(())
}

#[test]
fn qa_reports_untranslated_book_and_accepts_structurally_sound_target() -> Result<(), Box<dyn Error>>
{
    let work = tempfile::tempdir()?;
    let book = source();
    assert!(!qa::qa_check(&book).ok());
    save_book(work.path().join("book.json"), &book)?;
    let dir = work.path().join("chunks");
    let manifest = chunk::build_worksheets(&book, &dir, chunk::ChunkBudget::default())?;
    for sheet in &manifest.sheets {
        answer(&dir, sheet)?;
    }
    merge::merge_work_dir(work.path())?;
    let merged = fs::read(work.path().join("book.json"))?;
    assert!(merge::merge_work_dir(work.path())?.applied.is_empty());
    assert_eq!(fs::read(work.path().join("book.json"))?, merged);
    let target = revayat_core::load_book(work.path().join("book.json"))?;
    assert!(qa::qa_check(&target).ok());
    assert!(!qa::qa_work_dir(work.path())?.ok());
    Ok(())
}

#[test]
fn compares_png_pixels_and_rejects_blank_or_wrong_aspect_pages() -> Result<(), Box<dyn Error>> {
    let work = tempfile::tempdir()?;
    let a = work.path().join("a.png");
    let b = work.path().join("b.png");
    let delta = work.path().join("diff.png");
    let mut ink = image::RgbImage::from_pixel(20, 30, image::Rgb([255, 255, 255]));
    ink.put_pixel(5, 5, image::Rgb([0, 0, 0]));
    ink.save(&a)?;
    ink.save(&b)?;
    let identical = render::render_qa(&a, &b, Some(&delta))?;
    assert!(identical.ok && identical.mean_difference == 0.0 && delta.is_file());
    image::RgbImage::from_pixel(30, 20, image::Rgb([255, 255, 255])).save(&b)?;
    let bad = render::render_qa(&a, &b, None)?;
    assert!(!bad.ok && bad.target_blank && !bad.aspect_matches);
    Ok(())
}

#[test]
fn doctor_json_reports_binary_target_and_available_host_packages() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let report = serde_json::to_value(doctor::run_doctor(Some(&root)))?;
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["requires_python"], false);
    assert_eq!(
        report["manifests"].as_object().map(|value| value.len()),
        Some(13)
    );
    assert!(
        report["manifests"]
            .as_object()
            .is_some_and(|m| m.values().all(|v| v == true))
    );
    assert!(
        report["build_target"]
            .as_str()
            .is_some_and(|value| value.contains(std::env::consts::ARCH))
    );
    Ok(())
}

#[test]
fn doctor_assets_case() -> Result<(), Box<dyn Error>> {
    let repo = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let skill = repo.path().join("skills/revayat-novel");
    let font = skill.join("assets/fonts/vazirmatn");
    fs::create_dir_all(&font)?;
    fs::create_dir_all(skill.join("references"))?;
    fs::write(font.join("Vazirmatn-Regular.ttf"), [])?;
    fs::write(skill.join("references/review-contracts.md"), [])?;
    fs::write(repo.path().join("plugin.json"), r#"{"version":"0.0.0"}"#)?;
    let report = serde_json::to_value(doctor::run_doctor(Some(repo.path())))?;
    assert_eq!(report["fonts"]["Vazirmatn-Regular.ttf"], true);
    assert_eq!(report["manifests"]["universal"], true);
    assert_eq!(report["integrity"]["fonts"]["Vazirmatn-Regular.ttf"], false);
    assert_eq!(report["integrity"]["manifests"]["universal"], false);
    assert_eq!(
        report["integrity"]["guides"]["references/review-contracts.md"],
        false
    );
    assert_eq!(report["integrity"]["valid"], false);
    Ok(())
}

#[test]
fn doctor_assets_control() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let repo = serde_json::to_value(doctor::run_doctor(Some(&root)))?;
    assert_eq!(repo["integrity"]["valid"], true);

    let standalone = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let source = root.join("skills/revayat-novel");
    let subset = standalone.path();
    fs::create_dir_all(subset.join("assets/fonts/vazirmatn"))?;
    fs::copy(source.join("SKILL.md"), subset.join("SKILL.md"))?;
    let regular = "assets/fonts/vazirmatn/Vazirmatn-Regular.ttf";
    fs::copy(source.join(regular), subset.join(regular))?;
    let report = serde_json::to_value(doctor::run_doctor(Some(subset)))?;
    assert_eq!(report["fonts"]["Vazirmatn-Regular.ttf"], true);
    assert_eq!(report["integrity"]["fonts"]["Vazirmatn-Regular.ttf"], true);
    assert_eq!(
        report["integrity"]["manifests"]
            .as_object()
            .map(|map| map.len()),
        Some(0)
    );
    assert_eq!(report["integrity"]["valid"], false);
    Ok(())
}

#[test]
fn diagnostic_tools_case() -> Result<(), Box<dyn Error>> {
    let expected = revayat_ingest::locate_tesseract();
    for root in [
        None,
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")),
    ] {
        let report = doctor::run_doctor(root.as_deref());
        assert_eq!(report.optional_tools.get("tesseract"), Some(&expected));
    }
    Ok(())
}

#[test]
fn diagnostic_tools_control() -> Result<(), Box<dyn Error>> {
    let standalone = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let root = standalone.path();
    fs::write(root.join("SKILL.md"), "Synthetic standalone skill.")?;
    let report = doctor::run_doctor(Some(root));
    assert_eq!(report.skill_root.as_deref(), Some(root));
    assert_eq!(
        report.optional_tools.get("tesseract"),
        Some(&revayat_ingest::locate_tesseract())
    );
    assert!(report.fonts.values().all(|present| !present));
    Ok(())
}
