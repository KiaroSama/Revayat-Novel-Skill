use super::*;

fn role(face: &str, size: u16, italic: bool, alignment: &str) -> Value {
    json!({
        "source": {
            "evidence": "Synthetic source role specimen",
            "family": "Synthetic source face",
            "size_half_points": size,
            "weight": 400,
            "italic": italic,
            "alignment": alignment,
        },
        "face": face,
        "size_half_points": size,
        "italic": italic,
        "alignment": alignment
    })
}

fn profile_book(w: &Workspace) -> TestResult<BookDocument> {
    let mut book = BookDocument::new(
        SourceFormat::Text,
        revayat_core::sha256_bytes(b"source controls"),
        "عنوان",
        "fa",
    );
    let body = |id: &str, text: &str, italic: bool, hyperlink: Option<&str>| Block::Paragraph {
        page_break_before: None,
        id: id.into(),
        rtl: true,
        style: None,
        align: None,
        runs: vec![TextRun {
            text: text.into(),
            italic,
            hyperlink: hyperlink.map(str::to_owned),
            ..Default::default()
        }],
    };
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "فصل".into(),
        blocks: vec![
            Block::Heading {
                page_break_before: None,
                id: "opening".into(),
                level: 1,
                runs: vec![TextRun {
                    text: "فصل".into(),
                    ..Default::default()
                }],
            },
            body("body", "Latin و فارسی", false, None),
            body("dialogue", "گفت‌وگو", true, None),
            body("thought", "اندیشه", false, None),
            body("credits", "اعتبار", false, None),
            body("link", "پیوند", false, Some("https://example.org/")),
        ],
        ..Default::default()
    });
    fs::create_dir(w.path("work"))?;
    save_book(w.path("work/book.json"), &book)?;
    Ok(book)
}

fn profile(book: &BookDocument) -> TestResult<Value> {
    Ok(json!({
        "schema": "revayat-novel/font-profile@1",
        "revision": revayat_core::published_digest(book)?,
        "font_pack": "Vazirmatn-33.003-OFL-1.1",
        "roles": {
            "title": role("bold", 56, false, "center"),
            "chapter_opening": role("medium", 44, false, "center"),
            "body": role("regular", 24, false, "start"),
            "spoken": role("regular", 25, false, "start"),
            "thought": role("light", 22, false, "start"),
            "credits": role("light", 18, false, "center"),
            "linked": role("medium", 26, false, "start")
        },
        "blocks": {"dialogue": "spoken", "thought": "thought", "credits": "credits"}
    }))
}

#[test]
fn font_profile_preserves_roles_and_leaves_default_build_available() -> TestResult {
    let w = sandbox()?;
    let book = profile_book(&w)?;
    success(&w, &["build", "work", "--out", "default.docx"])?;
    let mut plain = revayat_ooxml::Package::open(&w.path("default.docx"))?;
    assert!(!plain.contains(revayat_ooxml::FONT_PROFILE_PART));
    assert!(
        !plain
            .xml("word/document.xml")?
            .contains(r#"w:jc w:val="center""#)
    );
    let baseline = revayat_ooxml::check_docx(&w.path("default.docx"), Some(&book))?;
    assert!(baseline.summary(None).ok, "{baseline:?}");
    w.write("work/font-profile.json", &profile(&book)?)?;
    let default_report: Value =
        w.ok(&["qa", "docx", "default.docx", "--work", "work", "--json"])?;
    assert_eq!(default_report["findings"], json!([]));
    let intended = w.run(&[
        "qa",
        "docx",
        "default.docx",
        "--work",
        "work",
        "--font-profile",
        "--json",
    ])?;
    assert_eq!(intended.status.code(), Some(1));
    let refused: Value = serde_json::from_slice(&intended.stdout)?;
    assert!(
        refused["findings"]
            .as_array()
            .ok_or("missing QA findings")?
            .iter()
            .any(|finding| finding["code"] == "font-profile-stamp")
    );
    success(
        &w,
        &["build", "work", "--out", "profiled.docx", "--font-profile"],
    )?;
    let report: Value = w.ok(&["qa", "docx", "profiled.docx", "--work", "work", "--json"])?;
    assert_eq!(report["findings"], json!([]));
    let mut package = revayat_ooxml::Package::open(&w.path("profiled.docx"))?;
    assert!(package.contains(revayat_ooxml::FONT_PROFILE_PART));
    let xml = package.xml("word/document.xml")?;
    assert_eq!(xml.matches(r#"w:jc w:val="center""#).count(), 3);
    for size in [56, 44, 24, 25, 22, 18, 26] {
        assert!(xml.contains(&format!(r#"<w:szCs w:val="{size}"/>"#)));
    }
    for face in ["Vazirmatn", "Vazirmatn Light", "Vazirmatn Medium"] {
        assert!(xml.contains(&format!(r#"w:cs="{face}""#)));
    }
    assert_eq!(xml.matches(r#"<w:iCs w:val="1"/>"#).count(), 1);
    let no_profile = revayat_ooxml::check_docx(&w.path("profiled.docx"), Some(&book))?;
    assert!(
        no_profile
            .findings
            .iter()
            .any(|f| f.code == "font-profile-required")
    );
    Ok(())
}

#[test]
fn font_profile_refuses_missing_license_alignment_and_stale_editions() -> TestResult {
    let w = sandbox()?;
    let book = profile_book(&w)?;
    let original = profile(&book)?;
    let mut missing_license = original.clone();
    missing_license
        .as_object_mut()
        .ok_or("missing profile object")?
        .remove("font_pack");
    let mut alignment = original.clone();
    alignment["roles"]["body"]["alignment"] = json!("center");
    let mut stale = original;
    stale["revision"] = json!("pub3:old");
    for (profile, detail) in [
        (missing_license, "font_pack"),
        (alignment, "center alignment"),
        (stale, "revision differs"),
    ] {
        w.write("work/font-profile.json", &profile)?;
        w.refuses(
            &["build", "work", "--out", "profiled.docx", "--font-profile"],
            detail,
        )?;
        assert!(!w.path("profiled.docx").exists());
    }
    Ok(())
}

#[test]
#[ignore = "requires an equipped Word or LibreOffice renderer"]
fn font_profile_equipped_render_records_or_refuses_the_actual_faces() -> TestResult {
    let w = sandbox()?;
    let book = profile_book(&w)?;
    w.write("work/font-profile.json", &profile(&book)?)?;
    success(
        &w,
        &["build", "work", "--out", "profiled.docx", "--font-profile"],
    )?;
    let backend =
        revayat_pipeline::render::word_backend().ok_or("Word or LibreOffice is required")?;
    println!("font profile renderer: {backend:?}");
    let output = w.run(&[
        "render-qa",
        "profiled.docx",
        "--work",
        "work",
        "--out",
        "render",
        "--dpi",
        "72",
    ])?;
    if output.status.success() {
        let report: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(report["font_review"]["glyphs_verified"], false);
        assert_eq!(
            report["font_review"]["roles"].as_array().map(Vec::len),
            Some(7)
        );
        assert!(w.path("render/render-evidence.json").exists());
        println!("all required font programs observed; human glyph review remains pending");
    } else {
        let detail = String::from_utf8(output.stderr)?;
        assert!(
            detail.contains("substituted or missing font profile face")
                || detail.contains("could not be identified from its program"),
            "{detail}"
        );
        let diagnostics = fs::read_dir(w.path("render"))?
            .filter_map(Result::ok)
            .any(|entry| entry.path().join("profiled.pdf").is_file());
        assert!(diagnostics);
        assert!(!w.path("render/profiled.pdf").exists());
        assert!(!w.path("render/render-evidence.json").exists());
        println!("font profile render refused: {}", detail.trim());
    }
    Ok(())
}
