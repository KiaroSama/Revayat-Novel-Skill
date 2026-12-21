use super::*;

fn scoped_install(
    workspace: &Workspace,
    args: &[&str],
    user_home: Option<&Path>,
    profile: Option<&Path>,
) -> TestResult<Output> {
    let logs = sandbox()?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_revayat-novel"));
    command
        .current_dir(workspace.path("."))
        .arg("--log-dir")
        .arg(logs.path("."))
        .args(["install", "--agent", "codex"])
        .args(args)
        .env_remove("HOME")
        .env_remove("USERPROFILE");
    if let Some(path) = user_home {
        command.env("HOME", path);
    }
    if let Some(path) = profile {
        command.env("USERPROFILE", path);
    }
    Ok(command.output()?)
}

#[test]
fn installer_home_case() -> TestResult {
    for (home, profile) in [
        (None, None),
        (Some(Path::new("")), Some(Path::new(""))),
        (Some(Path::new(".")), Some(Path::new("profile"))),
    ] {
        for args in [&[][..], &["--scope", "user", "--status"][..]] {
            let w = sandbox()?;
            let initial = fs::read_dir(w.path("."))?.count();
            let result = scoped_install(&w, args, home, profile)?;
            assert!(!result.status.success(), "{home:?}/{profile:?}: {args:?}");
            assert!(String::from_utf8_lossy(&result.stderr).contains("absolute home"));
            assert_eq!(fs::read_dir(w.path("."))?.count(), initial);
        }
    }
    Ok(())
}

#[test]
fn installer_home_control() -> TestResult {
    for invalid_home in [None, Some(Path::new("")), Some(Path::new("."))] {
        let project = sandbox()?;
        let profile = sandbox()?;
        let profile_path = profile.path(".").canonicalize()?;
        let result = scoped_install(&project, &[], invalid_home, Some(&profile_path))?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(
            profile
                .path(".codex/skills/revayat-novel/SKILL.md")
                .is_file()
        );
        assert!(!project.path(".codex").exists());
        assert!(!project.path(".revayat-novel-installer").exists());
    }
    let project = sandbox()?;
    let result = scoped_install(&project, &["--scope", "project"], None, None)?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        project
            .path(".codex/skills/revayat-novel/SKILL.md")
            .is_file()
    );
    Ok(())
}

fn ocr_sidecar(workspace: &Workspace, raster: &str, output: &str) -> TestResult<Value> {
    let report: Value = workspace.ok(&[
        "ocr-sidecar",
        raster,
        "--out",
        output,
        "--lang",
        "fas",
        "--json",
    ])?;
    assert_eq!(report["pages"], 1);
    let sidecar: Value =
        serde_json::from_slice(&fs::read(workspace.path(output).join("ocr_sidecar.json"))?)?;
    assert_eq!(sidecar["language"], "fas");
    assert_eq!(sidecar["recognition"], "tesseract-tsv");
    assert_eq!(
        sidecar["source_sha256"],
        revayat_core::sha256_file(workspace.path(raster))?
    );
    assert_eq!(sidecar["pages"].as_array().ok_or("missing pages")?.len(), 1);
    assert_eq!(
        sidecar["layout"].as_array().ok_or("missing layout")?.len(),
        1
    );
    Ok(sidecar)
}

#[test]
#[ignore = "requires Tesseract Persian data and LibreOffice on equipped Linux"]
fn ocr_discovery_case() -> TestResult {
    let w = sandbox()?;
    fs::write(
        w.path("persian.md"),
        "# کتاب\n\nاین کتاب را می‌خوانم.\n\nاین کتاب را می‌خوانم.\n",
    )?;
    success(
        &w,
        &[
            "extract",
            "persian.md",
            "--source-lang",
            "fa",
            "--out",
            "work",
        ],
    )?;
    success(&w, &["build", "work", "--out", "book.docx"])?;
    success(&w, &["wordrender", "book.docx", "--out", "pdf"])?;
    let rasters = revayat_ingest::render_pdf_selection(
        &w.path("pdf/book.pdf"),
        &w.path("raster"),
        300.0,
        Some(&std::collections::BTreeSet::from([1])),
    )?;
    assert_eq!(rasters.len(), 1);
    let raster = rasters[0].strip_prefix(w.path(""))?;
    let sidecar = ocr_sidecar(
        &w,
        raster.to_str().ok_or("non-Unicode fixture path")?,
        "ocr",
    )?;
    let page: revayat_ingest::OcrPage = serde_json::from_value(sidecar["pages"][0].clone())?;
    let layout = &sidecar["layout"][0];
    assert_eq!(page.page_number, 1);
    assert_eq!(layout["page_number"], page.page_number);
    assert_eq!(layout["raster_basis"], "source_image");
    assert_eq!(layout["raster_sha256"], sidecar["source_sha256"]);
    assert_eq!(layout["width_px"], page.width_px);
    assert_eq!(layout["height_px"], page.height_px);
    assert!(page.tokens.iter().any(|token| {
        token
            .text
            .chars()
            .any(|ch| matches!(ch, '\u{0600}'..='\u{06ff}') && ch.is_alphabetic())
    }));
    for token in &page.tokens {
        let [left, top, right, bottom] = token.bbox_px;
        assert!(!token.text.trim().is_empty());
        assert!(left < right && right <= page.width_px);
        assert!(top < bottom && bottom <= page.height_px);
    }
    let mut covered = Vec::new();
    for region in layout["regions"].as_array().ok_or("missing regions")? {
        if region["content"]["kind"] == "ocr_line" {
            let indices: Vec<usize> =
                serde_json::from_value(region["content"]["token_indices"].clone())?;
            covered.extend(indices);
        }
    }
    covered.sort_unstable();
    assert_eq!(covered, (0..page.tokens.len()).collect::<Vec<_>>());
    Ok(())
}

#[test]
#[ignore = "requires Tesseract Persian data on equipped Linux"]
fn ocr_discovery_control() -> TestResult {
    let w = sandbox()?;
    let pixel_bytes = 256_u32 * 128 * 3;
    let mut bitmap = vec![0_u8; 54];
    bitmap[..2].copy_from_slice(b"BM");
    for (offset, value) in [
        (2, 54 + pixel_bytes),
        (10, 54),
        (14, 40),
        (18, 256),
        (22, 128),
        (34, pixel_bytes),
    ] {
        bitmap[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    bitmap[26] = 1;
    bitmap[28] = 24;
    bitmap.resize(54 + pixel_bytes as usize, 255);
    fs::write(w.path("blank.bmp"), bitmap)?;
    let sidecar = ocr_sidecar(&w, "blank.bmp", "blank")?;
    assert_eq!(sidecar["pages"][0]["page_number"], 1);
    assert_eq!(sidecar["layout"][0]["page_number"], 1);
    assert_eq!(sidecar["pages"][0]["tokens"], json!([]));
    assert_eq!(sidecar["layout"][0]["regions"], json!([]));

    let unsupported = w.run(&[
        "ocr-sidecar",
        "blank.bmp",
        "--out",
        "missing-language",
        "--lang",
        "revayat_unavailable_test_language",
        "--json",
    ])?;
    assert!(!unsupported.status.success());
    assert!(String::from_utf8_lossy(&unsupported.stderr).contains("tesseract"));
    assert!(!w.path("missing-language/ocr_sidecar.json").exists());
    Ok(())
}
