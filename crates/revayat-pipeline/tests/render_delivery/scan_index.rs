use revayat_core::{load_book, sha256_bytes, sha256_file};

use super::{pdf_fixture::reviewed_pdf_work, *};

#[test]
fn scan_index_case() -> TestResult {
    for adopt in [false, true] {
        let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = temp.path();
        reviewed_pdf_work(work, 3, adopt)?;
        let review_path = work.join("ocr_review.json");
        let original_review = fs::read(&review_path)?;
        let mut invalid: serde_json::Value = serde_json::from_slice(&original_review)?;
        let duplicate = invalid["pages"][2].clone();
        invalid["pages"]
            .as_array_mut()
            .ok_or("pages missing")?
            .push(duplicate);
        let invalid = serde_json::to_vec(&invalid)?;
        fs::write(&review_path, &invalid)?;
        let manifest = work.join("pages/manifest.json");
        let original_book = fs::read(work.join("book.json"))?;
        if adopt {
            let book = load_book(work.join("book.json"))?;
            let receipt = work.join(revayat_ingest::OCR_ADOPTION_FILENAME);
            let original_receipt = fs::read(&receipt)?;
            let mut bound: serde_json::Value = serde_json::from_slice(&original_receipt)?;
            bound["review_sha256"] = sha256_bytes(&invalid).into();
            fs::write(&receipt, serde_json::to_vec(&bound)?)?;
            assert!(
                revayat_ingest::verify_reviewed_ocr_page(work, &book.source_sha256, 1, true)
                    .is_err()
            );
            fs::write(&receipt, original_receipt)?;
        }
        let budget = ChunkBudget::default();
        assert!(pages::build(work, budget).is_err());
        assert!(!manifest.exists());
        fs::write(&review_path, original_review)?;
        pages::build(work, budget)?;
        let original_manifest = fs::read(&manifest)?;
        let sidecar = work.join("ocr_sidecar.json");
        let mut changed = fs::read(&sidecar)?;
        changed.push(b'\n');
        fs::write(&sidecar, changed)?;
        assert!(pages::build(work, budget).is_err());
        assert_eq!(fs::read(&manifest)?, original_manifest);
        assert_eq!(fs::read(work.join("book.json"))?, original_book);
    }
    Ok(())
}

#[test]
fn scan_index_control() -> TestResult {
    for (scans, adopt) in [(1, false), (3, false), (3, true)] {
        let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        let work = temp.path();
        reviewed_pdf_work(work, scans, adopt)?;
        let book = load_book(work.join("book.json"))?;
        let budget = ChunkBudget::default();
        let plan = pages::build(work, budget)?;
        assert_eq!(plan.jobs.len(), scans as usize);
        let manifest = work.join("pages/manifest.json");
        let bytes = fs::read(&manifest)?;
        let mut expected = plan.clone();
        let review_sha256 = sha256_file(work.join("ocr_review.json"))?;
        for job in &mut expected.jobs {
            job.ocr_review_sha256 = Some(revayat_ingest::verify_reviewed_ocr_page(
                work,
                &book.source_sha256,
                job.page,
                adopt,
            )?);
            assert_eq!(
                job.ocr_review_sha256.as_deref(),
                Some(review_sha256.as_str())
            );
        }
        let mut expected_bytes = serde_json::to_vec_pretty(&expected)?;
        expected_bytes.push(b'\n');
        assert_eq!(bytes, expected_bytes);
        assert_eq!(pages::build(work, budget)?, expected);
        assert_eq!(fs::read(&manifest)?, bytes);
    }
    Ok(())
}
