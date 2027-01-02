use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use revayat_core::{Block, BookDocument, Chapter, SourceFormat, TextRun, load_book, save_book};
use revayat_persian::glossary::{Glossary, GlossaryEntry};
use revayat_pipeline::{
    batch::BatchManifest,
    chunk::{ChunkStatus, Worksheet, WorksheetManifest},
    editorial::{EditorialManifest, EditorialStatus, ReviewClaims},
    pages::{PagePlan, VisualReview},
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

struct Workspace(tempfile::TempDir);

#[test]
fn glossary_required_case() -> TestResult {
    let w = Workspace::new(1, SourceFormat::Text)?;
    fs::write(w.path("text.txt"), "A short book")?;
    for command in [
        &[
            "glossary",
            "terms-for",
            "--glossary",
            "absent.json",
            "text.txt",
            "--json",
        ][..],
        &["glossary", "count", "work", "--glossary", "absent.json"],
        &["glossary", "check", "work", "--glossary", "absent.json"],
    ] {
        w.refuses(command, "read glossary")?;
        assert!(!w.path("absent.json").exists());
    }
    Ok(())
}

#[test]
fn glossary_required_control() -> TestResult {
    let w = Workspace::new(1, SourceFormat::Text)?;
    fs::write(w.path("text.txt"), "A short book")?;
    w.chunks("work")?;
    assert!(
        revayat_persian::glossentry::load(&w.path("new.json"))?
            .entries
            .is_empty()
    );
    assert!(!w.path("new.json").exists());
    revayat_persian::glossentry::save(&Glossary::default(), &w.path("new.json"))?;
    for name in ["empty.json", "new.json"] {
        if name == "empty.json" {
            w.write(name, &Glossary::default())?;
        }
        let terms: Vec<Value> = w.ok(&[
            "glossary",
            "terms-for",
            "--glossary",
            name,
            "text.txt",
            "--json",
        ])?;
        assert!(terms.is_empty());
        let findings: Vec<String> =
            w.ok(&["glossary", "check", "work", "--glossary", name, "--json"])?;
        assert!(findings.is_empty());
        let output = w.run(&["glossary", "count", "work", "--glossary", name])?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            revayat_persian::glossentry::load(&w.path(name))?
                .entries
                .is_empty()
        );
    }
    Ok(())
}

#[test]
fn source_locale_case() -> TestResult {
    let w = Workspace(tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?);
    fs::write(w.path("text.txt"), "物語")?;
    let _: Value = w.ok(&["extract", "text.txt", "--out", "default", "--json"])?;
    assert_eq!(load_book(w.path("default/book.json"))?.language, "en");
    let help = w.run(&["extract", "--help"])?;
    assert!(help.status.success());
    assert!(String::from_utf8(help.stdout)?.contains("Plain text defaults to en"));
    Ok(())
}

#[test]
fn source_locale_control() -> TestResult {
    let w = Workspace(tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?);
    fs::write(w.path("text.md"), "物語")?;
    for (tag, output) in [("ja", "japanese"), ("zh-Hant", "chinese")] {
        let _: Value = w.ok(&[
            "extract",
            "text.md",
            "--out",
            output,
            "--source-lang",
            tag,
            "--json",
        ])?;
        assert_eq!(load_book(w.path(output).join("book.json"))?.language, tag);
    }
    w.refuses(
        &[
            "extract",
            "text.md",
            "--out",
            "invalid",
            "--source-lang",
            "ja--JP",
        ],
        "invalid source language",
    )?;
    assert!(!w.path("invalid").exists());
    Ok(())
}

#[test]
fn source_language_is_explicit_and_checked_before_writing() -> TestResult {
    let w = Workspace(tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?);
    fs::write(w.path("text.txt"), "故事")?;
    w.refuses(
        &[
            "extract",
            "text.txt",
            "--out",
            "work",
            "--source-lang",
            "zh--TW",
        ],
        "invalid source language",
    )?;
    assert!(!w.path("work").exists());
    let _: Value = w.ok(&[
        "extract",
        "text.txt",
        "--out",
        "work",
        "--source-lang",
        "zh-Hant",
        "--json",
    ])?;
    assert_eq!(load_book(w.path("work/book.json"))?.language, "zh-Hant");
    Ok(())
}

impl Workspace {
    fn new(chapters: u32, format: SourceFormat) -> TestResult<Self> {
        let workspace = Self(tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?);
        fs::create_dir(workspace.path("work"))?;
        let mut book = BookDocument::new(
            format,
            revayat_core::sha256_bytes(b"Original test fixture"),
            "A short book",
            "en",
        );
        for index in 1..=chapters {
            book.chapters.push(Chapter {
                id: format!("ch{index}"),
                title: format!("Chapter {index}"),
                index,
                blocks: vec![Block::Paragraph {
                    page_break_before: None,
                    id: format!("b{index}"),
                    style: None,
                    align: None,
                    rtl: false,
                    runs: vec![TextRun {
                        text: if index == 1 {
                            "Ali carried a letter."
                        } else {
                            "Nora opened a window."
                        }
                        .into(),
                        bold: true,
                        ..TextRun::default()
                    }],
                }],
                ..Chapter::default()
            });
        }
        save_book(workspace.path("work/book.json"), &book)?;
        Ok(workspace)
    }

    fn path(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.0.path().join(relative)
    }

    fn run(&self, args: &[&str]) -> TestResult<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_revayat-novel"))
            .current_dir(self.0.path())
            .args(["--log-dir", "."])
            .args(args)
            .output()?)
    }

    fn ok<T: DeserializeOwned>(&self, args: &[&str]) -> TestResult<T> {
        let output = self.run(args)?;
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(serde_json::from_slice(&output.stdout)?)
    }

    fn refuses(&self, args: &[&str], detail: &str) -> TestResult {
        let output = self.run(args)?;
        let message = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {message}");
        assert!(
            message.contains(detail),
            "{args:?}: expected {detail:?}, got {message:?}"
        );
        Ok(())
    }

    fn write(&self, path: &str, value: &impl Serialize) -> TestResult {
        fs::write(self.path(path), serde_json::to_vec(value)?)?;
        Ok(())
    }

    fn chunks(&self, work: &str) -> TestResult<WorksheetManifest> {
        self.ok(&["chunk", "build", work, "--json"])
    }

    fn answers(&self, dir: &str, sheets: &[Worksheet], body: &str) -> TestResult {
        for sheet in sheets {
            let mut reply = sheet.clone();
            for unit in &mut reply.units {
                unit.text = if unit.id.starts_with('b') {
                    format!("**{body}**")
                } else {
                    "فصل".into()
                };
            }
            fs::write(
                self.path(dir).join(reply.reply_filename()),
                reply.to_markdown(),
            )?;
        }
        Ok(())
    }

    fn claims(&self, stage: &str) -> TestResult<ReviewClaims> {
        let manifest: EditorialManifest = self.ok(&[stage, "sheets", "work"])?;
        Ok(ReviewClaims {
            request: manifest.request,
            sheets: manifest
                .sheets
                .into_iter()
                .map(|sheet| sheet.request)
                .collect(),
            reviewed: manifest.units.into_iter().map(|unit| unit.id).collect(),
        })
    }

    fn translated(&self, body: &str) -> TestResult<WorksheetManifest> {
        let plan = self.chunks("work")?;
        self.answers("work/chunks", &plan.sheets, body)?;
        let _: Value = self.ok(&["merge", "work", "--json"])?;
        Ok(plan)
    }
}

#[test]
fn chunk_cli_reports_bad_reply_and_preserves_the_current_book() -> TestResult {
    let workspace = Workspace::new(1, SourceFormat::Text)?;
    let plan = workspace.chunks("work")?;
    let status: ChunkStatus = workspace.ok(&["chunk", "status", "work", "--json"])?;
    assert_eq!(status.pending, plan.sheets.len());

    workspace.answers("work/chunks", &plan.sheets, "علی نامه‌ای آورد.")?;
    let sheet = plan.sheets.first().ok_or("expected a worksheet")?;
    let reply = workspace.path("work/chunks").join(sheet.reply_filename());
    let correct = fs::read_to_string(&reply)?;
    fs::write(&reply, format!("{correct}@@ b1 paragraph\nduplicate\n"))?;
    let invalid: ChunkStatus = workspace.ok(&["chunk", "status", "work", "--json"])?;
    assert_eq!(invalid.invalid, 1);
    let book_path = workspace.path("work/book.json");
    let snapshot = fs::read(&book_path)?;
    workspace.refuses(&["merge", "work", "--json"], "duplicate assignment: b1")?;
    assert_eq!(fs::read(&book_path)?, snapshot);

    fs::write(&reply, &correct)?;
    let report: Value = workspace.ok(&["merge", "work", "--json"])?;
    assert!(
        report["applied"]
            .as_array()
            .is_some_and(|ids| ids.contains(&json!("b1")))
    );
    let translated = load_book(&book_path)?;
    let run = &translated.chapters[0].blocks[0].runs()[0];
    assert_eq!(run.text, "علی نامه‌ای آورد.");
    assert!(run.bold);
    let merged: ChunkStatus = workspace.ok(&["chunk", "status", "work", "--json"])?;
    assert_eq!(merged.merged, plan.sheets.len());

    let snapshot = fs::read(&book_path)?;
    fs::write(
        &reply,
        correct.replace(&sheet.request, "sheet1:old-request"),
    )?;
    workspace.refuses(&["merge", "work", "--json"], "stale artifact")?;
    assert_eq!(fs::read(&book_path)?, snapshot);
    Ok(())
}

#[test]
fn custom_chunks_case() -> TestResult {
    for path in ["work/assigned", "assigned"] {
        let workspace = Workspace::new(1, SourceFormat::Text)?;
        let plan: WorksheetManifest =
            workspace.ok(&["chunk", "build", "work", "--out", path, "--json"])?;
        workspace.answers(path, &plan.sheets, "علی نامه‌ای آورد.")?;
        let status: ChunkStatus = workspace.ok(&["chunk", "status", "work", "--json"])?;
        assert_eq!(status.answered, plan.sheets.len());
        let _: Value = workspace.ok(&["merge", "work", "--json"])?;
        let review: EditorialManifest = workspace.ok(&["meaning", "sheets", "work"])?;
        assert!(review.units.iter().any(|unit| unit.id == "b1"));

        let manifest = workspace.path(path).join("manifest.json");
        let default = workspace.path("work/chunks");
        fs::create_dir(&default)?;
        fs::copy(&manifest, default.join("manifest.json"))?;
        let before = fs::read(workspace.path("work/book.json"))?;
        workspace.refuses(&["merge", "work", "--json"], "competing chunk")?;
        assert_eq!(fs::read(workspace.path("work/book.json"))?, before);
    }
    Ok(())
}

#[test]
fn custom_chunks_control() -> TestResult {
    let workspace = Workspace::new(1, SourceFormat::Text)?;
    let plan = workspace.translated("علی نامه‌ای آورد.")?;
    let status: ChunkStatus = workspace.ok(&["chunk", "status", "work", "--json"])?;
    assert_eq!(status.merged, plan.sheets.len());
    let review: EditorialManifest = workspace.ok(&["meaning", "sheets", "work"])?;
    assert!(review.units.iter().any(|unit| unit.id == "b1"));
    Ok(())
}

#[test]
fn editorial_cli_needs_current_meaning_and_complete_fluency_claims() -> TestResult {
    let workspace = Workspace::new(1, SourceFormat::Text)?;
    workspace.translated("علی نامه‌ای آورد.")?;
    workspace.write("findings.json", &json!([]))?;
    workspace.write(
        "edits.json",
        &json!([{"id":"b1","text":"**علی نامه را آورد.**"}]),
    )?;
    let meaning = workspace.claims("meaning")?;
    let fluency = workspace.claims("fluency")?;
    workspace.write("fluency-claims.json", &fluency)?;
    let record_fluency = [
        "fluency",
        "record",
        "work",
        "--claims",
        "fluency-claims.json",
        "--edits",
        "edits.json",
    ];
    workspace.refuses(&record_fluency, "meaning")?;
    assert!(!workspace.path("work/fluency/review.json").exists());

    let mut incomplete = meaning.clone();
    incomplete.sheets.clear();
    workspace.write("meaning-claims.json", &incomplete)?;
    let record_meaning = [
        "meaning",
        "record",
        "work",
        "--claims",
        "meaning-claims.json",
        "--findings",
        "findings.json",
    ];
    workspace.refuses(&record_meaning, "every current sheet")?;
    workspace.write("meaning-claims.json", &meaning)?;
    assert_eq!(
        workspace.ok::<EditorialStatus>(&record_meaning)?,
        EditorialStatus::Accepted
    );
    assert_eq!(
        workspace.ok::<EditorialStatus>(&record_fluency)?,
        EditorialStatus::ChangesRequested
    );
    let report: Value = workspace.ok(&["fluency", "apply", "work"])?;
    assert_eq!(report["applied"], json!(["b1"]));
    assert_eq!(
        workspace.ok::<EditorialStatus>(&["meaning", "status", "work"])?,
        EditorialStatus::Stale
    );
    workspace.refuses(&record_meaning, "stale artifact")?;
    let book = load_book(workspace.path("work/book.json"))?;
    assert_eq!(
        book.chapters[0].blocks[0].runs()[0].text,
        "علی نامه را آورد."
    );
    Ok(())
}

#[test]
fn glossary_cli_compares_the_book_to_locked_source_terms_and_falint_keeps_style() -> TestResult {
    let workspace = Workspace::new(1, SourceFormat::Text)?;
    let plan = workspace.translated("رضا نامه آورد. او می رود، كتاب را هم می‌آورد.")?;
    let check = [
        "glossary",
        "check",
        "work",
        "--glossary",
        "names.json",
        "--json",
    ];
    workspace.refuses(&check, "read glossary names.json")?;
    let mut glossary = Glossary::default();
    glossary.entries.push(GlossaryEntry {
        locked: true,
        target: "علی".into(),
        ..revayat_persian::glossary::make_entry(1, "Ali", "person", 1, [])
    });
    workspace.write("names.json", &glossary)?;
    let outcome = workspace.run(&check)?;
    assert_eq!(outcome.status.code(), Some(1));
    let problems: Vec<String> = serde_json::from_slice(&outcome.stdout)?;
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("b1") && problem.contains("علی"))
    );

    workspace.answers(
        "work/chunks",
        &plan.sheets,
        "علی نامه آورد. او می رود، كتاب را هم می‌آورد.",
    )?;
    let _: Value = workspace.ok(&["merge", "work", "--json"])?;
    assert!(workspace.ok::<Vec<String>>(&check)?.is_empty());
    let outcome: Value = workspace.ok(&["falint", "fix", "work", "--json"])?;
    assert_eq!(outcome["changed"], json!(["b1"]));
    let book = load_book(workspace.path("work/book.json"))?;
    let run = &book.chapters[0].blocks[0].runs()[0];
    assert_eq!(run.text, "علی نامه آورد. او می‌رود، کتاب را هم می‌آورد.");
    assert!(run.bold);
    let repeated: Value = workspace.ok(&["falint", "fix", "work", "--json"])?;
    assert_eq!(repeated["changed_count"], 0);
    Ok(())
}

#[test]
fn termbase_guide_case() -> TestResult {
    let w = Workspace::new(1, SourceFormat::Text)?;
    let mut glossary = Glossary::default();
    glossary.entries.push(GlossaryEntry {
        locked: true,
        target: "علی".into(),
        ..revayat_persian::glossary::make_entry(1, "Ali", "person", 1, [])
    });
    w.write("work/glossary.json", &glossary)?;
    let path = w.path("work/glossary.json");
    let digest = revayat_core::sha256_file(&path)?;
    for count in ["1", "2"] {
        let _: Value = w.ok(&["glossary", "scan", "work", "--min-count", count, "--json"])?;
        assert_eq!(revayat_core::sha256_file(&path)?, digest);
    }
    let guide = include_str!("../../../skills/revayat-novel/references/glossary-and-voice.md");
    assert!(!guide.contains("`qa check --glossary`"));
    for operation in [
        "glossary scan",
        "glossary count",
        "glossary check",
        "fresh worksheets",
    ] {
        assert!(guide.contains(operation), "missing {operation}");
    }
    Ok(())
}

#[test]
fn termbase_guide_control() -> TestResult {
    let w = Workspace::new(1, SourceFormat::Text)?;
    let mut glossary = Glossary::default();
    glossary.entries.push(GlossaryEntry {
        locked: true,
        target: "علی".into(),
        ..revayat_persian::glossary::make_entry(1, "Ali", "person", 1, [])
    });
    w.write("terms.json", &glossary)?;
    let initial: WorksheetManifest = w.ok(&[
        "chunk",
        "build",
        "work",
        "--glossary",
        "terms.json",
        "--json",
    ])?;
    w.answers("work/chunks", &initial.sheets, "رضا نامه آورد.")?;
    let _: Value = w.ok(&["merge", "work", "--json"])?;
    let locked = w.run(&[
        "glossary",
        "check",
        "work",
        "--glossary",
        "terms.json",
        "--json",
    ])?;
    assert_eq!(locked.status.code(), Some(1));
    let report: Vec<String> = serde_json::from_slice(&locked.stdout)?;
    assert!(report.iter().any(|finding| finding.contains("علی")));

    glossary.entries[0].target = "الی".into();
    w.write("terms.json", &glossary)?;
    w.refuses(
        &["merge", "work", "--json"],
        "worksheet glossary, voice, or context options changed",
    )?;
    Ok(())
}

#[test]
fn batch_cli_keeps_chapter_ownership_and_refuses_a_missing_shard() -> TestResult {
    let workspace = Workspace::new(2, SourceFormat::Text)?;
    let plan: BatchManifest = workspace.ok(&[
        "batch",
        "plan-shards",
        "work",
        "--max-chars",
        "60",
        "--json",
    ])?;
    assert_eq!(plan.shards.len(), 2);
    assert_eq!(plan.shards[0].chapter_ids, ["ch1"]);
    assert_eq!(plan.shards[1].chapter_ids, ["ch2"]);
    let first = "work/shards/shard0001";
    let second = "work/shards/shard0002";
    for (dir, body) in [
        (first, "علی نامه‌ای آورد."),
        (second, "نورا پنجره را باز کرد."),
    ] {
        let sheets = workspace.chunks(dir)?;
        workspace.answers(&format!("{dir}/chunks"), &sheets.sheets, body)?;
        let _: Value = workspace.ok(&["merge", dir, "--json"])?;
    }
    let original = fs::read(workspace.path("work/book.json"))?;
    workspace.refuses(
        &["batch", "merge-shards", "work", "--shard", first, "--json"],
        "shard0002",
    )?;
    assert_eq!(fs::read(workspace.path("work/book.json"))?, original);
    let report: Value = workspace.ok(&[
        "batch",
        "merge-shards",
        "work",
        "--shard",
        second,
        "--shard",
        first,
        "--json",
    ])?;
    assert!(
        report["applied"]
            .as_array()
            .is_some_and(|units| units.contains(&json!("b1")) && units.contains(&json!("b2")))
    );
    let book = load_book(workspace.path("work/book.json"))?;
    assert_eq!(
        book.chapters[0].blocks[0].runs()[0].text,
        "علی نامه‌ای آورد."
    );
    assert_eq!(
        book.chapters[1].blocks[0].runs()[0].text,
        "نورا پنجره را باز کرد."
    );
    Ok(())
}

#[test]
fn page_cli_refuses_stale_preview_and_missing_pdf_source() -> TestResult {
    let pdf = Workspace::new(1, SourceFormat::Pdf)?;
    pdf.refuses(&["pages", "build", "work"], "source")?;
    assert!(!pdf.path("work/pages/manifest.json").exists());

    let workspace = Workspace::new(1, SourceFormat::Text)?;
    let plan: PagePlan = workspace.ok(&["pages", "build", "work"])?;
    let job = plan.jobs.first().ok_or("expected a page")?;
    let next: Value = workspace.ok(&["pages", "next", "work"])?;
    assert_eq!(next["page"], 1);
    let sheets = std::iter::once(job.sheet.clone())
        .chain(job.additional_sheets.clone())
        .collect::<Vec<_>>();
    workspace.answers("work/pages", &sheets, "علی نامه را آورد.")?;
    let _: Value = workspace.ok(&["pages", "merge", "work", "1"])?;
    let preview: Value = workspace.ok(&["pages", "preview", "work", "1"])?;
    let mut review = VisualReview {
        preview_sha256: "old-preview-digest".into(),
        visual_sha256: None,
        layout_matches: true,
        text_readable: true,
        direction_correct: true,
        images_preserved: true,
        notes_preserved: true,
    };
    let command = ["pages", "review", "work", "1", "--verdict", "visual.json"];
    workspace.write("visual.json", &review)?;
    workspace.refuses(&command, "stale artifact")?;
    review.preview_sha256 = preview["sha256"]
        .as_str()
        .ok_or("missing preview hash")?
        .into();
    workspace.write("visual.json", &review)?;
    assert_eq!(workspace.ok::<Value>(&command)?, "qa_passed");
    assert_eq!(
        workspace.ok::<Value>(&["pages", "accept", "work", "1"])?,
        "accepted"
    );
    fs::write(
        workspace.path("work/previews/page-0001.docx"),
        b"different preview",
    )?;
    workspace.refuses(&["pages", "accept", "work", "1"], "stale artifact")?;
    assert_eq!(
        workspace.ok::<Value>(&["pages", "next", "work"])?["page"],
        1
    );
    Ok(())
}

#[path = "workflow_cli/commands.rs"]
mod commands;

#[path = "workflow_cli/chunk_edits.rs"]
mod chunk_edits;

#[path = "workflow_cli/glossary_count.rs"]
mod glossary_count;
