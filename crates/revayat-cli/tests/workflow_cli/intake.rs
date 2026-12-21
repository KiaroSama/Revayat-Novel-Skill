use super::*;

#[test]
fn chapter_enumeration_control() -> TestResult {
    let w = sandbox()?;
    fs::create_dir(w.path("chapters"))?;
    for (name, contents) in [
        ("b.HTM", "<h1>Second</h1><p>Next.</p>"),
        ("c.txt", "Unrelated content"),
        ("a.html", "<h1>First</h1><p>Start.</p>"),
    ] {
        fs::write(w.path("chapters").join(name), contents)?;
    }
    success(&w, &["extract", "chapters", "--out", "book"])?;
    let book: Value = serde_json::from_slice(&fs::read(w.path("book/book.json"))?)?;
    let chapters = book["chapters"].as_array().ok_or("missing chapters")?;
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0]["title"], "First");
    assert_eq!(chapters[1]["title"], "Second");
    Ok(())
}

fn mineru_fixture(w: &Workspace, indices: &[u32]) -> TestResult {
    use std::fmt::Write as _;

    let first = "BT /F1 12 Tf 14 66 Td (First source page.) Tj ET";
    let second = "BT /F1 12 Tf 14 66 Td (Second source page.) Tj ET";
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut offsets = Vec::new();
    for (index, object) in [
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 120 90] /Resources << /Font << /F1 5 0 R >> >> >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 7 0 R >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        format!("<< /Length {} >>\nstream\n{first}\nendstream", first.len()),
        format!("<< /Length {} >>\nstream\n{second}\nendstream", second.len()),
    ].into_iter().enumerate() {
        offsets.push(pdf.len());
        writeln!(pdf, "{} 0 obj\n{object}\nendobj", index + 1)?;
    }
    let xref = pdf.len();
    pdf.push_str("xref\n0 8\n0000000000 65535 f \n");
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ")?;
    }
    writeln!(
        pdf,
        "trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )?;
    fs::write(w.path("source.pdf"), pdf)?;
    let items: Vec<_> = indices.iter().map(|index| json!({"type":"text","text":format!("Source page {}.", index + 1),"page_idx":index})).collect();
    w.write("mineru.json", &items)?;
    w.write(
        "map.json",
        &json!({
            "schema": "revayat-novel/mineru-page-map@1",
            "source_sha256": revayat_core::sha256_file(w.path("source.pdf"))?,
            "mineru_sha256": revayat_core::sha256_file(w.path("mineru.json"))?,
            "pages": [{"page_idx": 0, "page_number": 1}, {"page_idx": 1, "page_number": 2}],
        }),
    )?;
    Ok(())
}

#[test]
fn mineru_source_case() -> TestResult {
    let w = sandbox()?;
    mineru_fixture(&w, &[0, 1])?;
    let report: Value = w.ok(&[
        "ocr-sidecar",
        "source.pdf",
        "--mineru",
        "mineru.json",
        "--mineru-page-map",
        "map.json",
        "--out",
        "verified",
    ])?;
    assert_eq!(report["reviewable"], true);
    assert_eq!(
        fs::read(w.path("verified/source.pdf"))?,
        fs::read(w.path("source.pdf"))?
    );
    assert_eq!(
        fs::read(w.path("verified/mineru-source.json"))?,
        fs::read(w.path("mineru.json"))?
    );
    let plan: PagePlan = w.ok(&["pages", "build", "verified"])?;
    let pages: Vec<_> = plan
        .jobs
        .iter()
        .map(|job| job.source_pdf.as_ref().map(|source| source.page_number))
        .collect();
    assert_eq!(pages, [Some(1), Some(2)]);
    Ok(())
}

#[test]
fn mineru_source_control() -> TestResult {
    let w = sandbox()?;
    mineru_fixture(&w, &[0, 1])?;
    fs::write(w.path("placeholder.txt"), b"Placeholder")?;
    let report: Value = w.ok(&[
        "ocr-sidecar",
        "placeholder.txt",
        "--mineru",
        "mineru.json",
        "--out",
        "exploratory",
    ])?;
    assert_eq!(report["reviewable"], false);
    assert!(!w.path("exploratory/book.json").exists());
    assert!(w.path("exploratory/mineru-intermediate.json").is_file());
    w.refuses(
        &[
            "ocr-sidecar",
            "placeholder.txt",
            "--mineru",
            "mineru.json",
            "--mineru-page-map",
            "map.json",
            "--out",
            "foreign",
        ],
        "source-hash-mismatch",
    )?;
    assert!(!w.path("foreign/book.json").exists());
    for (indices, dir) in [(&[0][..], "incomplete"), (&[1, 0][..], "reordered")] {
        mineru_fixture(&w, indices)?;
        w.refuses(
            &[
                "ocr-sidecar",
                "source.pdf",
                "--mineru",
                "mineru.json",
                "--mineru-page-map",
                "map.json",
                "--out",
                dir,
            ],
            "MinerU page order or coverage differs",
        )?;
        assert!(!w.path(dir).join("book.json").exists());
    }
    Ok(())
}

const MAX_PLAIN_FIXTURE: usize = 16 * 1024 * 1024;

#[test]
fn text_input_limit_case() -> TestResult {
    let w = sandbox()?;
    let mut oversized = vec![b' '; MAX_PLAIN_FIXTURE + 1];
    oversized[0] = b'A';
    fs::write(w.path("large.txt"), oversized)?;
    fs::write(w.path("invalid.txt"), [0xff])?;
    for (input, expected, output) in [
        ("large.txt", "file size", "too-large"),
        ("invalid.txt", "UTF-8", "bad"),
        ("missing.txt", "UTF-8", "missing"),
    ] {
        w.refuses(&["extract", input, "--out", output], expected)?;
        assert!(!w.path(output).join("book.json").exists());
    }
    Ok(())
}

#[test]
fn text_input_limit_control() -> TestResult {
    let w = sandbox()?;
    let phrase = b"First.\r\n\r\nSecond.";
    for (name, size, out) in [
        ("ordinary.txt", phrase.len(), "ordinary"),
        ("boundary.md", MAX_PLAIN_FIXTURE, "boundary"),
    ] {
        let mut bytes = vec![b' '; size];
        bytes[..phrase.len()].copy_from_slice(phrase);
        fs::write(w.path(name), &bytes)?;
        success(&w, &["extract", name, "--out", out])?;
        let book = load_book(w.path(out).join("book.json"))?;
        assert_eq!(book.source_sha256, revayat_core::sha256_bytes(&bytes));
        let texts: Vec<_> = book.chapters[0]
            .blocks
            .iter()
            .flat_map(Block::runs)
            .map(|run| run.text.as_str())
            .collect();
        assert_eq!(texts, ["First.", "Second."]);
    }
    Ok(())
}

#[test]
fn local_link_survives_word_build() -> TestResult {
    let w = sandbox()?;
    fs::create_dir(w.path("chapters"))?;
    fs::write(
        w.path("chapters/01.html"),
        "<article><h1>First</h1><p><a href='02.html#dest'>Next chapter</a></p></article>",
    )?;
    fs::write(
        w.path("chapters/02.html"),
        "<article><h1 id='dest'>Destination chapter</h1><p>Second paragraph.</p></article>",
    )?;
    success(&w, &["extract", "chapters", "--out", "work"])?;
    success(&w, &["build", "work", "--out", "linked.docx"])?;
    let rendered = revayat_ooxml::read_docx(&w.path("linked.docx"), &w.path("roundtrip-assets"))?;
    let blocks: Vec<_> = rendered
        .chapters
        .iter()
        .flat_map(|chapter| &chapter.blocks)
        .collect();
    let destination = blocks
        .iter()
        .find(|block| {
            block
                .runs()
                .iter()
                .any(|run| run.text == "Destination chapter")
        })
        .ok_or("missing linked chapter")?;
    let next = blocks
        .iter()
        .flat_map(|block| block.runs())
        .find(|run| run.text == "Next chapter")
        .ok_or("missing link label")?;
    assert_eq!(
        next.hyperlink.as_deref(),
        Some(format!("#{}", destination.id()).as_str())
    );
    Ok(())
}
