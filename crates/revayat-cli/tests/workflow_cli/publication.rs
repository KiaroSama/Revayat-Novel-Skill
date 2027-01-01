use super::*;
use std::{
    fs::File,
    time::{Duration, UNIX_EPOCH},
};

#[test]
fn lint_check_case() -> TestResult {
    let w = sandbox()?;
    let input = "كتاب من";
    let path = w.path("fa.txt");
    for (mode, output_mode) in [
        ("--in-place", "--check"),
        ("--fix", "--check"),
        ("--in-place", "--json"),
        ("--fix", "--json"),
    ] {
        fs::write(&path, input)?;
        let out = w.run(&["persian-lint", output_mode, mode, "fa.txt"])?;
        assert_eq!(fs::read(&path)?, input.as_bytes(), "{output_mode} {mode}");
        assert_eq!(out.status.code(), Some(2), "{output_mode} {mode}");
        assert!(out.stdout.is_empty(), "{output_mode} {mode}");
        let error = String::from_utf8(out.stderr)?;
        assert!(
            error.contains(output_mode) && error.contains(mode),
            "{error}"
        );
    }
    Ok(())
}

#[test]
fn lint_check_control() -> TestResult {
    let w = sandbox()?;
    let input = "كتاب من";
    let fixed = "کتاب من";
    let path = w.path("fa.txt");
    fs::write(&path, input)?;
    for flags in [&["--check"][..], &[]] {
        let out = w.run(&[&["persian-lint"][..], flags, &["fa.txt"]].concat())?;
        assert_eq!(out.status.code(), Some(1), "{flags:?}");
        assert!(String::from_utf8(out.stdout)?.contains(fixed), "{flags:?}");
        assert_eq!(fs::read(&path)?, input.as_bytes(), "{flags:?}");
    }
    assert_eq!(success(&w, &["persian-lint", "--fix", "fa.txt"])?, fixed);
    assert_eq!(fs::read(&path)?, input.as_bytes());
    for flags in [&["--in-place"][..], &["--fix", "--in-place"]] {
        fs::write(&path, input)?;
        success(&w, &[&["persian-lint"][..], flags, &["fa.txt"]].concat())?;
        assert_eq!(fs::read(&path)?, fixed.as_bytes(), "{flags:?}");
    }
    Ok(())
}

#[test]
fn lint_publish_case() -> TestResult {
    let w = sandbox()?;
    for (name, source) in [("word", "کتاب"), ("digits", "شماره ۱۲")] {
        let path = w.path(name);
        fs::write(&path, source)?;
        let file = File::options().write(true).open(&path)?;
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000_000))?;
        drop(file);
        let initial = fs::metadata(&path)?;
        success(&w, &["persian-lint", "--fix", "--in-place", name])?;
        assert_eq!(fs::read_to_string(&path)?, source);
        let after = fs::metadata(&path)?;
        assert_eq!(after.modified()?, initial.modified()?);
        assert_eq!(after.permissions(), initial.permissions());
    }
    let path = w.path("original");
    let alias = w.path("alias");
    fs::write(&path, "كتاب")?;
    fs::hard_link(&path, &alias)?;
    success(&w, &["persian-lint", "--in-place", "original"])?;
    assert_eq!(fs::read_to_string(path)?, "کتاب");
    assert_eq!(fs::read_to_string(alias)?, "كتاب");
    Ok(())
}

#[test]
fn lint_publish_control() -> TestResult {
    let w = sandbox()?;
    fs::create_dir(w.path("samples"))?;
    for (name, source, expected) in [("word", "كتاب", "کتاب"), ("digits", "شماره 12", "شماره ۱۲")]
    {
        let relative = format!("samples/{name}");
        let path = w.path(&relative);
        fs::write(&path, source)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o640))?;
        }
        let permissions = fs::metadata(&path)?.permissions();
        success(&w, &["persian-lint", "--in-place", &relative])?;
        assert_eq!(fs::read_to_string(&path)?, expected);
        assert_eq!(fs::metadata(&path)?.permissions(), permissions);
    }
    assert_eq!(fs::read_dir(w.path("samples"))?.count(), 2);
    Ok(())
}

fn speech_book() -> TestResult<Workspace> {
    let w = Workspace::new(1, SourceFormat::Text)?;
    let path = w.path("work/book.json");
    let mut book = load_book(&path)?;
    let paragraph = |id: &str, text: &str, italic, verbatim| Block::Paragraph {
        page_break_before: None,
        id: id.into(),
        style: None,
        align: None,
        rtl: true,
        runs: vec![TextRun {
            text: text.into(),
            italic,
            verbatim,
            ..Default::default()
        }],
    };
    book.chapters[0].blocks = vec![
        paragraph("opening", "«گفتم که", false, false),
        Block::PageBreak {
            id: "page-one".into(),
        },
        paragraph("closing", "نمی‌تونم بیام.»", false, false),
        paragraph("pause", "لحظه‌ای به در خیره شد.", false, false),
        paragraph("reply", "«ببخشید، می‌شه صبر کنین؟»", false, false),
        paragraph("title-quote", "«خانه‌ی خاموش»", false, false),
        paragraph("thought-one", "حالا از کجا", true, false),
        Block::PageBreak {
            id: "page-two".into(),
        },
        paragraph("thought-two", "پیداش کنم؟", true, false),
        paragraph("protected", "«نمونهٔ کد»", false, true),
        paragraph("unclear", "«شاید", false, false),
    ];
    save_book(&path, &book)?;
    Ok(w)
}

#[test]
fn speech_review_case() -> TestResult {
    let w = speech_book()?;
    let book_path = w.path("work/book.json");
    let before = fs::read(&book_path)?;
    let view: Value = w.ok(&["speech-review", "view", "work"])?;
    assert!(!w.path("work/speech-review.json").exists());
    let candidates = view["candidates"]
        .as_array()
        .ok_or("expected candidate array")?;
    assert_eq!(candidates.len(), 6);
    assert_eq!(candidates[0]["cue"], "quotation");
    assert_eq!(candidates[0]["spans"][0]["unit"], "opening");
    assert_eq!(candidates[0]["spans"][1]["unit"], "closing");
    assert_eq!(candidates[1]["cue"], "between_cues");
    assert_eq!(candidates[1]["spans"][0]["unit"], "pause");
    assert_eq!(candidates[4]["cue"], "italic");
    assert_eq!(candidates[4]["spans"][0]["unit"], "thought-one");
    assert_eq!(candidates[4]["spans"][1]["unit"], "thought-two");
    assert_eq!(candidates[5]["cue"], "unbalanced_quotation");
    let units = revayat_core::published_units(&load_book(&book_path)?);
    for span in candidates
        .iter()
        .flat_map(|candidate| candidate["spans"].as_array().into_iter().flatten())
    {
        let unit = units
            .iter()
            .find(|unit| span["unit"] == unit.id)
            .ok_or("missing mapped unit")?;
        let start = usize::try_from(span["start"].as_u64().ok_or("missing span start")?)?;
        let end = usize::try_from(span["end"].as_u64().ok_or("missing span end")?)?;
        assert_eq!(unit.text.get(start..end), span["text"].as_str());
    }
    let mut decisions: Vec<_> = candidates.iter().zip(["spoken", "narrative", "spoken", "title", "inner_thought", "unknown"])
        .map(|(candidate, classification)| json!({"candidate":candidate["id"],"classification":classification})).collect();
    w.write(
        "review.json",
        &json!({"request":view["request"],"reviewer":"Fiction reader","decisions":decisions}),
    )?;
    let recorded: Value = w.ok(&["speech-review", "record", "work", "--review", "review.json"])?;
    assert_eq!(recorded["classified"], 5);
    assert_eq!(recorded["unknown"], 1);
    let status = w.run(&["speech-review", "status", "work"])?;
    assert_eq!(status.status.code(), Some(1));
    assert_eq!(serde_json::from_slice::<Value>(&status.stdout)?, recorded);
    assert!(!fs::read_to_string(w.path("work/speech-review.json"))?.contains("گفتم"));
    decisions[5]["classification"] = json!("narrative");
    w.write(
        "review.json",
        &json!({"request":view["request"],"reviewer":"Fiction reader","decisions":decisions}),
    )?;
    let _: Value = w.ok(&["speech-review", "record", "work", "--review", "review.json"])?;
    let status: Value = w.ok(&["speech-review", "status", "work"])?;
    assert_eq!(status["classified"], 6);
    assert_eq!(status["unknown"], 0);
    assert_eq!(fs::read(book_path)?, before);
    Ok(())
}

#[test]
fn speech_review_stale_and_invalid_decisions_preserve_artifacts() -> TestResult {
    let w = speech_book()?;
    let view: Value = w.ok(&["speech-review", "view", "work"])?;
    let candidates = view["candidates"].as_array().ok_or("expected candidates")?;
    let decisions: Vec<_> = candidates
        .iter()
        .map(|candidate| json!({"candidate":candidate["id"],"classification":"unknown"}))
        .collect();
    let review =
        json!({"request":view["request"],"reviewer":"Fiction reader","decisions":decisions});
    let command = ["speech-review", "record", "work", "--review", "review.json"];
    let receipt = w.path("work/speech-review.json");
    for invalid in [
        json!([]),
        json!([decisions[0], decisions[0]]),
        json!([{"candidate":"unbound","classification":"unknown"}]),
    ] {
        let mut candidate = review.clone();
        candidate["decisions"] = invalid;
        w.write("review.json", &candidate)?;
        assert!(!w.run(&command)?.status.success());
        assert!(!receipt.exists());
    }
    w.write("review.json", &review)?;
    let _: Value = w.ok(&command)?;
    let stored = fs::read(&receipt)?;
    let book_path = w.path("work/book.json");
    let mut book = load_book(&book_path)?;
    let Block::Paragraph { runs, .. } = &mut book.chapters[0].blocks[0] else {
        return Err("expected a paragraph".into());
    };
    runs[0].text.push_str(" آهسته");
    save_book(&book_path, &book)?;
    let revised = fs::read(&book_path)?;
    w.refuses(&command, "stale artifact")?;
    w.refuses(&["speech-review", "status", "work"], "stale artifact")?;
    assert_eq!(fs::read(receipt)?, stored);
    assert_eq!(fs::read(book_path)?, revised);
    Ok(())
}
