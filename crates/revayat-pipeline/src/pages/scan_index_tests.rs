use std::cell::Cell;

use super::{pdf_fixture::reviewed_pdf_work, *};

thread_local! {
    static PACKAGE_LOADS: Cell<usize> = const { Cell::new(0) };
}

pub(crate) fn record_package_load() {
    PACKAGE_LOADS.with(|loads| loads.set(loads.get() + 1));
}

#[test]
fn scan_index_reads_and_hashes_once_per_plan() -> Result<(), Box<dyn std::error::Error>> {
    let mut counts = Vec::new();
    for (scans, adopted) in [(1, false), (3, false), (3, true)] {
        let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
        reviewed_pdf_work(temp.path(), scans, adopted)?;
        PACKAGE_LOADS.set(0);
        let plan = build(temp.path(), ChunkBudget::default())?;
        counts.push(PACKAGE_LOADS.get());
        PACKAGE_LOADS.set(0);
        assert_eq!(build(temp.path(), ChunkBudget::default())?, plan);
        assert_eq!(PACKAGE_LOADS.get(), 1);

        let book = revayat_core::load_book(temp.path().join("book.json"))?;
        let subsets = page_books(&book)?;
        let scan = ScanReview::default();
        PACKAGE_LOADS.set(0);
        for job in &plan.jobs {
            require_scanned_review(temp.path(), job, &subsets[&job.page], &scan)?;
        }
        assert_eq!(PACKAGE_LOADS.get(), 1);

        let sidecar = temp.path().join("ocr_sidecar.json");
        let mut bytes = std::fs::read(&sidecar)?;
        bytes.push(b'\n');
        std::fs::write(sidecar, bytes)?;
        PACKAGE_LOADS.set(0);
        let changed = ScanReview::default();
        for job in &plan.jobs {
            assert!(
                require_scanned_review(temp.path(), job, &subsets[&job.page], &changed).is_err()
            );
        }
        assert_eq!(PACKAGE_LOADS.get(), 1);
    }
    assert_eq!(counts, [1, 1, 1]);
    Ok(())
}
