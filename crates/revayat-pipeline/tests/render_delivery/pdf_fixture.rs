use std::{error::Error, fmt::Write, fs, path::Path};

use revayat_core::{save_book, sha256_bytes, sha256_file};
use serde_json::json;

type TestResult = Result<(), Box<dyn Error>>;

pub(super) fn make_pdf(path: &Path, scanned: bool) -> TestResult {
    make_pdf_pages(path, &[scanned])
}

pub(super) fn make_pdf_pages(path: &Path, scanned: &[bool]) -> TestResult {
    let streams: Vec<_> = scanned
        .iter()
        .map(|&is_scan| {
            if is_scan {
                "q 468 0 0 648 0 0 cm /Im1 Do Q"
            } else {
                "BT /F1 16 Tf 72 550 Td (Ali carried a letter into the house.) Tj ET"
            }
        })
        .collect();
    make_pdf_streams(path, &streams)
}

pub(super) fn make_pdf_streams(path: &Path, streams: &[&str]) -> TestResult {
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    let kids = (0..streams.len())
        .map(|index| format!("{} 0 R", 5 + index * 2))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", streams.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Filter /ASCIIHexDecode /Length 7 >>\nstream\n808080>\nendstream".into(),
    ];
    for (index, content) in streams.iter().enumerate() {
        let stream = 6 + index * 2;
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 468 648] /Resources << /Font << /F1 3 0 R >> /XObject << /Im1 4 0 R >> >> /Contents {stream} 0 R >>"));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    let size = objects.len() + 1;
    for (index, object) in objects.into_iter().enumerate() {
        offsets.push(pdf.len());
        writeln!(pdf, "{} 0 obj\n{object}\nendobj", index + 1)?;
    }
    let xref = pdf.len();
    writeln!(pdf, "xref\n0 {size}\n0000000000 65535 f ")?;
    for offset in offsets {
        writeln!(pdf, "{offset:010} 00000 n ")?;
    }
    writeln!(
        pdf,
        "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )?;
    fs::write(path, pdf)?;
    Ok(())
}

pub(super) fn reviewed_pdf_work(work: &Path, scans: u32, adopt: bool) -> TestResult {
    let source = work.join(revayat_ingest::PDF_SOURCE_FILENAME);
    if scans == 1 {
        make_pdf(&source, true)?;
    } else {
        make_pdf_pages(&source, &vec![true; scans as usize])?;
    }
    let source_sha256 = sha256_file(&source)?;
    let pages: Vec<_> = (1..=scans)
        .map(|page_number| json!({"page_number": page_number, "width_px": 1, "height_px": 1, "tokens": []}))
        .collect();
    let sidecar = serde_json::to_vec(&json!({
        "schema": "revayat-novel/ocr-sidecar@1",
        "recognition": "tesseract-tsv",
        "source_sha256": source_sha256,
        "language": "eng",
        "raster_dpi": 72.0,
        "pages": pages,
    }))?;
    let pages: Vec<_> = (1..=scans)
        .map(|page_number| {
            let content = if adopt {
                json!({"role": "prose_only", "paragraphs": [format!("Approved page {page_number}.")]})
            } else {
                json!({"role": "plate"})
            };
            json!({"page_number": page_number, "content": content})
        })
        .collect();
    let review = serde_json::to_vec(&json!({
        "source_sha256": source_sha256,
        "ocr_sidecar_sha256": sha256_bytes(&sidecar),
        "pages": pages,
    }))?;
    let book = if adopt {
        let inputs = tempfile::tempdir_in(work)?;
        let sidecar_path = inputs.path().join("sidecar.json");
        let review_path = inputs.path().join("review.json");
        fs::write(&sidecar_path, sidecar)?;
        fs::write(&review_path, review)?;
        revayat_ingest::read_pdf_with_reviewed_ocr(&source, work, &sidecar_path, &review_path)?
    } else {
        fs::write(work.join("ocr_sidecar.json"), sidecar)?;
        fs::write(work.join("ocr_review.json"), review)?;
        revayat_ingest::read_pdf(&source, &work.join("assets"))?
    };
    save_book(work.join("book.json"), &book)?;
    Ok(())
}
