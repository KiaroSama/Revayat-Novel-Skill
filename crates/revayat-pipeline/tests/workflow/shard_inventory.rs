use super::*;
use revayat_pipeline::editorial::EditorialStatus;

#[test]
fn shard_inventory_case() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let source = source();
    save_book(work.join("book.json"), &source)?;
    let plan = batch::plan_shards(&source, work, 100)?;
    assert_eq!(plan.shards.len(), 2);
    let mut dirs = Vec::new();
    for shard in plan.shards {
        let dir = work.join(shard.work_dir);
        let book = revayat_core::load_book(dir.join("book.json"))?;
        let chunks = dir.join("chunks");
        for sheet in chunk::build_worksheets(&book, &chunks, chunk::ChunkBudget::default())?.sheets
        {
            answer(&chunks, &sheet)?;
        }
        merge::merge_work_dir(&dir)?;
        dirs.push(dir);
    }
    batch::merge_shards(work, &dirs)?;
    let meaning = editorial::meaning::sheets(work)?;
    for id in ["title", "ch1", "b1", "ch2", "b2"] {
        let rows: Vec<_> = meaning.units.iter().filter(|unit| unit.id == id).collect();
        assert_eq!(rows.len(), 1, "{id}");
        let row = rows[0];
        assert_ne!(row.source.as_deref(), Some(row.target.as_str()));
        if id.starts_with('b') {
            assert!(
                row.source
                    .as_ref()
                    .is_some_and(|text| text.contains("The night was very quiet!"))
            );
        }
    }
    assert_eq!(
        editorial::meaning::record(work, claims(&meaning), vec![])?,
        EditorialStatus::Accepted
    );
    let fluency = editorial::fluency::sheets(work, &[])?;
    assert_eq!(
        editorial::fluency::record(work, claims(&fluency), vec![])?,
        EditorialStatus::Accepted
    );
    assert!(
        qa::qa_work_dir(work)?
            .report
            .findings
            .iter()
            .all(|finding| {
                !matches!(
                    finding.code.as_str(),
                    "unknown-source-coverage" | "missing-unit" | "copied-source"
                )
            })
    );
    Ok(())
}

#[test]
fn shard_inventory_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    let source = source();
    save_book(work.join("book.json"), &source)?;
    let plan = batch::plan_shards(&source, work, 100)?;
    let first = work.join(&plan.shards[0].work_dir);
    let original = fs::read(work.join("book.json"))?;
    for inputs in [vec![first.clone()], vec![first.clone(), first.clone()]] {
        assert!(batch::merge_shards(work, &inputs).is_err());
        assert!(editorial::meaning::sheets(work).is_err());
        assert_eq!(fs::read(work.join("book.json"))?, original);
    }
    Ok(())
}
