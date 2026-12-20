use super::*;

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

#[test]
fn human_adjudication_keeps_identity_controls_and_disputes() -> TestResult {
    let w = sandbox()?;
    let case = json!({"id":"unit-1","axis":"meaning","source":"He left.","rationale":"Past tense",
        "accepts":["او رفت."],"fails":[{"text":"می‌رود","why":"present"}]});
    let benchmark = json!({"schema":"revayat-novel/benchmark@1","cases":[case]});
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
    assert_eq!(load_book(w.path("miner/book.json"))?.chapters.len(), 1);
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
