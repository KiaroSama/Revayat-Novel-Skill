use super::*;

#[path = "font_profile.rs"]
mod font_profile;

#[test]
fn protected_output_case() -> TestResult {
    const ASSET: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x02\x00\x00\x00\x02\x08\x00\x00\x00\x00\x57\xdd\x52\xf8\
        \x00\x00\x00\x0eIDAT\x78\x9c\x63\x60\xf8\xcf\xc0\xf0\x1f\x00\x05\x01\x01\xff\x5d\x69\x35\xd9\x00\x00\x00\x00IEND\xae\x42\x60\x82";
    let w = sandbox()?;
    fs::write(w.path("text.txt"), "Inventory sentinel")?;
    success(&w, &["extract", "text.txt", "--out", "work"])?;
    let inventory = w.path("work/book.json");
    let mut book = load_book(&inventory)?;
    fs::create_dir_all(w.path("work/assets"))?;
    fs::write(w.path("work/assets/original.png"), ASSET)?;
    book.assets.push(revayat_core::AssetRecord {
        id: "test-image".into(),
        sha256: revayat_core::sha256_bytes(ASSET),
        media_type: "image/png".into(),
        width_px: 2,
        height_px: 2,
        rel_path: "original.png".into(),
        original_bytes_preserved: true,
    });
    book.chapters[0].blocks.push(Block::Image {
        id: "picture".into(),
        asset_id: "test-image".into(),
        width_emu: 10_000,
        height_emu: 10_000,
        caption: Vec::new(),
    });
    save_book(&inventory, &book)?;
    fs::write(w.path("work/source.pdf"), b"retained source sentinel")?;
    fs::create_dir(w.path("work/meaning"))?;
    fs::write(w.path("work/meaning/review.json"), b"review sentinel")?;
    fs::write(w.path("work/review-copy.docx"), b"custom review sentinel")?;
    success(&w, &["build", "work", "--out", "delivery.docx"])?;
    fs::create_dir_all(w.path("work/pages/receipts"))?;
    fs::copy(
        w.path("delivery.docx"),
        w.path("work/pages/receipts/reviewed.docx"),
    )?;
    fs::hard_link(&inventory, w.path("inventory-alias.docx"))?;
    fs::hard_link(
        w.path("work/assets/original.png"),
        w.path("asset-alias.docx"),
    )?;
    fs::hard_link(
        w.path("work/pages/receipts/reviewed.docx"),
        w.path("review-alias.docx"),
    )?;
    let mut outputs = vec![
        ("work/book.json", "work/book.json"),
        ("work/assets/../source.pdf", "work/source.pdf"),
        ("work/assets/original.png", "work/assets/original.png"),
        ("work/meaning/review.json", "work/meaning/review.json"),
        ("work/review-copy.docx", "work/review-copy.docx"),
        ("work/intake-source.json", "work/intake-source.json"),
        ("inventory-alias.docx", "work/book.json"),
        ("asset-alias.docx", "work/assets/original.png"),
        ("review-alias.docx", "work/pages/receipts/reviewed.docx"),
    ];
    if cfg!(windows) {
        outputs.push(("work/BOOK.JSON", "work/book.json"));
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&inventory, w.path("alias.docx"))?;
        outputs.push(("alias.docx", "work/book.json"));
        fs::write(w.path("retained.pdf"), b"external retained source sentinel")?;
        fs::remove_file(w.path("work/source.pdf"))?;
        std::os::unix::fs::symlink(w.path("retained.pdf"), w.path("work/source.pdf"))?;
        outputs.push(("retained.pdf", "work/source.pdf"));
    }
    for (output, protected) in outputs {
        let before = fs::read(w.path(protected))?;
        w.refuses(&["build", "work", "--out", output], "protected work path")?;
        assert_eq!(fs::read(w.path(protected))?, before);
        assert_eq!(fs::read(w.path(output))?, before);
    }
    for state in [
        "work/batch-source.json",
        "work/batch-reunion-pending.json",
        "work/batch-reunited.json",
        "work/editorial-edit-pending.json",
        "work/font-profile.json",
        "work/font-review.json",
        "work/edition-proof.json",
    ] {
        assert!(!w.path(state).exists());
        w.refuses(&["build", "work", "--out", state], "protected work path")?;
        assert!(!w.path(state).exists());
    }
    Ok(())
}

#[test]
fn edition_proof_cli_refuses_unreviewed_delivery() -> TestResult {
    let w = sandbox()?;
    build_dotted_document(&w)?;
    w.refuses(
        &[
            "edition-pdf",
            "check",
            "work",
            "--docx",
            "edition.v2.docx",
            "--pdf",
            "reading.pdf",
        ],
        "edition-proof.json",
    )?;
    w.refuses(
        &[
            "edition-pdf",
            "prepare",
            "work",
            "--docx",
            "edition.v2.docx",
            "--pdf",
            "reading.pdf",
            "--out",
            "review",
        ],
        "delivery is Pending",
    )?;
    assert!(!w.path("review").exists());
    Ok(())
}

#[test]
fn protected_output_control() -> TestResult {
    let w = sandbox()?;
    fs::write(w.path("text.txt"), "Build and rebuild a synthetic edition.")?;
    success(&w, &["extract", "text.txt", "--out", "work"])?;
    let before = fs::read(w.path("work/book.json"))?;
    for output in ["work/delivery/edition.docx", "work/delivery/edition"] {
        for _ in 0..2 {
            success(&w, &["build", "work", "--out", output])?;
            assert!(revayat_ooxml::Package::open(&w.path(output))?.contains("word/document.xml"));
        }
    }
    assert_eq!(fs::read(w.path("work/book.json"))?, before);
    let output = w.path("work/delivery/edition.docx");
    let current = fs::read(&output)?;
    let checks = std::cell::Cell::new(0);
    let book = load_book(w.path("work/book.json"))?;
    let error = revayat_ooxml::BuildOptions::default().build_checked(&book, &output, |_| {
        checks.set(checks.get() + 1);
        if checks.get() == 2 {
            return Err(revayat_ooxml::OoxmlError::Unsupported(
                "protected work path changed".into(),
            ));
        }
        Ok(())
    });
    assert!(matches!(
        error,
        Err(revayat_ooxml::OoxmlError::Unsupported(_))
    ));
    assert_eq!(checks.get(), 2);
    assert_eq!(fs::read(output)?, current);
    Ok(())
}

fn build_dotted_document(w: &Workspace) -> TestResult {
    fs::write(w.path("text.txt"), "A synthetic reference page.")?;
    success(w, &["extract", "text.txt", "--out", "work"])?;
    success(w, &["build", "work", "--out", "edition.v2.docx"])?;
    Ok(())
}

#[test]
fn render_source_case() -> TestResult {
    let w = sandbox()?;
    build_dotted_document(&w)?;
    fs::create_dir_all(w.path("pdf/nested"))?;
    let bytes = b"%PDF-synthetic reference kept untouched";
    let source = w.path("pdf/edition.v2.pdf");
    fs::write(&source, bytes)?;
    fs::hard_link(&source, w.path("hardlink-reference.pdf"))?;
    let mut aliases = vec!["pdf/edition.v2.pdf", "pdf/nested/../edition.v2.pdf"];
    if cfg!(windows) {
        aliases.push("pdf/EDITION.V2.PDF");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&source, w.path("reference.pdf"))?;
        aliases.push("reference.pdf");
    }
    aliases.push("hardlink-reference.pdf");
    for alias in aliases {
        w.refuses(
            &[
                "render-qa",
                "edition.v2.docx",
                "--source",
                alias,
                "--out",
                "pdf",
            ],
            "would overwrite the reference PDF",
        )?;
        assert_eq!(fs::read(&source)?, bytes);
        for path in [
            "target_pages",
            "source_pages",
            "diff_pages",
            "render-evidence.json",
        ] {
            assert!(!w.path("pdf").join(path).exists());
        }
    }
    Ok(())
}

#[test]
fn render_source_control() -> TestResult {
    if revayat_pipeline::render::word_backend().is_none() {
        assert!(std::env::var_os("REVAYAT_EQUIPPED").is_none());
        return Ok(());
    }
    let w = sandbox()?;
    build_dotted_document(&w)?;
    success(&w, &["wordrender", "edition.v2.docx", "--out", "initial"])?;
    fs::create_dir(w.path("qa"))?;
    let reference = w.path("qa/reference.pdf");
    fs::copy(w.path("initial/edition.v2.pdf"), &reference)?;
    let before = fs::read(&reference)?;
    let report: Value = w.ok(&[
        "render-qa",
        "edition.v2.docx",
        "--source",
        "qa/reference.pdf",
        "--out",
        "qa",
        "--dpi",
        "72",
        "--json",
    ])?;
    assert_eq!(report["source_pages"], 1);
    assert_eq!(report["target_pages"], 1);
    assert_eq!(fs::read(&reference)?, before);
    assert!(w.path("qa/edition.v2.pdf").is_file());
    assert!(w.path("qa/render-evidence.json").is_file());
    Ok(())
}

#[test]
fn render_set_case() -> TestResult {
    if revayat_pipeline::render::word_backend().is_none() {
        assert!(std::env::var_os("REVAYAT_EQUIPPED").is_none());
        return Ok(());
    }
    let w = sandbox()?;
    build_dotted_document(&w)?;
    success(
        &w,
        &["render-qa", "edition.v2.docx", "--out", "qa", "--dpi", "72"],
    )?;
    let accepted_paths = [
        "edition.v2.pdf",
        "target_pages/page-0001.png",
        "render-evidence.json",
    ];
    let snapshot = accepted_paths
        .map(|name| fs::read(w.path("qa").join(name)))
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?;
    fs::write(
        w.path("changed.txt"),
        "A completely different heading and a changed review sample.",
    )?;
    success(&w, &["extract", "changed.txt", "--out", "changed-work"])?;
    success(&w, &["build", "changed-work", "--out", "edition.v2.docx"])?;
    fs::write(w.path("bad-reference.pdf"), b"%PDF-invalid synthetic page")?;
    let failure = w.run(&[
        "render-qa",
        "edition.v2.docx",
        "--source",
        "bad-reference.pdf",
        "--out",
        "qa",
        "--dpi",
        "72",
    ])?;
    assert_eq!(failure.status.code(), Some(1));
    for (name, before) in accepted_paths.iter().zip(snapshot) {
        assert!(
            fs::read(w.path("qa").join(name))? == before,
            "changed accepted path {name}"
        );
    }
    assert!(String::from_utf8(failure.stderr)?.contains("already contains render output"));

    let fresh = w.run(&[
        "render-qa",
        "edition.v2.docx",
        "--source",
        "bad-reference.pdf",
        "--out",
        "fresh",
        "--dpi",
        "72",
    ])?;
    assert_eq!(fresh.status.code(), Some(1));
    for path in accepted_paths {
        assert!(!w.path("fresh").join(path).exists());
    }
    assert!(String::from_utf8(fresh.stderr)?.contains("render diagnostics"));
    Ok(())
}

#[test]
fn render_set_control() -> TestResult {
    if revayat_pipeline::render::word_backend().is_none() {
        assert!(std::env::var_os("REVAYAT_EQUIPPED").is_none());
        return Ok(());
    }
    let w = sandbox()?;
    build_dotted_document(&w)?;
    fs::create_dir(w.path("qa"))?;
    fs::write(w.path("qa/keep.txt"), b"unrelated file")?;
    let report: Value = w.ok(&["render-qa", "edition.v2.docx", "--out", "qa", "--dpi", "72"])?;
    assert_eq!(fs::read(w.path("qa/keep.txt"))?, b"unrelated file");
    let evidence: revayat_pipeline::stages::RenderEvidence =
        serde_json::from_slice(&fs::read(w.path("qa/render-evidence.json"))?)?;
    let expected = revayat_pipeline::stages::EvidenceFile::capture(&w.path("qa/edition.v2.pdf"))?;
    assert_eq!(evidence.pdf, expected);
    assert_eq!(report["pdf"], serde_json::to_value(&expected.path)?);
    assert_eq!(evidence.pages.len(), 1);
    assert_eq!(
        revayat_core::sha256_file(w.path("qa").join(&evidence.pages[0].path))?,
        evidence.pages[0].sha256
    );
    Ok(())
}
