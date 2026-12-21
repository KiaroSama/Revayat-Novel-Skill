use super::*;

#[test]
fn findings_guide_case() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let book = qa_book();
    save_book(work.join("book.json"), &book)?;
    let draft = Command::new(bin())
        .args(["qa", "check"])
        .arg(work)
        .arg("--json")
        .output()?;
    assert_eq!(draft.status.code(), Some(1));
    let book_report: Value = serde_json::from_slice(&draft.stdout)?;
    assert_eq!(book_report["revision"], published_digest(&book)?);
    assert!(
        book_report["report"]["findings"]
            .as_array()
            .is_some_and(|findings| findings
                .iter()
                .any(|finding| finding["code"] == "incomplete-signoff"))
    );

    let docx = work.join("draft.docx");
    revayat_ooxml::build_docx(&book, &docx, &Default::default())?;
    let font_part = b"word/fonts/Vazirmatn-Regular.ttf";
    let mut archive = fs::read(&docx)?;
    // Rename only the ZIP directory names and keep the font relationship unchanged.
    let offsets: Vec<_> = archive
        .windows(font_part.len())
        .enumerate()
        .filter_map(|(offset, bytes)| {
            (bytes == font_part
                && ((offset >= 30 && &archive[offset - 30..offset - 26] == b"PK\x03\x04")
                    || (offset >= 46 && &archive[offset - 46..offset - 42] == b"PK\x01\x02")))
                .then_some(offset)
        })
        .collect();
    assert_eq!(
        offsets.len(),
        2,
        "font part must have local and central directory entries"
    );
    let missing = work.join("missing-font.docx");
    for &offset in &offsets {
        archive[offset + b"word/fonts/".len()] = b'X';
    }
    fs::write(&missing, archive)?;
    let missing_font = Command::new(bin())
        .args(["qa", "docx"])
        .arg(&missing)
        .arg("--json")
        .output()?;
    assert_eq!(missing_font.status.code(), Some(1));
    assert!(missing_font.stdout.is_empty());
    assert!(
        String::from_utf8(missing_font.stderr)?
            .contains("missing overridden part word/fonts/Vazirmatn-Regular.ttf")
    );

    let mut archive = fs::read(&docx)?;
    let local = offsets
        .into_iter()
        .find(|&offset| offset >= 30 && &archive[offset - 30..offset - 26] == b"PK\x03\x04")
        .ok_or("missing local font entry")?;
    let extra_field = u16::from_le_bytes([archive[local - 2], archive[local - 1]]);
    archive[local + font_part.len() + usize::from(extra_field) + 16] ^= 1;
    let broken = work.join("corrupt-font.docx");
    fs::write(&broken, archive)?;
    let package = Command::new(bin())
        .args(["qa", "docx"])
        .arg(&broken)
        .arg("--json")
        .output()?;
    assert_eq!(package.status.code(), Some(1));
    let package_report: Value = serde_json::from_slice(&package.stdout)?;
    assert!(package_report["counts"].is_object());
    assert!(
        package_report["findings"]
            .as_array()
            .is_some_and(|findings| findings
                .iter()
                .any(|finding| finding["code"] == "font-embedding"))
    );

    let mut pngs = Vec::new();
    for (name, ink) in [("ink", "0 0 0 rg 12 12 20 20 re f"), ("blank", "")] {
        let pdf = work.join(format!("{name}.pdf"));
        sample_render(&pdf, ink)?;
        pngs.extend(revayat_ingest::render_pdf_pages(
            &pdf,
            &work.join(name),
            72.0,
        )?);
    }
    let comparison = Command::new(bin())
        .args(["render-qa", "--source"])
        .arg(&pngs[0])
        .arg("--target")
        .arg(&pngs[1])
        .arg("--json")
        .output()?;
    assert_eq!(comparison.status.code(), Some(1));
    let render_report: Value = serde_json::from_slice(&comparison.stdout)?;
    assert_eq!(
        render_report["findings"],
        serde_json::json!(["unexpected-blank-page"])
    );

    let guide = include_str!("../../../../skills/revayat-novel/references/findings.md");
    for active in [
        "incomplete-signoff",
        "font-embedding",
        "unexpected-blank-page",
    ] {
        assert!(
            guide.contains(active),
            "finding is missing from the guide: {active}"
        );
    }
    for retired in ["--strict", "--allow-incomplete"] {
        assert!(!guide.contains(retired), "{retired}");
    }
    Ok(())
}

#[test]
fn findings_guide_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let docx = temp.path().join("valid.docx");
    revayat_ooxml::build_docx(&qa_book(), &docx, &Default::default())?;
    let output = Command::new(bin())
        .args(["qa", "docx"])
        .arg(&docx)
        .arg("--json")
        .output()?;
    assert_eq!(doc_qa_report(output)?["findings"], serde_json::json!([]));
    Ok(())
}

#[test]
fn qa_path_names_case() -> Result<(), Box<dyn Error>> {
    for (group, action, words) in [
        ("qa", "docx", ["package", "structural"]),
        ("doc-qa", "check", ["delivery", "revision"]),
    ] {
        let help = Command::new(bin())
            .args([group, action, "--help"])
            .output()?;
        assert!(help.status.success());
        let help = String::from_utf8(help.stdout)?.to_ascii_lowercase();
        for word in words {
            assert!(help.contains(word), "{group} {action}: missing {word}");
        }
        assert!(help.contains("--work"));
    }
    Ok(())
}

#[test]
fn qa_path_names_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let book = qa_book();
    save_book(work.join("book.json"), &book)?;
    let docx = work.join("draft.docx");
    revayat_ooxml::build_docx(&book, &docx, &Default::default())?;
    for (group, action, with_work) in [
        ("qa", "docx", false),
        ("qa", "docx", true),
        ("doc-qa", "check", false),
    ] {
        let mut command = Command::new(bin());
        command.args([group, action]).arg(&docx).arg("--json");
        if with_work {
            command.arg("--work").arg(work);
        }
        doc_qa_report(command.output()?)?;
    }
    let result = Command::new(bin())
        .args(["doc-qa", "check"])
        .arg(&docx)
        .arg("--work")
        .arg(work)
        .output()?;
    assert!(!result.status.success());
    assert!(String::from_utf8(result.stderr)?.contains("Pending(InitialTranslation)"));
    Ok(())
}
