use std::{error::Error, fs, path::Path};

use revayat_core::{
    Block, BookDocument, Chapter, SourceFormat, TextRun, load_book, save_book, sha256_bytes,
};
use revayat_persian::glossary::{self, Glossary, make_entry};
use revayat_pipeline::{
    chunk::{self, ChunkBudget, Worksheet, estimate_tokens},
    editorial::{glossary_review, meaning},
    merge, pages,
    prompt::PromptOptions,
    qa,
};

type TestResult = Result<(), Box<dyn Error>>;

#[path = "prompt_binding/page_allocation.rs"]
mod page_allocation;

fn source() -> BookDocument {
    let mut book = BookDocument::new(
        SourceFormat::Text,
        sha256_bytes(b"context test"),
        "Letters",
        "en",
    );
    for (index, title, content) in [
        (1, "First chapter", "Ali carried a letter."),
        (2, "Later chapter", "Nora opened the window."),
    ] {
        book.chapters.push(Chapter {
            id: format!("ch{index}"),
            index,
            title: title.into(),
            blocks: vec![Block::Paragraph {
                page_break_before: None,
                id: format!("b{index}"),
                runs: vec![TextRun {
                    text: content.into(),
                    ..Default::default()
                }],
                style: None,
                align: None,
                rtl: false,
            }],
            ..Default::default()
        });
    }
    book
}

fn reply(dir: &Path, sheet: &Worksheet, first: &str) -> TestResult {
    let mut answer = sheet.clone();
    answer.context = None;
    for unit in &mut answer.units {
        unit.text = if unit.id == "b1" {
            first
        } else {
            "پنجره باز شد."
        }
        .into();
    }
    fs::write(dir.join(answer.reply_filename()), answer.to_markdown())?;
    Ok(())
}

#[test]
fn chunk_binds_worksheet_context_and_charges_its_full_envelope() -> TestResult {
    let work = tempfile::tempdir()?;
    let root = work.path();
    let book = source();
    let book_path = root.join("book.json");
    save_book(&book_path, &book)?;
    let voice_path = root.join("voice.txt");
    fs::write(&voice_path, "Keep narration understated.")?;
    let glossary_path = root.join("glossary.json");
    let mut glossary = Glossary::default();
    let mut entry = make_entry(1, "Ali", "person", 1, []);
    entry.locked = true;
    entry.target = "علی".into();
    glossary.entries.push(entry);
    fs::write(&glossary_path, serde_json::to_vec(&glossary)?)?;
    let options = PromptOptions {
        glossary: Some(glossary_path.clone()),
        voice: Some(voice_path.clone()),
        neighbors: 2,
    };
    let budget = ChunkBudget {
        max_chars: 1500,
        max_tokens: 550,
    };
    let chunks = root.join("chunks");
    let legacy = chunk::build_worksheets(&book, &root.join("legacy"), budget)?;
    assert!(
        legacy
            .sheets
            .iter()
            .all(|sheet| sheet.request.starts_with("sheet1:") && sheet.context.is_none())
    );
    let manifest = chunk::build_worksheets_with_prompt(&book, &chunks, budget, &options)?;
    assert_eq!(
        manifest,
        chunk::build_worksheets_with_prompt(&book, &chunks, budget, &options)?
    );
    for sheet in &manifest.sheets {
        let request = fs::read_to_string(chunks.join(format!("{}.md", sheet.id)))?;
        assert_eq!(Worksheet::from_markdown(&request)?, *sheet);
        let mut envelope = sheet.clone();
        envelope.context = None;
        for unit in &mut envelope.units {
            unit.text.clear();
        }
        let envelope = envelope.to_markdown();
        assert!(request.chars().count() + envelope.chars().count() <= budget.max_chars);
        assert!(estimate_tokens(&request) + estimate_tokens(&envelope) <= budget.max_tokens);
        assert!(
            sheet.request.starts_with("sheet2:") && request.contains("Keep narration understated.")
        );
        if sheet.units.iter().any(|unit| unit.id == "b1") {
            assert!(request.contains("علی") && request.contains("Nora opened the window."));
        }
        reply(&chunks, sheet, "رضا نامه را آورد.")?;
    }
    let sheet = &manifest.sheets[0];
    let issued_path = chunks.join(format!("{}.md", sheet.id));
    let issued = fs::read(&issued_path)?;
    fs::write(&issued_path, b"manually changed worksheet")?;
    assert!(chunk::chunk_status(&book, &chunks).is_err());
    assert!(merge::merge_work_dir(root).is_err());
    fs::write(&issued_path, issued)?;
    let reply_path = chunks.join(sheet.reply_filename());
    let exact_reply = fs::read_to_string(&reply_path)?;
    let mut replaced = Worksheet::from_markdown(&exact_reply)?;
    replaced.context = Some("{\"voice_brief\":\"changed\"}".into());
    fs::write(&reply_path, replaced.to_markdown())?;
    assert_eq!(chunk::chunk_status(&book, &chunks)?.invalid, 1);
    assert!(merge::merge_work_dir(root).is_err());
    fs::write(&reply_path, exact_reply)?;
    fs::write(&voice_path, "Keep narration dramatic.")?;
    let original = fs::read(&book_path)?;
    assert!(chunk::chunk_status(&book, &chunks).is_err());
    assert!(merge::merge_work_dir(root).is_err());
    assert_eq!(fs::read(&book_path)?, original);
    fs::write(&voice_path, "Keep narration understated.")?;
    merge::merge_work_dir(root)?;
    assert!(
        qa::qa_work_dir(root)?
            .report
            .findings
            .iter()
            .any(|finding| finding.code == "worksheet-glossary")
    );
    for sheet in &manifest.sheets {
        reply(&chunks, sheet, "علی نامه را آورد.")?;
    }
    merge::merge_work_dir(root)?;
    assert!(
        qa::qa_work_dir(root)?
            .report
            .findings
            .iter()
            .all(|finding| finding.code != "worksheet-glossary")
    );
    meaning::sheets(root)?;
    fs::remove_file(glossary_path)?;
    assert!(meaning::sheets(root).is_err());
    assert!(qa::qa_work_dir(root).is_err());
    Ok(())
}

#[test]
fn worksheet_files_case() -> TestResult {
    for paged in [false, true] {
        let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = temp.path();
        let book = source();
        save_book(work.join("book.json"), &book)?;
        let budget = ChunkBudget::default();
        let (dir, sheet) = if paged {
            let plan = pages::build(work, budget)?;
            (work.join("pages"), plan.jobs[0].sheet.clone())
        } else {
            let dir = work.join("chunks");
            let manifest = chunk::build_worksheets(&book, &dir, budget)?;
            (dir, manifest.sheets[0].clone())
        };
        for extension in ["md", "json"] {
            let path = dir.join(format!("{}.{}", sheet.id, extension));
            let original = fs::read_to_string(&path)?;
            let changed = original.replace("Ali carried a letter.", "Ali carried a parcel.");
            assert_ne!(changed, original);
            fs::write(&path, changed)?;
            let result = if paged {
                pages::status(work).map(|_| ())
            } else {
                chunk::chunk_status(&book, &dir).map(|_| ())
            };
            assert!(
                matches!(result, Err(revayat_pipeline::PipelineError::Stale(stale)) if stale == path)
            );
            fs::write(path, original)?;
        }
    }
    Ok(())
}

#[test]
fn worksheet_files_control() -> TestResult {
    for paged in [false, true] {
        let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = temp.path();
        let book = source();
        save_book(work.join("book.json"), &book)?;
        let budget = ChunkBudget::default();
        let (dir, sheet) = if paged {
            let plan = pages::build(work, budget)?;
            (work.join("pages"), plan.jobs[0].sheet.clone())
        } else {
            let dir = work.join("chunks");
            let manifest = chunk::build_worksheets(&book, &dir, budget)?;
            (dir, manifest.sheets[0].clone())
        };
        let path = dir.join(format!("{}.json", sheet.id));
        let original = fs::read(&path)?;
        fs::remove_file(&path)?;
        if paged {
            assert!(pages::status(work).is_err());
            assert_eq!(pages::build(work, budget)?.jobs[0].sheet, sheet);
            pages::status(work)?;
        } else {
            assert!(chunk::chunk_status(&book, &dir).is_err());
            assert_eq!(
                chunk::build_worksheets(&book, &dir, budget)?.sheets[0],
                sheet
            );
            chunk::chunk_status(&book, &dir)?;
        }
        assert_eq!(fs::read(&path)?, original);
        assert!(sheet.request.starts_with("sheet1:"));
    }
    Ok(())
}

#[test]
fn glossary_locks_case() -> TestResult {
    let work = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let root = work.path();
    let book = source();
    save_book(root.join("book.json"), &book)?;
    let budget = ChunkBudget::default();
    chunk::build_worksheets(&book, &root.join("chunks"), budget)?;
    let path = root.join("glossary.json");
    let prompt = PromptOptions {
        glossary: Some(path.clone()),
        ..Default::default()
    };
    for (name, id, source, target, later_form) in [
        ("empty-rendering", "g0001", "Ali", "", ""),
        ("blank-later-form", "g0001", "Ali", "علی", " \t"),
        ("blank-source", "g0001", " \t", "علی", ""),
        ("blank-id", " \t", "Ali", "علی", ""),
        ("duplicate-id", "g0002", "Ali", "علی", ""),
    ] {
        let mut locked = make_entry(1, source, "person", 1, []);
        locked.locked = true;
        locked.id = id.into();
        locked.target = target.into();
        locked.later_form = later_form.into();
        let glossary = Glossary {
            entries: vec![locked, make_entry(2, "Nora", "person", 1, [])],
            ..Default::default()
        };
        fs::write(&path, serde_json::to_vec(&glossary)?)?;
        let output = root.join(name);
        assert!(
            chunk::build_worksheets_with_prompt(&book, &output, budget, &prompt).is_err(),
            "{name}"
        );
        assert!(!output.exists(), "{name}");
        assert!(glossary::load(&path).is_err(), "{name}");
        assert!(glossary_review(root, &glossary).is_err(), "{name}");
    }
    Ok(())
}

#[test]
fn glossary_locks_control() -> TestResult {
    let work = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let root = work.path();
    let book = source();
    save_book(root.join("book.json"), &book)?;
    let budget = ChunkBudget::default();
    chunk::build_worksheets(&book, &root.join("chunks"), budget)?;
    let path = root.join("glossary.json");
    let prompt = PromptOptions {
        glossary: Some(path.clone()),
        ..Default::default()
    };
    for (name, locked, later_form) in [("candidate", false, ""), ("later-form", true, "علی")] {
        let mut entry = make_entry(1, "Ali", "person", 1, []);
        entry.locked = locked;
        entry.later_form = later_form.into();
        let glossary = Glossary {
            entries: vec![entry],
            ..Default::default()
        };
        fs::write(&path, serde_json::to_vec(&glossary)?)?;
        assert_eq!(glossary::load(&path)?, glossary, "{name}");
        let manifest =
            chunk::build_worksheets_with_prompt(&book, &root.join(name), budget, &prompt)?;
        assert_eq!(
            manifest
                .sheets
                .iter()
                .any(|sheet| sheet.to_markdown().contains("علی")),
            locked,
            "{name}"
        );
        let findings = glossary_review(root, &glossary)?;
        assert_eq!(
            findings.iter().any(|finding| finding.contains("علی")),
            locked,
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn glossary_review_reports_a_styled_introduction_without_rewriting_the_book() -> TestResult {
    let work = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let root = work.path();
    let path = root.join("book.json");
    let mut book = source();
    save_book(&path, &book)?;
    chunk::build_worksheets(&book, &root.join("chunks"), ChunkBudget::default())?;
    let Block::Paragraph { runs, .. } = &mut book.chapters[0].blocks[0] else {
        return Err("source fixture needs a paragraph".into());
    };
    *runs = vec![
        TextRun {
            text: "علی".into(),
            bold: true,
            ..Default::default()
        },
        TextRun {
            text: " کریمی آمد.".into(),
            ..Default::default()
        },
    ];
    save_book(&path, &book)?;
    let before = fs::read(&path)?;
    let mut entry = make_entry(1, "Ali", "person", 1, []);
    entry.locked = true;
    entry.target = "علی کریمی".into();
    entry.first_form = "علی کریمی (Ali)".into();
    let glossary = Glossary {
        entries: vec![entry],
        ..Default::default()
    };
    assert_eq!(
        glossary_review(root, &glossary)?,
        ["b1: locked term introduction differs from policy"]
    );
    assert_eq!(fs::read(&path)?, before);
    Ok(())
}

#[test]
fn source_language_guides_worksheet_terms_and_review() -> TestResult {
    for (language, term, content, approved, ambiguous) in [
        ("ko-KR", "민수", "민수는 책을 읽었다.", true, false),
        ("zh", "长安", "新长安街", false, true),
        ("en", "Ali", "Alice went home.", false, false),
    ] {
        let work = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let root = work.path();
        let mut book = source();
        book.language = language.into();
        let Block::Paragraph { runs, .. } = &mut book.chapters[0].blocks[0] else {
            return Err("source fixture needs a paragraph".into());
        };
        runs[0].text = content.into();
        if language == "en" {
            book.chapters.truncate(1);
        }
        save_book(root.join("book.json"), &book)?;
        let mut entry = make_entry(1, term, "person", 1, []);
        entry.locked = true;
        entry.target = "نام".into();
        let glossary = Glossary {
            entries: vec![entry],
            voices: vec![glossary::Voice {
                character: term.into(),
                entry: "g0001".into(),
                register: "informal".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let path = root.join("glossary.json");
        fs::write(&path, serde_json::to_vec(&glossary)?)?;
        let prompt = PromptOptions {
            glossary: Some(path),
            ..Default::default()
        };
        let manifest = chunk::build_worksheets_with_prompt(
            &book,
            &root.join("chunks"),
            ChunkBudget::default(),
            &prompt,
        )?;
        let sheet = manifest
            .sheets
            .iter()
            .find(|sheet| sheet.units.iter().any(|unit| unit.id == "b1"))
            .ok_or("missing first worksheet")?;
        let context: serde_json::Value =
            serde_json::from_str(sheet.context.as_deref().ok_or("missing context")?)?;
        assert_eq!(
            context["terms"]
                .as_str()
                .is_some_and(|terms| terms.contains("نام")),
            approved,
            "{language}"
        );
        assert_eq!(
            context["voice_cards"]
                .as_str()
                .is_some_and(|cards| cards.contains("informal")),
            approved,
            "{language}"
        );
        let findings = glossary_review(root, &glossary)?;
        assert_eq!(
            findings
                .iter()
                .any(|finding| finding.contains("missing locked rendering")),
            approved,
            "{language}"
        );
        assert_eq!(
            findings
                .iter()
                .any(|finding| finding.contains("ambiguous") && finding.contains(term)),
            ambiguous,
            "{language}"
        );
    }
    Ok(())
}

#[test]
fn pages_refuse_changed_neighbor_and_keep_unchanged_replies() -> TestResult {
    let work = tempfile::tempdir()?;
    let root = work.path();
    let original = source();
    let book_path = root.join("book.json");
    save_book(&book_path, &original)?;
    let voice = root.join("voice.txt");
    fs::write(&voice, "Narrate in a restrained register.")?;
    let prompt = PromptOptions {
        voice: Some(voice.clone()),
        neighbors: 2,
        ..Default::default()
    };
    let budget = ChunkBudget {
        max_chars: 1400,
        max_tokens: 550,
    };
    let plan = pages::build_with_prompt(root, budget, &prompt)?;
    for job in &plan.jobs {
        for sheet in std::iter::once(&job.sheet).chain(&job.additional_sheets) {
            assert!(
                sheet
                    .to_markdown()
                    .contains("Narrate in a restrained register.")
            );
            reply(&root.join("pages"), sheet, "علی نامه را آورد.")?;
        }
    }
    let first_sheet = &plan.jobs[0].sheet;
    let answer_path = root.join("pages").join(first_sheet.reply_filename());
    let answer = fs::read(&answer_path)?;
    let mut changed = original.clone();
    changed.chapters[1].title = "Other chapter".into();
    save_book(&book_path, &changed)?;
    let changed_bytes = fs::read(&book_path)?;
    assert!(pages::status(root).is_err_and(|error| error.to_string().contains("neighbor")));
    assert!(pages::merge(root, 1).is_err_and(|error| error.to_string().contains("neighbor")));
    assert_eq!(fs::read(&book_path)?, changed_bytes);
    assert_eq!(fs::read(&answer_path)?, answer);
    save_book(&book_path, &original)?;
    pages::merge(root, 1)?;
    assert_eq!(load_book(&book_path)?.chapters[1], original.chapters[1]);
    fs::write(voice, "Change the approved register.")?;
    assert!(pages::preview(root, 1).is_err());
    Ok(())
}

#[test]
fn an_oversized_voice_brief_cannot_publish_worksheets() -> TestResult {
    let work = tempfile::tempdir()?;
    let voice = work.path().join("voice.txt");
    fs::write(&voice, "Keep this readable. ".repeat(100))?;
    let prompt = PromptOptions {
        voice: Some(voice),
        ..Default::default()
    };
    let book = source();
    let chunks = work.path().join("chunks");
    let budget = ChunkBudget {
        max_chars: 750,
        max_tokens: 300,
    };
    assert!(chunk::build_worksheets_with_prompt(&book, &chunks, budget, &prompt).is_err());
    assert!(!chunks.exists());
    save_book(work.path().join("book.json"), &book)?;
    assert!(pages::build_with_prompt(work.path(), budget, &prompt).is_err());
    assert!(!work.path().join("pages/manifest.json").exists());
    Ok(())
}
