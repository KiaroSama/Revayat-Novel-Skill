use super::*;

#[path = "batch_scan.rs"]
mod batch_scan;
#[path = "delivery.rs"]
mod delivery;
#[path = "environment.rs"]
mod environment;
#[path = "intake.rs"]
mod intake;
#[path = "publication.rs"]
mod publication;
#[path = "qa_chain.rs"]
mod qa_chain;
#[path = "render.rs"]
mod render;

fn sandbox() -> TestResult<Workspace> {
    Ok(Workspace(tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?))
}

fn success(w: &Workspace, args: &[&str]) -> TestResult<String> {
    let out = w.run(args)?;
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(String::from_utf8(out.stdout)?)
}

#[test]
fn installer_discovers_a_real_payload_but_limits_project_writes() -> TestResult {
    let w = sandbox()?;
    let base = [
        "install", "--agent", "codex", "--scope", "project", "--path", "fixture",
    ];
    fs::create_dir(w.path("fixture"))?;
    let status = |flag: &str| w.ok::<Value>(&[base.as_slice(), &[flag]].concat());
    assert_eq!(status("--status")?["status"], "absent");
    success(&w, &base)?;
    let report = status("--status")?;
    assert_eq!(report["status"], "committed");
    assert_eq!(report["installed"], 1);
    assert!(!w.path(".codex").exists());
    let protected = w.path("fixture/.codex/skills/revayat-novel/SKILL.md");
    assert!(protected.is_file());
    fs::write(&protected, "private edits")?;
    assert!(!w.run(&base)?.status.success());
    assert_eq!(fs::read_to_string(&protected)?, "private edits");
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../skills/revayat-novel")
        .canonicalize()?;
    success(
        &w,
        &[
            base.as_slice(),
            &[
                "--payload",
                source.to_str().ok_or("invalid path")?,
                "--force",
            ],
        ]
        .concat(),
    )?;
    assert_eq!(fs::read(&protected)?, fs::read(source.join("SKILL.md"))?);
    Ok(())
}

fn adjudication_benchmark() -> Value {
    let case = json!({"id":"unit-1","axis":"meaning","source":"He left.","rationale":"Past tense",
        "accepts":["او رفت."],"fails":[{"text":"می‌رود","why":"present"}]});
    json!({"schema":"revayat-novel/benchmark@1","cases":[case]})
}

#[test]
fn human_adjudication_keeps_identity_controls_and_disputes() -> TestResult {
    let w = sandbox()?;
    let benchmark = adjudication_benchmark();
    let prepare = [
        "eval-adjudicate",
        "prepare",
        "--cases",
        "cases.json",
        "--out",
        "reviews/first.json",
    ];
    let validate = [
        "eval-adjudicate",
        "validate",
        "--cases",
        "cases.json",
        "--review",
        "review.json",
    ];
    for (field, val) in [
        ("id", json!("Invalid ID")),
        ("source", json!("  ")),
        ("accepts", json!([])),
        ("fails", json!([false])),
    ] {
        let mut corrupt = benchmark.clone();
        corrupt["cases"][0][field] = val;
        w.write("cases.json", &corrupt)?;
        assert!(!w.run(&prepare)?.status.success());
        assert!(!w.path("reviews/first.json").exists());
    }
    w.write("cases.json", &benchmark)?;
    success(&w, &prepare)?;
    let mut sheet: Value = serde_json::from_slice(&fs::read(w.path("reviews/first.json"))?)?;
    assert_eq!(sheet["cases"][0]["status"], "pending");
    let reviewer = |id: &str, verdict: &str| {
        json!({"reviewer_id":id,"qualification":"English and Persian editor",
        "independent":true,"source_language":"en","reviewed_utc":"2024-02-29T12:04:03Z","evidence_ref":"fixture",
        "evidence_sha256":"7".repeat(64),"verdict":verdict,"notes":"Compared tense."})
    };
    let first = reviewer("one", "accept");
    let second = reviewer("two", "reject");
    sheet["cases"][0]["reviews"] = json!([first, second]);
    sheet["cases"][0]["pending_reason"] = Value::Null;
    sheet["cases"][0]["status"] = json!("disputed");
    w.write("review.json", &sheet)?;
    assert!(success(&w, &validate)?.contains("valid"));
    for (field, val) in [
        ("reviewer_id", json!("one")),
        ("independent", json!(false)),
        ("reviewed_utc", json!("2025-02-29T12:04:03Z")),
        ("evidence_sha256", json!("G".repeat(64))),
        ("notes", json!("")),
        ("source_language", json!("de")),
        ("verdict", json!("abstain")),
    ] {
        let mut changed = sheet.clone();
        changed["cases"][0]["reviews"][1][field] = val;
        w.write("review.json", &changed)?;
        assert!(!w.run(&validate)?.status.success(), "{field}");
    }
    sheet["cases"][0]["reviews"] = json!({});
    w.write("review.json", &sheet)?;
    w.refuses(&validate, "reviewer evidence")?;
    sheet["cases"] = json!([]);
    w.write("review.json", &sheet)?;
    w.refuses(&validate, "every case")?;
    fs::write(w.path("answers.json"), "{}")?;
    assert!(success(&w, &["eval-score", "--answers", "answers.json"])?.contains("28 unknown"));
    w.refuses(&["eval-score", "--answers", "absent"], "read answers")?;
    Ok(())
}

#[test]
fn review_output_case() -> TestResult {
    let w = sandbox()?;
    w.write("cases.json", &adjudication_benchmark())?;
    w.write(
        "completed.json",
        &json!({"status": "complete", "verdict": "accept"}),
    )?;
    let mut outcomes = Vec::new();
    for output in ["completed.json", "cases.json"] {
        let path = w.path(output);
        let previous = fs::read(&path)?;
        let result = w.run(&[
            "eval-adjudicate",
            "prepare",
            "--cases",
            "cases.json",
            "--out",
            output,
        ])?;
        outcomes.push((
            output,
            result.status.success(),
            fs::read(&path)? == previous,
        ));
    }
    for (output, succeeded, unchanged) in outcomes {
        assert!(
            !succeeded && unchanged,
            "prepare must refuse to replace {output}"
        );
    }
    Ok(())
}

#[test]
fn review_output_control() -> TestResult {
    let w = sandbox()?;
    w.write("cases.json", &adjudication_benchmark())?;
    let benchmark = fs::read(w.path("cases.json"))?;
    for output in ["first.json", "new/review.json"] {
        success(
            &w,
            &[
                "eval-adjudicate",
                "prepare",
                "--cases",
                "cases.json",
                "--out",
                output,
            ],
        )?;
        let sheet: Value = serde_json::from_slice(&fs::read(w.path(output))?)?;
        assert_eq!(sheet["cases"][0]["id"], "unit-1");
        assert_eq!(sheet["cases"][0]["status"], "pending");
        assert_eq!(fs::read(w.path("cases.json"))?, benchmark);
        let template = fs::read(w.path(output))?;
        w.refuses(
            &[
                "eval-adjudicate",
                "prepare",
                "--cases",
                "cases.json",
                "--out",
                output,
            ],
            "create new review",
        )?;
        assert_eq!(fs::read(w.path(output))?, template);
    }
    Ok(())
}

#[test]
fn template_cli_case() -> TestResult {
    let w = sandbox()?;
    w.write("cases.json", &adjudication_benchmark())?;
    w.write("invalid-review.json", &json!({"cases": []}))?;
    let original = fs::read(w.path("cases.json"))?;
    for (args, code) in [
        (
            &[
                "eval-adjudicate",
                "validate",
                "--cases",
                "cases.json",
                "--review",
                "invalid-review.json",
            ][..],
            1,
        ),
        (
            &[
                "eval-adjudicate",
                "validate",
                "--review",
                "invalid-review.json",
                "--unknown-option",
            ][..],
            2,
        ),
    ] {
        assert_eq!(w.run(args)?.status.code(), Some(code));
        assert_eq!(fs::read(w.path("cases.json"))?, original);
        assert_eq!(fs::read_dir(w.path("."))?.count(), 3);
    }
    let guide = include_str!("../../../../evaluation/README.md");
    assert!(
        guide.contains("application failure exits 1") && guide.contains("argument error exits 2")
    );
    Ok(())
}

#[test]
fn template_cli_control() -> TestResult {
    let w = sandbox()?;
    w.write("cases.json", &adjudication_benchmark())?;
    let original = fs::read(w.path("cases.json"))?;
    success(
        &w,
        &[
            "eval-adjudicate",
            "prepare",
            "--cases",
            "cases.json",
            "--out",
            "review.json",
        ],
    )?;
    let review = fs::read(w.path("review.json"))?;
    let doc: Value = serde_json::from_slice(&review)?;
    assert_eq!(doc["cases"][0]["status"], "pending");
    assert!(
        success(
            &w,
            &[
                "eval-adjudicate",
                "validate",
                "--cases",
                "cases.json",
                "--review",
                "review.json"
            ]
        )?
        .contains("valid")
    );
    assert_eq!(fs::read(w.path("cases.json"))?, original);
    assert_eq!(fs::read(w.path("review.json"))?, review);
    assert_eq!(fs::read_dir(w.path("."))?.count(), 3);
    Ok(())
}

#[test]
fn web_guide_case() -> TestResult {
    let w = sandbox()?;
    let help = success(&w, &["web-import", "--help"])?;
    assert!(help.contains("<URL>") && help.contains("--out"));
    for unsupported in ["--resume", "--manifest"] {
        assert!(!help.contains(unsupported));
        let result = w.run(&[
            "web-import",
            "https://example.invalid/chapter",
            "--out",
            "novel",
            unsupported,
        ])?;
        assert_eq!(result.status.code(), Some(2));
        assert!(!w.path("novel").exists());
    }
    let guide = include_str!("../../../../skills/revayat-novel/references/web-novels.md");
    let resume = include_str!("../../../../commands/revayat-novel-resume.md");
    for (reference, stale) in [
        (guide, "creates an ordered EPUB snapshot"),
        (guide, "Resume verifies the acquisition record"),
        (resume, "Use the resume mode of"),
        (
            include_str!("../../../../README.md"),
            "automatically creates an EPUB",
        ),
        (
            include_str!("../../../../README.fa.md"),
            "خودکار یک فایل `EPUB`",
        ),
    ] {
        assert!(
            !reference.contains(stale),
            "guide advertises an unsupported operation"
        );
    }
    Ok(())
}

#[test]
fn web_guide_control() -> TestResult {
    let w = sandbox()?;
    fs::create_dir(w.path("chapters"))?;
    for (name, title) in [("02.html", "Second chapter"), ("01.html", "First chapter")] {
        fs::write(
            w.path(format!("chapters/{name}")),
            format!("<article><h1>{title}</h1><p>A sample paragraph.</p></article>"),
        )?;
    }
    let actual: Value = w.ok(&["extract", "chapters", "--out", "novel", "--json"])?;
    assert_eq!(actual["chapters"], 2);
    let book = load_book(w.path("novel/book.json"))?;
    assert_eq!(
        [
            book.chapters[0].title.as_str(),
            book.chapters[1].title.as_str()
        ],
        ["First chapter", "Second chapter"]
    );
    Ok(())
}

#[test]
fn scan_guide_raster_contract() -> TestResult {
    let w = sandbox()?;
    for mode in ["survey", "preview", "run"] {
        let help = success(&w, &["clean-scan", mode, "--help"])?;
        assert!(
            help.contains("raster"),
            "{mode} needs to identify the input type"
        );
    }
    let help = success(&w, &["clean-scan", "run", "--help"])?;
    assert!(help.contains(".png") || help.contains("PNG"));
    let guide = include_str!("../../../../skills/revayat-novel/references/watermarks.md");
    assert!(!guide.contains("inspect the source PDF") && !guide.contains("cleaned.pdf"));
    Ok(())
}

fn checkout(w: &Workspace) -> TestResult {
    let result = Command::new("git")
        .args(["init", "--quiet", "--template="])
        .current_dir(w.path("."))
        .output()?;
    assert!(
        result.status.success(),
        "temporary Git checkout failed: {result:?}"
    );
    fs::write(w.path(".gitignore"), include_str!("../../../../.gitignore"))?;
    Ok(())
}

fn check_ignored(w: &Workspace, path: &str, expected: bool) -> TestResult {
    let result = Command::new("git")
        .args([
            "-c",
            "core.excludesFile=",
            "check-ignore",
            "--no-index",
            "--",
            path,
        ])
        .current_dir(w.path("."))
        .output()?;
    assert_eq!(
        result.status.code(),
        Some(if expected { 0 } else { 1 }),
        "{path}: {result:?}"
    );
    Ok(())
}

#[test]
fn private_work_case() -> TestResult {
    let w = sandbox()?;
    checkout(&w)?;
    fs::write(w.path("input.txt"), "A synthetic chapter.")?;
    fs::create_dir(w.path("mixed"))?;
    for directory in ["edition-sample", "mixed"] {
        success(&w, &["extract", "input.txt", "--out", directory])?;
        for artifact in [
            "book.json",
            "source.pdf",
            "chunks/out_sheet-0001-synthetic.md",
            "logs/revayat-novel_2020-01-01_00-00-00_UTC.log",
        ] {
            check_ignored(&w, &format!("{directory}/{artifact}"), true)?;
        }
    }
    check_ignored(&w, "edition-sample/unknown-derived-file", true)?;
    Ok(())
}

#[test]
fn private_work_control() -> TestResult {
    let w = sandbox()?;
    checkout(&w)?;
    fs::write(w.path("input.txt"), "A synthetic chapter.")?;
    fs::create_dir(w.path("mixed"))?;
    fs::write(w.path("mixed/source.rs"), "fn main() {}")?;
    fs::write(w.path("mixed/.gitignore"), "*.scratch\n")?;
    success(&w, &["extract", "input.txt", "--out", "mixed"])?;
    assert_eq!(
        fs::read_to_string(w.path("mixed/.gitignore"))?,
        "*.scratch\n"
    );
    for visible in [
        "input.txt",
        "mixed/source.rs",
        "tests/fixtures/example.docx",
    ] {
        check_ignored(&w, visible, false)?;
    }
    Ok(())
}

#[test]
fn text_directory_case() -> TestResult {
    let w = sandbox()?;
    fs::create_dir(w.path("text-only"))?;
    fs::write(w.path("text-only/01.txt"), "First text chapter.")?;
    w.refuses(&["extract", "text-only", "--out", "work"], "no .html")?;
    let help = success(&w, &["extract", "--help"])?;
    for description in [".txt", ".md", ".html", "lexical"] {
        assert!(help.contains(description), "missing {description}: {help}");
    }
    Ok(())
}

#[test]
fn text_directory_control() -> TestResult {
    let w = sandbox()?;
    for (name, contents, output) in [
        ("chapter.txt", "A plain paragraph.", "plain"),
        (
            "chapter.md",
            "# Title\n\n**Literal** paragraph.",
            "markdown",
        ),
    ] {
        fs::write(w.path(name), contents)?;
        let result: Value = w.ok(&["extract", name, "--out", output, "--json"])?;
        assert_eq!(result["source_format"], "text");
        let book = load_book(w.path(output).join("book.json"))?;
        let actual = book.chapters[0]
            .blocks
            .iter()
            .map(|block| block.runs()[0].text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        assert_eq!(actual, contents);
    }
    fs::create_dir(w.path("chapters"))?;
    for (name, title) in [("2.htm", "Two"), ("10.html", "Ten")] {
        fs::write(
            w.path("chapters").join(name),
            format!("<article><h1>{title}</h1><p>Body</p></article>"),
        )?;
    }
    let _: Value = w.ok(&["extract", "chapters", "--out", "ordered", "--json"])?;
    let book = load_book(w.path("ordered/book.json"))?;
    assert_eq!(
        [
            book.chapters[0].title.as_str(),
            book.chapters[1].title.as_str()
        ],
        ["Ten", "Two"]
    );
    Ok(())
}

#[test]
fn extraction_keeps_file_order_and_refuses_invalid_input() -> TestResult {
    let w = sandbox()?;
    let cmd = ["extract", "html", "--out", "work", "--json"];
    fs::create_dir(w.path("html"))?;
    fs::write(w.path("html/unrelated.txt"), "do not import")?;
    w.refuses(&cmd, "no .html")?;
    for (name, title) in [("b.HTM", "Second title"), ("a.html", "First title")] {
        fs::write(
            w.path(format!("html/{name}")),
            format!("<article><h1>{title}</h1><p>Nora met Nora again.</p></article>"),
        )?;
    }
    assert_eq!(w.ok::<Value>(&cmd)?["chapters"], 2);
    let book = load_book(w.path("work/book.json"))?;
    assert!(format!("{:?}", book.chapters[0]).contains("First title"));
    assert!(!format!("{book:?}").contains("do not import"));
    let _: Value = w.ok(&["glossary", "scan", "work", "--min-count", "1", "--json"])?;
    let mut glossary = Glossary::default();
    glossary.entries.push(revayat_persian::glossary::make_entry(
        1,
        "Nora",
        "person",
        1,
        [],
    ));
    w.write("gloss.json", &glossary)?;
    let entries: Value = w.ok(&[
        "glossary",
        "terms-for",
        "--glossary",
        "gloss.json",
        "html/a.html",
        "--json",
    ])?;
    assert!(entries.to_string().contains("Nora"));
    success(
        &w,
        &["glossary", "count", "work", "--glossary", "gloss.json"],
    )?;
    assert!(fs::read_to_string(w.path("gloss.json"))?.contains("Nora"));
    fs::write(w.path("invalid.txt"), [255, 254, 0])?;
    w.refuses(&["extract", "invalid.txt", "--out", "bad"], "UTF-8")?;
    w.refuses(&["persian-lint", "invalid.txt"], "UTF-8")?;
    fs::write(w.path("fa.txt"), "كتاب من")?;
    let result = w.run(&["persian-lint", "--style", "--json", "fa.txt"])?;
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout)?["ok"],
        false
    );
    success(&w, &["persian-lint", "--in-place", "fa.txt"])?;
    assert_eq!(fs::read_to_string(w.path("fa.txt"))?, "کتاب من");
    let lookup: Value = w.ok(&["persian-lookup", "--reverse", "fa.txt", "--json"])?;
    assert!(lookup["idioms"].is_array());
    assert!(
        !w.run(&["web-import", "file:///book", "--out", "unsafe"])?
            .status
            .success()
    );
    assert!(!w.path("unsafe/book.json").exists());
    Ok(())
}

#[test]
fn scan_roundtrip_protects_source_and_validates_render_evidence() -> TestResult {
    let w = sandbox()?;
    let logo = include_bytes!("../../assets/Logo.png");
    fs::write(w.path("original.png"), logo)?;
    let surveyed: Value = w.ok(&[
        "--device",
        "cpu",
        "clean-scan",
        "survey",
        "original.png",
        "--json",
    ])?;
    assert_eq!(surveyed["width_px"], 1254);
    let paths: Vec<PathBuf> = w.ok(&[
        "clean-scan",
        "preview",
        "original.png",
        "--out",
        "preview",
        "--threshold",
        "210",
        "--json",
    ])?;
    assert_eq!(paths.len(), 2);
    let cleaned: Value = w.ok(&[
        "clean-scan",
        "run",
        "original.png",
        "--out",
        "cleaned.png",
        "--threshold",
        "210",
        "--json",
    ])?;
    assert_eq!(cleaned["cleaned"], surveyed["cleaned"]);
    let qa: Value = w.ok(&[
        "render-qa",
        "--source",
        "original.png",
        "--target",
        "preview/original.png",
        "--diff",
        "diff.png",
        "--json",
    ])?;
    assert_eq!(qa["mean_difference"], 0.0);
    assert!(w.path("diff.png").exists());
    assert_eq!(fs::read(w.path("original.png"))?, logo);
    w.refuses(&["doctor", "--verify-logo", "diff.png"], "logo mismatch")?;
    let data = json!([{"type":"text","text":"First paragraph.","page_idx":0}]);
    w.write("miner.json", &data)?;
    let result: Value = w.ok(&[
        "ocr-sidecar",
        "original.png",
        "--mineru",
        "miner.json",
        "--out",
        "miner",
    ])?;
    assert_eq!(result["mode"], "mineru");
    assert_eq!(result["reviewable"], false);
    assert!(!w.path("miner/book.json").exists());
    assert_eq!(
        load_book(w.path("miner/mineru-intermediate.json"))?
            .chapters
            .len(),
        1
    );
    Ok(())
}

#[test]
fn equipped_docx_render_has_reopenable_evidence_and_matching_source() -> TestResult {
    if std::env::var_os("REVAYAT_EQUIPPED").is_none() {
        return Ok(());
    }
    let w = sandbox()?;
    fs::write(w.path("text.txt"), "داستانی در یک صفحه")?;
    success(&w, &["extract", "text.txt", "--out", "work"])?;
    success(&w, &["build", "work", "--out", "book.docx"])?;
    success(&w, &["extract", "book.docx", "--out", "back"])?;
    assert!(!load_book(w.path("back/book.json"))?.chapters.is_empty());
    success(&w, &["wordrender", "book.docx", "--out", "pdf"])?;
    let report: Value = w.ok(&[
        "render-qa",
        "book.docx",
        "--source",
        "pdf/book.pdf",
        "--out",
        "evidence",
        "--dpi",
        "72",
        "--json",
    ])?;
    assert_eq!(report["target_pages"], 1);
    assert!(w.path("evidence/render-evidence.json").exists());
    let text: Value = w.ok(&["ocr-sidecar", "pdf/book.pdf", "--out", "ocr", "--json"])?;
    assert!(text["pages"].is_number());
    let result: Value = w.ok(&[
        "ocr-sidecar",
        "evidence/target_pages/page-0001.png",
        "--out",
        "raster",
        "--json",
    ])?;
    assert_eq!(result["pages"], 1);
    assert!(w.path("raster/ocr_sidecar.json").exists());
    Ok(())
}

#[test]
fn cli_diagnoses_blocked_directories_without_destroying_existing_data() -> TestResult {
    let w = sandbox()?;
    fs::write(w.path("occupied"), "work in progress")?;
    fs::create_dir(w.path("folder"))?;
    fs::write(w.path("folder/assets"), "inventory")?;
    for cmd in [
        vec!["extract", "missing.txt"],
        vec!["web-import", "file:///example"],
        vec!["ocr-sidecar", "scan", "--mineru", "review"],
    ] {
        w.refuses(
            &[cmd.as_slice(), &["--out", "occupied"]].concat(),
            "create work dir",
        )?;
        w.refuses(
            &[cmd.as_slice(), &["--out", "folder"]].concat(),
            "create assets dir",
        )?;
    }
    assert_eq!(fs::read(w.path("occupied"))?, b"work in progress");
    assert_eq!(fs::read(w.path("folder/assets"))?, b"inventory");
    w.refuses(&["eval-adjudicate", "prepare", "--out", "folder"], "write")?;
    fs::write(w.path("answers.json"), "[1, 2]")?;
    assert!(
        !w.run(&["eval-score", "--answers", "answers.json"])?
            .status
            .success()
    );
    w.refuses(
        &[
            "meaning",
            "record",
            "work",
            "--claims",
            "claims",
            "--findings",
            "missing",
        ],
        "meaning findings",
    )?;
    w.refuses(
        &[
            "fluency", "record", "work", "--claims", "claims", "--edits", "missing",
        ],
        "fluency edits",
    )?;
    w.refuses(
        &["pages", "review", "work", "1", "--verdict", "missing"],
        "visual review",
    )?;
    assert!(!w.path("work/book.json").exists());
    Ok(())
}

#[test]
fn second_import_never_replaces_existing_book_or_sidecar() -> TestResult {
    let w = sandbox()?;
    fs::write(w.path("a.txt"), "First text")?;
    let command = ["extract", "a.txt", "--out", "work"];
    success(&w, &command)?;
    success(&w, &command)?;
    let book = w.path("work/book.json");
    let original = fs::read(&book)?;
    fs::write(w.path("a.txt"), "Revised text")?;
    w.refuses(&command, "use a new work directory")?;
    assert_eq!(fs::read(&book)?, original);
    fs::write(w.path("review.json"), "approved")?;
    assert!(revayat_ingest::publish_input(&w.path("review.json"), b"different").is_err());
    assert_eq!(fs::read(w.path("review.json"))?, b"approved");
    Ok(())
}
