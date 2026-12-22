use super::*;

// Two RGBA pixels, one colored and one gray. Small enough for a 300-page job.
const PAGE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 244, 34, 127, 138, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 188, 199, 192, 240, 255,
    223, 157, 59, 12, 0, 20, 65, 4, 149, 15, 248, 11, 26, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];

#[test]
fn batch_survey_sorts_one_level_and_handles_hundreds_of_pages() -> TestResult {
    let w = sandbox()?;
    fs::create_dir_all(w.path("pages/nested"))?;
    fs::write(w.path("pages/nested/skip.png"), PAGE)?;
    fs::write(w.path("pages/notes.txt"), b"skip")?;
    for i in (1..=300).rev() {
        fs::write(w.path(format!("pages/{i:03}.PNG")), PAGE)?;
    }
    let report: Value = w.ok(&["clean-scan", "batch", "pages", "--mode", "survey", "--json"])?;
    assert_eq!(report["succeeded"], 300);
    assert_eq!(report["failed"], 0);
    let pages = report["items"].as_array().ok_or("missing page results")?;
    assert_eq!(pages.len(), 300);
    for (i, page) in pages.iter().enumerate() {
        assert_eq!(page["index"], i + 1);
        assert_eq!(
            Path::new(page["input"].as_str().ok_or("input")?),
            Path::new("pages").join(format!("{:03}.PNG", i + 1))
        );
        assert_eq!(page["survey"]["colored_fraction"], 0.5);
        assert_eq!(page["outputs"], json!([]));
    }
    assert_eq!(fs::read_dir(w.path("pages"))?.count(), 302);
    Ok(())
}

#[test]
fn batch_continues_after_errors_and_preserves_order_and_sources() -> TestResult {
    let w = sandbox()?;
    for dir in ["z", "a"] {
        fs::create_dir(w.path(dir))?;
        fs::write(w.path(dir).join("p.png"), PAGE)?;
    }
    fs::write(w.path("broken.png"), b"invalid")?;
    let out = w.run(&[
        "clean-scan",
        "batch",
        "z/p.png",
        "broken.png",
        "result/000001.png",
        "a/p.png",
        "--out",
        "result",
        "--force",
        "--threshold",
        "210",
        "--json",
    ])?;
    assert_eq!(out.status.code(), Some(1));
    let result: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(result["mode"], "run");
    assert_eq!(result["failed"], 2);
    assert_eq!(result["succeeded"], 2);
    let items = &result["items"];
    assert_eq!(items[0]["input"], "z/p.png");
    assert_eq!(items[3]["input"], "a/p.png");
    for idx in [1, 2] {
        assert!(items[idx]["error"].is_string());
        assert_eq!(items[idx]["outputs"], json!([]));
        assert!(!w.path(format!("result/{:06}.png", idx + 1)).exists());
    }
    let single: Value = w.ok(&[
        "clean-scan",
        "run",
        "z/p.png",
        "--out",
        "single.png",
        "--force",
        "--threshold",
        "210",
        "--json",
    ])?;
    assert_eq!(single["cleaned"], true);
    for idx in [0, 3] {
        assert_eq!(items[idx]["survey"], single);
        let output = w.path(items[idx]["outputs"][0].as_str().ok_or("output")?);
        assert_eq!(output, w.path(format!("result/{:06}.png", idx + 1)));
        assert_eq!(fs::read(output)?, fs::read(w.path("single.png"))?);
    }
    assert_eq!(fs::read(w.path("z/p.png"))?, PAGE);
    assert_eq!(fs::read(w.path("a/p.png"))?, PAGE);
    Ok(())
}

#[test]
fn batch_preview_matches_single_and_reports_invalid_pages() -> TestResult {
    let w = sandbox()?;
    fs::write(w.path("p.png"), PAGE)?;
    let single: Vec<PathBuf> = w.ok(&[
        "clean-scan",
        "preview",
        "p.png",
        "--out",
        "one",
        "--force",
        "--json",
    ])?;
    let report: Value = w.ok(&[
        "clean-scan",
        "batch",
        "p.png",
        "--mode",
        "preview",
        "--out",
        "pairs",
        "--force",
        "--json",
    ])?;
    for (i, name) in ["original.png", "cleaned.png"].iter().enumerate() {
        let published = w.path(report["items"][0]["outputs"][i].as_str().ok_or("preview")?);
        assert_eq!(published, w.path("pairs/000001").join(name));
        assert_eq!(fs::read(published)?, fs::read(w.path(&single[i]))?);
    }
    let out = w.run(&[
        "clean-scan",
        "batch",
        "missing.png",
        "p.png",
        "--mode",
        "preview",
        "--out",
        "proofs",
    ])?;
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout)?;
    assert!(text.contains("missing.png") && text.contains("p.png"));
    assert!(!w.path("proofs/000001").exists());
    assert!(w.path("proofs/000002/cleaned.png").is_file());
    assert_eq!(fs::read_dir(w.path("proofs"))?.count(), 1);
    Ok(())
}

#[test]
fn batch_rejects_conflicting_options_and_existing_outputs() -> TestResult {
    let w = sandbox()?;
    fs::create_dir(w.path("empty"))?;
    fs::write(w.path("p.png"), PAGE)?;
    w.refuses(
        &["clean-scan", "batch", "empty", "--out", "none"],
        "no scan",
    )?;
    w.refuses(&["clean-scan", "batch", "p.png"], "--out")?;
    w.refuses(
        &[
            "clean-scan",
            "batch",
            "p.png",
            "--mode",
            "survey",
            "--force",
        ],
        "survey",
    )?;
    w.refuses(
        &[
            "clean-scan",
            "batch",
            "p.png",
            "--mode",
            "survey",
            "--out",
            "none",
        ],
        "survey",
    )?;
    assert!(!w.path("none").exists());
    fs::write(w.path("empty/000001.png"), b"preserve")?;
    w.refuses(
        &["clean-scan", "batch", "p.png", "--out", "empty"],
        "new output directory",
    )?;
    assert_eq!(fs::read(w.path("empty/000001.png"))?, b"preserve");
    let text = success(&w, &["clean-scan", "batch", "p.png", "--out", "fresh"])?;
    assert!(text.contains("000001.png"));
    let text = success(&w, &["clean-scan", "batch", "p.png", "--mode", "survey"])?;
    assert!(text.contains("2x1"));
    Ok(())
}
