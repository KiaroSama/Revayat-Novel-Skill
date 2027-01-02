use std::{
    error::Error,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use revayat_core::{
    BOOK_SCHEMA_VERSION, Block, BookDocument, Chapter, PageGeometry, SourceFormat, TextRun,
    TranslationStage, load_book, published_digest, save_book,
};
use revayat_pipeline::{
    chunk,
    editorial::{EditorialManifest, EditorialStatus, FluencyEdit, ReviewClaims, fluency, meaning},
    merge, pages,
    stages::{EvidenceFile, RenderEvidence, StageEvidence},
};
use serde_json::Value;

#[path = "cli_contract/guide.rs"]
mod guide;
#[path = "cli_contract/language.rs"]
mod language;
#[path = "cli_contract/packaging.rs"]
mod packaging;
#[path = "cli_contract/quality.rs"]
mod quality;
#[path = "cli_contract/tools.rs"]
mod tools;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_revayat-novel")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[test]
fn doctor_json_reports_zero_python_bundled_fonts_and_all_host_packages() {
    let root = repo_root();
    let out = Command::new(bin())
        .args(["doctor", "--json", "--root"])
        .arg(&root)
        .output();
    assert!(out.is_ok(), "failed to execute doctor: {out:?}");
    let out = match out {
        Ok(v) => v,
        Err(_) => return,
    };
    assert!(
        out.status.success(),
        "doctor failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = match serde_json::from_slice(&out.stdout) {
        Ok(v) => v,
        Err(e) => panic!("invalid doctor json: {e}"),
    };
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(report["requires_python"], false);
    for font in [
        "Vazirmatn-Regular.ttf",
        "Vazirmatn-Bold.ttf",
        "Vazirmatn-Medium.ttf",
        "Vazirmatn-Light.ttf",
        "OFL.txt",
    ] {
        assert_eq!(report["fonts"][font], true, "missing bundled font {font}");
    }
    for manifest in [
        "claude",
        "codex",
        "cursor",
        "antigravity",
        "universal",
        "copilot",
        "devin",
        "gemini",
        "hermes",
        "kimi",
        "muse",
        "opencode",
        "pi",
    ] {
        assert_eq!(
            report["manifests"][manifest], true,
            "missing plugin manifest {manifest}"
        );
    }
}

#[test]
fn doctor_assets_strict_refuses_a_corrupt_standalone_skill() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let root = temp.path();
    fs::write(root.join("SKILL.md"), "Synthetic standalone skill.")?;
    let fonts = root.join("assets/fonts/vazirmatn");
    fs::create_dir_all(&fonts)?;
    fs::write(fonts.join("Vazirmatn-Regular.ttf"), [])?;
    let output = Command::new(bin())
        .args(["doctor", "--verify-package", "--json", "--root"])
        .arg(root)
        .output()?;
    assert_eq!(output.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(report["fonts"]["Vazirmatn-Regular.ttf"], true);
    assert_eq!(report["integrity"]["valid"], false);
    Ok(())
}

#[test]
fn persian_lint_fixes_arabic_letters_and_zwnj_via_stdin() {
    let mut child = match Command::new(bin())
        .args(["persian-lint", "--fix"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => panic!("spawn persian-lint: {e}"),
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all("كتاب ها مي رود".as_bytes());
    }
    let out = match child.wait_with_output() {
        Ok(o) => o,
        Err(e) => panic!("wait persian-lint: {e}"),
    };
    assert!(out.status.success());
    let fixed = String::from_utf8_lossy(&out.stdout);
    assert!(fixed.contains("کتاب\u{200c}ها"), "got: {fixed}");
    assert!(fixed.contains("می\u{200c}رود"), "got: {fixed}");
}

#[test]
fn eval_score_passes_reference_answers_and_rejects_wrong_answers() {
    let cases_path = repo_root().join("evaluation").join("cases.json");
    let raw = match fs::read_to_string(&cases_path) {
        Ok(s) => s,
        Err(e) => panic!("read cases.json: {e}"),
    };
    let parsed: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(e) => panic!("parse cases.json: {e}"),
    };
    let cases = match parsed["cases"].as_array() {
        Some(a) => a,
        None => panic!("cases array missing"),
    };
    assert_eq!(cases.len(), 28, "expected 28 benchmark cases");

    let mut passing = serde_json::Map::new();
    let mut failing = serde_json::Map::new();
    for case in cases {
        let id = case["id"].as_str().unwrap_or_default().to_string();
        let good = case["accepts"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let bad = case["fails"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|f| f["text"].as_str())
            .unwrap_or("wrong")
            .to_string();
        passing.insert(id.clone(), Value::String(good));
        failing.insert(id, Value::String(bad));
    }

    let tmp = match tempfile::tempdir() {
        Ok(t) => t,
        Err(e) => panic!("tempdir: {e}"),
    };
    let good_file = tmp.path().join("good.json");
    let bad_file = tmp.path().join("bad.json");
    let _ = fs::write(&good_file, Value::Object(passing).to_string());
    let _ = fs::write(&bad_file, Value::Object(failing).to_string());

    let ok_run = Command::new(bin())
        .args(["eval-score", "--answers"])
        .arg(&good_file)
        .output();
    assert!(ok_run.as_ref().is_ok_and(|o| o.status.success()));

    let fail_run = Command::new(bin())
        .args(["eval-score", "--answers"])
        .arg(&bad_file)
        .output();
    assert!(fail_run.as_ref().is_ok_and(|o| !o.status.success()));
}

#[test]
fn score_inputs_rejects_duplicate_and_oversize_answer_objects() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let answers = temp.path().join("answers.json");
    let benchmark = revayat_eval::load_cases(None)?;
    let case = &benchmark.cases[0];
    let id = serde_json::to_string(&case.id)?;
    let accepted = serde_json::to_string(&case.accepts[0])?;
    for (name, json) in [
        ("duplicate", format!("{{{id}:\"\",{id}:{accepted}}}")),
        (
            "oversize",
            format!("{{{id}:{accepted}}}{}", " ".repeat(1_024 * 1_024)),
        ),
    ] {
        fs::write(&answers, json)?;
        let rejected = Command::new(bin())
            .args(["eval-score", "--answers"])
            .arg(&answers)
            .arg("--json")
            .output()?;
        assert!(
            !rejected.status.success(),
            "the scorer accepted {name} answers"
        );
        assert!(rejected.stdout.is_empty());
    }
    Ok(())
}

#[test]
fn plugin_manifests_conform_to_release_contract() {
    let root = repo_root();
    let files = [
        ".claude-plugin/plugin.json",
        ".claude-plugin/marketplace.json",
        ".codex-plugin/plugin.json",
        ".agents/plugins/marketplace.json",
        ".cursor-plugin/plugin.json",
        ".cursor-plugin/marketplace.json",
        ".copilot-plugin/plugin.json",
        ".devin-plugin/plugin.json",
        ".hermes-plugin/plugin.yaml",
        ".kimi-plugin/plugin.json",
        ".muse-plugin/plugin.json",
        ".muse-plugin/marketplace.json",
        "gemini-extension.json",
        ".antigravity-plugin/plugin.json",
        "plugin.json",
    ];
    for rel in files {
        let path = root.join(rel);
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => panic!("read {rel}: {e}"),
        };
        if rel.ends_with(".yaml") || rel.ends_with(".yml") {
            let get = |key: &str| {
                let prefix = format!("{key}:");
                raw.lines().find_map(|line| {
                    let val = line.trim().strip_prefix(&prefix)?.trim();
                    Some(
                        val.strip_prefix('"')
                            .and_then(|s| s.strip_suffix('"'))
                            .or_else(|| val.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
                            .unwrap_or(val),
                    )
                })
            };
            assert_eq!(get("name"), Some("revayat-novel"), "manifest {rel} name");
            assert_eq!(
                get("version"),
                Some(env!("CARGO_PKG_VERSION")),
                "manifest {rel} version mismatch"
            );
            assert_eq!(get("skills"), Some("./skills/"), "manifest {rel} skills");
            continue;
        }
        let doc: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => panic!("parse {rel}: {e}"),
        };
        if let Some(version) = doc.get("version").and_then(Value::as_str) {
            assert_eq!(
                version,
                env!("CARGO_PKG_VERSION"),
                "manifest {rel} version mismatch"
            );
        }
        if let Some(plugins) = doc.get("plugins").and_then(Value::as_array) {
            assert!(!plugins.is_empty(), "marketplace {rel} has no plugins");
        }
    }
}

fn qa_book() -> BookDocument {
    BookDocument {
        schema_version: BOOK_SCHEMA_VERSION,
        source_format: SourceFormat::Text,
        source_sha256: "a".repeat(64),
        title: "فصل آزمایشی".into(),
        language: "fa".into(),
        page_geometry: PageGeometry::default(),
        mirror_margins: false,
        sections: Vec::new(),
        chapters: vec![Chapter {
            id: "ch01".into(),
            index: 1,
            title: "فصل اول".into(),
            blocks: vec![
                Block::Heading {
                    page_break_before: None,
                    id: "h1".into(),
                    level: 1,
                    runs: vec![TextRun {
                        text: "فصل اول".into(),
                        ..TextRun::default()
                    }],
                },
                Block::Paragraph {
                    page_break_before: None,
                    id: "p1".into(),
                    runs: vec![TextRun {
                        text: "این یک متن آزمایشی با فونت وزیرمتن است.".into(),
                        ..TextRun::default()
                    }],
                    style: None,
                    align: None,
                    rtl: true,
                },
            ],
            provenance: None,
        }],
        footnotes: Vec::new(),
        assets: Vec::new(),
    }
}

#[test]
fn end_to_end_build_and_doc_qa_with_embedded_vazirmatn_and_log_file() {
    let tmp = match tempfile::tempdir() {
        Ok(t) => t,
        Err(e) => panic!("tempdir: {e}"),
    };
    let work = tmp.path().join("work");
    let _ = fs::create_dir_all(work.join("assets"));
    let book_path = work.join("book.json");
    assert!(save_book(&book_path, &qa_book()).is_ok());

    let docx_out = tmp.path().join("book_fa.docx");
    let build = Command::new(bin())
        .arg("--log-dir")
        .arg(tmp.path())
        .args(["build"])
        .arg(&work)
        .args(["--out"])
        .arg(&docx_out)
        .output();
    assert!(
        build.as_ref().is_ok_and(|o| o.status.success()),
        "build failed: {build:?}"
    );
    assert!(docx_out.is_file());

    let qa = Command::new(bin())
        .args(["qa", "docx"])
        .arg(&docx_out)
        .args(["--work"])
        .arg(&work)
        .output();
    assert!(
        qa.as_ref().is_ok_and(|o| o.status.success()),
        "package QA failed: {qa:?}"
    );
    let delivery = Command::new(bin())
        .args(["doc-qa", "check"])
        .arg(&docx_out)
        .args(["--work"])
        .arg(&work)
        .output();
    assert!(
        delivery
            .as_ref()
            .is_ok_and(|output| !output.status.success()
                && String::from_utf8_lossy(&output.stderr).contains("Pending(InitialTranslation)"))
    );

    let logs_dir = tmp.path().join("logs");
    let has_utc_log = fs::read_dir(&logs_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .any(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("revayat-novel_") && name.ends_with("_UTC.log")
        });
    assert!(has_utc_log, "expected structured UTC operational log file");
}

fn reviewed(manifest: EditorialManifest) -> ReviewClaims {
    ReviewClaims {
        request: manifest.request,
        sheets: manifest
            .sheets
            .into_iter()
            .map(|sheet| sheet.request)
            .collect(),
        reviewed: manifest.units.into_iter().map(|unit| unit.id).collect(),
    }
}

fn command_log(base: &Path) -> Result<String, Box<dyn Error>> {
    let paths = fs::read_dir(base.join("logs"))?.collect::<Result<Vec<_>, _>>()?;
    let [entry] = paths.as_slice() else {
        return Err("expected exactly one operational log".into());
    };
    Ok(fs::read_to_string(entry.path())?)
}

#[test]
fn log_privacy_case() -> Result<(), Box<dyn Error>> {
    const LOCKED: &str = "sample-locked-term";
    const PATH: &str = "sample-input-name.txt";
    const HEADER: &str = "sample-unit-kind";
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path().join("work");
    fs::create_dir(&work)?;
    let book_file = work.join("book.json");
    let mut book = qa_book();
    let Block::Paragraph { runs, .. } = &mut book.chapters[0].blocks[1] else {
        return Err("fixture is missing the paragraph".into());
    };
    runs[0].text = LOCKED.into();
    save_book(&book_file, &book)?;
    let chunks = work.join("chunks");
    let initial = chunk::build_worksheets(&book, &chunks, chunk::ChunkBudget::default())?;
    let sheet = &initial.sheets[0];
    let reply = sheet
        .to_markdown()
        .replacen("@@ h1 heading", &format!("@@ h1 {HEADER}"), 1);
    assert!(
        reply.contains(HEADER),
        "fixture needs a replaceable worksheet header"
    );
    fs::write(chunks.join(sheet.reply_filename()), reply)?;

    let claims = work.join("claims.json");
    let edits = work.join("edits.json");
    let manifest = fluency::sheets(&work, &[LOCKED.into()])?;
    fs::write(&claims, serde_json::to_vec(&reviewed(manifest))?)?;
    fs::write(
        &edits,
        serde_json::to_vec(&[FluencyEdit {
            id: "p1".into(),
            text: "دادهٔ آزمایشی".into(),
        }])?,
    )?;

    let mut rejected_edit = Command::new(bin());
    rejected_edit
        .args(["fluency", "record"])
        .arg(&work)
        .arg("--claims")
        .arg(&claims)
        .arg("--edits")
        .arg(&edits);
    let mut missing_input = Command::new(bin());
    missing_input
        .arg("extract")
        .arg(work.join(PATH))
        .arg("--out")
        .arg(work.join("out"));
    let mut invalid_reply = Command::new(bin());
    invalid_reply.arg("merge").arg(&work);
    for (mut command, name, code, marker) in [
        (rejected_edit, "fluency", "workflow", LOCKED),
        (missing_input, "extract", "io", PATH),
        (invalid_reply, "merge", "worksheet", HEADER),
    ] {
        let logs_at = temp.path().join(name);
        let rejected = command.arg("--log-dir").arg(&logs_at).output()?;
        assert!(!rejected.status.success(), "{name} accepted invalid input");
        assert!(
            String::from_utf8(rejected.stderr)?.contains(marker),
            "{name} refused for an unexpected reason"
        );
        let log = command_log(&logs_at)?;
        for sensitive in [LOCKED, PATH, HEADER] {
            assert!(!log.contains(sensitive), "{name} recorded input content");
        }
        assert!(log.contains(&format!("command_start command={name}")));
        assert!(
            log.lines()
                .any(|line| line
                    .ends_with(&format!("command_failed command={name} error_code={code}"))),
            "{name} omitted its stable failure code"
        );
    }
    assert_eq!(revayat_core::load_book(&book_file)?, book);
    Ok(())
}

#[test]
fn log_privacy_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let input = work.join("sample-success-input.txt");
    let text = "Sample success body";
    fs::write(&input, text)?;
    let result = Command::new(bin())
        .arg("extract")
        .arg(&input)
        .arg("--out")
        .arg(work.join("work"))
        .arg("--log-dir")
        .arg(work)
        .output()?;
    assert!(result.status.success(), "extract failed: {result:?}");
    let log = command_log(work)?;
    assert!(log.contains("command_start command=extract"));
    assert!(log.contains("command_exit command=extract exit_code=0"));
    assert!(!log.contains("sample-success-input") && !log.contains(text));
    Ok(())
}

#[test]
fn log_failure_case() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    for name in ["blocked-log", "another-blocked-dir"] {
        let path = work.join(name);
        fs::write(&path, "keep this file")?;
        let result = Command::new(bin())
            .current_dir(work)
            .args(["doctor", "--json", "--log-dir"])
            .arg(&path)
            .output()?;
        assert!(result.status.success());
        let value: Value = serde_json::from_slice(&result.stdout)?;
        assert!(value["version"].is_string());
        assert_eq!(
            String::from_utf8(result.stderr)?.trim(),
            "warning: requested operational log could not be written"
        );
        assert_eq!(fs::read_to_string(&path)?, "keep this file");
        assert!(!work.join("logs").exists());
    }
    Ok(())
}

#[test]
fn log_failure_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let log_root = work.join("requested");
    let default = Command::new(bin())
        .current_dir(work)
        .args(["doctor", "--json"])
        .output()?;
    let explicit = Command::new(bin())
        .current_dir(work)
        .args(["doctor", "--json", "--log-dir"])
        .arg(&log_root)
        .output()?;
    for result in [default, explicit] {
        assert!(result.status.success());
        assert!(result.stderr.is_empty());
        let _: Value = serde_json::from_slice(&result.stdout)?;
    }
    assert!(!work.join("logs").exists());
    assert!(command_log(&log_root)?.contains("command_exit command=doctor exit_code=0"));
    Ok(())
}

fn doc_qa_report(report: std::process::Output) -> Result<Value, Box<dyn Error>> {
    assert!(report.status.success(), "document check failed: {report:?}");
    let json: Value = serde_json::from_slice(&report.stdout)?;
    assert!(json["findings"].is_array());
    assert!(json["counts"].is_object());
    assert!(json.get("ok").is_none() && json.get("verified").is_none());
    Ok(json)
}

#[test]
fn missing_fields_case() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let book = qa_book();
    save_book(work.join("book.json"), &book)?;
    let docx = work.join("draft.docx");
    revayat_ooxml::build_docx(&book, &docx, &Default::default())?;
    for (group, action) in [("qa", "docx"), ("doc-qa", "check")] {
        doc_qa_report(
            Command::new(bin())
                .args([group, action])
                .arg(&docx)
                .arg("--json")
                .output()?,
        )?;
    }
    let package_with_book = Command::new(bin())
        .args(["qa", "docx"])
        .arg(&docx)
        .arg("--work")
        .arg(work)
        .arg("--json")
        .output()?;
    doc_qa_report(package_with_book)?;
    let delivery = Command::new(bin())
        .args(["doc-qa", "check"])
        .arg(&docx)
        .arg("--work")
        .arg(work)
        .arg("--json")
        .output()?;
    assert!(!delivery.status.success());
    assert!(delivery.stdout.is_empty());
    assert!(String::from_utf8(delivery.stderr)?.contains("Pending(InitialTranslation)"));

    let guide = fs::read_to_string(
        repo_root().join("skills/revayat-novel/references/multi-agent-workflow.md"),
    )?;
    assert!(
        !guide.contains("`ok: true`") && !guide.contains("`verified: true`"),
        "the workflow asks for fields absent from the document QA report"
    );
    assert!(guide.contains("`findings`") && guide.contains("`counts`"));
    Ok(())
}

fn sample_render(path: &Path, contents: &str) -> Result<(), Box<dyn Error>> {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for entry in [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 72 72] /Resources << >> /Contents 4 0 R >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{contents}\nendstream",
            contents.len()
        ),
    ] {
        offsets.push(pdf.len());
        writeln!(pdf, "{} 0 obj\n{entry}\nendobj", offsets.len())?;
    }
    let xref = pdf.len();
    write!(pdf, "xref\n0 5\n0000000000 65535 f \n")?;
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ")?;
    }
    write!(
        pdf,
        "trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    )?;
    Ok(fs::write(path, pdf)?)
}

#[test]
fn missing_fields_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let mut book = BookDocument::new(
        SourceFormat::Text,
        revayat_core::sha256_bytes(b"Synthetic source"),
        "A letter",
        "en",
    );
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "The first letter".into(),
        ..Chapter::default()
    });
    let book_path = work.join("book.json");
    save_book(&book_path, &book)?;
    let chunks = work.join("chunks");
    let initial = chunk::build_worksheets(&book, &chunks, chunk::ChunkBudget::default())?;
    for mut reply in initial.sheets {
        for unit in &mut reply.units {
            unit.text = "نامهٔ اول".into();
        }
        fs::write(chunks.join(reply.reply_filename()), reply.to_markdown())?;
    }
    merge::merge_work_dir(work)?;
    let book = load_book(&book_path)?;
    assert_eq!(
        meaning::record(work, reviewed(meaning::sheets(work)?), vec![])?,
        EditorialStatus::Accepted
    );
    assert_eq!(
        fluency::record(work, reviewed(fluency::sheets(work, &[])?), vec![])?,
        EditorialStatus::Accepted
    );
    let docx = work.join("reviewed.docx");
    revayat_ooxml::build_docx(&book, &docx, &Default::default())?;

    let pdf = work.join("synthetic-render.pdf");
    sample_render(&pdf, "0 0 0 rg 12 12 20 20 re f")?;
    let pngs = revayat_ingest::render_pdf_pages(&pdf, &work.join("render"), 72.0)?;
    let render = RenderEvidence::capture(
        EvidenceFile::capture(&docx)?,
        EvidenceFile::capture(&pdf)?,
        &pngs,
        72.0,
    )?;
    let render_path = work.join("render.json");
    render.write(&render_path)?;
    let mut stage = StageEvidence {
        stage: TranslationStage::InitialTranslation,
        revision: published_digest(&book)?,
        document: Some(render.document),
        rendering: Some(EvidenceFile::capture(&render_path)?),
        reviewed_pages: render.pages.into_iter().map(|page| page.sha256).collect(),
    };
    for next in TranslationStage::ALL {
        stage.stage = next;
        let path = work.join(format!("{next:?}.json"));
        fs::write(&path, serde_json::to_vec(&stage)?)?;
        pages::record_stage(work, next, &path, 0)?;
    }
    let delivery = Command::new(bin())
        .args(["doc-qa", "check"])
        .arg(&docx)
        .arg("--work")
        .arg(work)
        .arg("--json")
        .output()?;
    assert_eq!(doc_qa_report(delivery)?["findings"], serde_json::json!([]));
    Ok(())
}
