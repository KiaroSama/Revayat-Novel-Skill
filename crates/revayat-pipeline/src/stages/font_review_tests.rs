use std::{fs, io::Write};

use revayat_core::{Block, Chapter, SourceFormat, TextRun};
use revayat_ooxml::BuildOptions;
use serde_json::json;

use super::*;

const REGULAR: &[u8] =
    include_bytes!("../../../../skills/revayat-novel/assets/fonts/vazirmatn/Vazirmatn-Regular.ttf");
const BOLD: &[u8] =
    include_bytes!("../../../../skills/revayat-novel/assets/fonts/vazirmatn/Vazirmatn-Bold.ttf");

fn font_pdf(path: &Path, name: &str, bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let widths = "500 ".repeat(95);
    let mut font = format!(
        "<< /Length {} /Length1 {} >>\nstream\n",
        bytes.len(),
        bytes.len()
    )
    .into_bytes();
    font.extend_from_slice(bytes);
    font.extend_from_slice(b"\nendstream");
    let stream = "BT /F1 16 Tf 20 50 Td (Synthetic page) Tj ET";
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 240 120] /Resources << /Font << /F1 4 0 R >> >> /Contents 7 0 R >>".to_vec(),
        format!("<< /Type /Font /Subtype /TrueType /BaseFont /{name} /FirstChar 32 /LastChar 126 /Widths [{widths}] /Encoding /WinAnsiEncoding /FontDescriptor 5 0 R >>").into_bytes(),
        format!("<< /Type /FontDescriptor /FontName /{name} /Flags 32 /FontBBox [0 -300 1000 1000] /Ascent 1000 /Descent -300 /CapHeight 700 /ItalicAngle 0 /StemV 80 /FontFile2 6 0 R >>").into_bytes(),
        font,
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()).into_bytes(),
    ];
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        writeln!(pdf, "{} 0 obj", index + 1)?;
        pdf.extend_from_slice(object);
        writeln!(pdf, "\nendobj")?;
    }
    let xref = pdf.len();
    writeln!(pdf, "xref\n0 8\n0000000000 65535 f ")?;
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ")?;
    }
    writeln!(
        pdf,
        "trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )?;
    fs::write(path, pdf)?;
    Ok(())
}

#[test]
fn font_profile_reviews_require_current_rendered_faces_and_human_glyph_checks()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let work = temp.path();
    let mut book = BookDocument::new(
        SourceFormat::Text,
        sha256_bytes(b"font specimen"),
        "Title",
        "en",
    );
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        blocks: vec![Block::Paragraph {
            page_break_before: None,
            id: "body".into(),
            runs: vec![TextRun {
                text: "Synthetic page".into(),
                ..Default::default()
            }],
            style: None,
            align: None,
            rtl: true,
        }],
        ..Default::default()
    });
    let role = json!({
        "source": {"evidence":"Synthetic role"},
        "face":"regular", "size_half_points":24, "italic":false, "alignment":"start"
    });
    let profile: FontProfile = serde_json::from_value(json!({
        "schema":"revayat-novel/font-profile@1",
        "revision": published_digest(&book)?,
        "font_pack":"Vazirmatn-33.003-OFL-1.1",
        "roles":{
            "title": &role, "chapter_opening": &role, "body": &role, "spoken": &role,
            "thought": &role, "credits": &role, "linked": &role,
        },
    }))?;
    let docx = work.join("edition.docx");
    BuildOptions::default().build_with_profile(&book, &docx, Some(&profile), |_| Ok(()))?;
    let path = work.join("edition.pdf");
    font_pdf(&path, "Vazirmatn-Bold", BOLD)?;
    let substituted = EvidenceFile::capture(&path)?;
    assert!(
        verify_font_profile_render(&book, &profile, &substituted)
            .is_err_and(|error| error.to_string().contains("substituted or missing"))
    );
    font_pdf(&path, "Vazirmatn-Regular", REGULAR)?;
    let pdf = EvidenceFile::capture(&path)?;
    assert_eq!(
        verify_font_profile_render(&book, &profile, &pdf)?,
        BTreeSet::from(["Vazirmatn-Regular".to_owned()])
    );
    let pngs = revayat_ingest::render_pdf_pages(&path, &work.join("raster"), 72.0)?;
    let evidence = RenderEvidence::capture(EvidenceFile::capture(&docx)?, pdf, &pngs, 72.0)?;
    let mut review = json!({
        "schema":"revayat-novel/font-review@1",
        "reviewer":"Synthetic review control",
        "profile_digest": profile.digest(),
        "document_sha256": evidence.document.sha256,
        "pdf_sha256": evidence.pdf.sha256,
        "reviewed_pages":[evidence.pages[0].sha256],
        "roles":["title","body"],
        "glyphs_verified":false,
        "fallback_observed":false,
    });
    let file = work.join(FONT_REVIEW_FILENAME);
    fs::write(&file, serde_json::to_vec(&review)?)?;
    assert!(check_font_review(work, &book, &profile, &evidence).is_err());
    review["glyphs_verified"] = json!(true);
    fs::write(&file, serde_json::to_vec(&review)?)?;
    check_font_review(work, &book, &profile, &evidence)?;
    review["document_sha256"] = json!(sha256_bytes(b"previous build"));
    fs::write(&file, serde_json::to_vec(&review)?)?;
    assert!(check_font_review(work, &book, &profile, &evidence).is_err());
    Ok(())
}
