use super::*;
use revayat_pipeline::editorial::EditorialManifest;

fn translated(work: &Path, paragraphs: usize) -> TestResult {
    translated_with(work, paragraphs, "A letter arrived.", "نامه رسید.")
}

fn translated_with(work: &Path, paragraphs: usize, original: &str, target: &str) -> TestResult {
    let mut source = book();
    source.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "Letter".into(),
        blocks: (0..paragraphs)
            .map(|i| paragraph(&format!("p{i}"), vec![run(original)]))
            .collect(),
        ..Default::default()
    });
    save_book(work.join("book.json"), &source)?;
    let dir = work.join("chunks");
    let plan = chunk::build_worksheets(&source, &dir, ChunkBudget::default())?;
    for mut sheet in plan.sheets {
        for unit in &mut sheet.units {
            unit.text = target.into();
        }
        fs::write(dir.join(sheet.reply_filename()), sheet.to_markdown())?;
    }
    merge::merge_work_dir(work)?;
    Ok(())
}

fn claims(manifest: EditorialManifest) -> ReviewClaims {
    ReviewClaims {
        request: manifest.request,
        sheets: manifest
            .sheets
            .into_iter()
            .map(|sheet| sheet.request)
            .collect(),
        reviewed: manifest.units.into_iter().map(|unit| unit.id).collect(),
    }
}

fn sheet(work: &Path, stage: &str, index: usize) -> std::path::PathBuf {
    work.join(stage).join(format!("sheet-{index:04}.json"))
}

fn record(
    work: &Path,
    stage: &str,
    claims: ReviewClaims,
) -> Result<EditorialStatus, PipelineError> {
    if stage == "meaning" {
        meaning::record(work, claims, vec![])
    } else {
        fluency::record(work, claims, vec![])
    }
}

#[test]
fn issued_review_case() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    translated(work, 25)?;
    let meaning = claims(meaning::sheets(work)?);
    let fluency = claims(fluency::sheets(work, &[])?);
    for (stage, claims) in [("meaning", meaning), ("fluency", fluency)] {
        assert_eq!(
            record(work, stage, claims.clone())?,
            EditorialStatus::Accepted
        );
        let review = work.join(stage).join("review.json");
        let previous = fs::read(&review)?;
        let first = sheet(work, stage, 1);
        let second = sheet(work, stage, 2);
        let first_bytes = fs::read(&first)?;
        let second_bytes = fs::read(&second)?;
        for change in ["target", "missing", "swapped"] {
            match change {
                "target" => {
                    let mut payload: serde_json::Value = serde_json::from_slice(&second_bytes)?;
                    payload[1][0]["target"] = "changed target".into();
                    fs::write(&second, serde_json::to_vec(&payload)?)?;
                }
                "missing" => fs::remove_file(&second)?,
                _ => {
                    fs::write(&first, &second_bytes)?;
                    fs::write(&second, &first_bytes)?;
                }
            }
            let result = record(work, stage, claims.clone());
            assert!(
                matches!(result, Err(PipelineError::Stale(_))),
                "{stage} {change}: {result:?}"
            );
            assert_eq!(fs::read(&review)?, previous);
            fs::write(&first, &first_bytes)?;
            fs::write(&second, &second_bytes)?;
        }
    }
    Ok(())
}

#[test]
fn issued_review_control() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    translated(work, 25)?;
    let meaning = claims(meaning::sheets(work)?);
    let fluency = claims(fluency::sheets(work, &[])?);
    for (stage, claims) in [("meaning", meaning), ("fluency", fluency)] {
        for index in 1..=claims.sheets.len() {
            let path = sheet(work, stage, index);
            let value: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
            fs::write(&path, serde_json::to_vec(&value)?)?;
        }
        assert_eq!(record(work, stage, claims)?, EditorialStatus::Accepted);
    }
    Ok(())
}

#[test]
fn review_budget_case() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    translated_with(
        work,
        4,
        &"A letter came. ".repeat(300),
        &"نامه رسید. ".repeat(350),
    )?;
    let meaning = meaning::sheets(work)?;
    assert!(
        meaning.sheets.len() > 1,
        "long bilingual units exceeded one sheet"
    );
    let terms = ["Keep ".to_owned() + &"abcde".repeat(5000)];
    let fluency = fluency::sheets(work, &terms)?;
    assert!(
        fluency.sheets.len() > 1,
        "locked terms count on every sheet"
    );
    for (stage, manifest) in [("meaning", meaning), ("fluency", fluency)] {
        assert!(manifest.request.starts_with("editorial3:"));
        let expected: Vec<_> = manifest.units.iter().map(|unit| &unit.id).collect();
        let found: Vec<_> = manifest
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.units)
            .collect();
        assert_eq!(found, expected);
        for index in 1..=manifest.sheets.len() {
            assert!(fs::metadata(sheet(work, stage, index))?.len() <= 32 * 1024);
        }
    }
    let manifest = work.join("fluency/manifest.json");
    let previous = fs::read(&manifest)?;
    let original = fs::read(sheet(work, "fluency", 1))?;
    let result = fluency::sheets(work, &["term ".repeat(8192)]);
    assert!(matches!(result, Err(PipelineError::Budget(_))));
    assert_eq!(fs::read(&manifest)?, previous);
    assert_eq!(fs::read(sheet(work, "fluency", 1))?, original);
    Ok(())
}

#[test]
fn review_budget_control() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    translated(work, 25)?;
    let manifest = meaning::sheets(work)?;
    assert_eq!(manifest.sheets[0].units.len(), 20);
    assert_eq!(manifest, meaning::sheets(work)?);
    assert_eq!(
        meaning::record(work, claims(manifest), vec![])?,
        EditorialStatus::Accepted
    );
    Ok(())
}

fn correction() -> revayat_core::Finding {
    revayat_core::Finding::new(
        revayat_core::Severity::Warning,
        "precision",
        "p0",
        "Confirm when the letter arrived.",
    )
}

fn archives(work: &Path, stage: &str) -> Result<Vec<std::path::PathBuf>, std::io::Error> {
    let mut found = Vec::new();
    for entry in fs::read_dir(work.join(stage))? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with("review-") {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

#[test]
fn anonymous_claims_case() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    translated(work, 1)?;
    let meaning = claims(meaning::sheets(work)?);
    assert_eq!(
        meaning::record(work, meaning.clone(), vec![])?,
        EditorialStatus::Accepted
    );
    let fluency = claims(fluency::sheets(work, &[])?);
    assert_eq!(
        fluency::record(work, fluency, vec![])?,
        EditorialStatus::Accepted
    );
    let path = work.join("meaning/review.json");
    let approved = fs::read(&path)?;
    let initial_archives = archives(work, "meaning")?;
    for _ in 0..2 {
        assert_eq!(
            meaning::record(work, meaning.clone(), vec![])?,
            EditorialStatus::Accepted
        );
        assert_eq!(fs::read(&path)?, approved);
        assert_eq!(archives(work, "meaning")?, initial_archives);
        assert_eq!(fluency::status(work)?, EditorialStatus::Accepted);
    }
    let mut foreign = meaning;
    foreign.reviewed.clear();
    assert!(meaning::record(work, foreign, vec![]).is_err());
    assert_eq!(fs::read(&path)?, approved);
    Ok(())
}

#[test]
fn anonymous_claims_control() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    translated(work, 1)?;
    let meaning = claims(meaning::sheets(work)?);
    meaning::record(work, meaning.clone(), vec![])?;
    let fluency = claims(fluency::sheets(work, &[])?);
    fluency::record(work, fluency, vec![])?;
    let path = work.join("meaning/review.json");
    let approval = fs::read(&path)?;
    assert_eq!(
        meaning::record(work, meaning.clone(), vec![correction()])?,
        EditorialStatus::Accepted
    );
    assert_eq!(fluency::status(work)?, EditorialStatus::Stale);
    let archived = archives(work, "meaning")?;
    assert_eq!(archived.len(), 1);
    assert_eq!(fs::read(&archived[0])?, approval);
    assert_eq!(
        meaning::record(work, meaning, vec![])?,
        EditorialStatus::Accepted
    );
    assert_eq!(archives(work, "meaning")?.len(), 2);
    Ok(())
}

#[test]
fn review_rebind_case() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    translated(work, 1)?;
    let meaning = claims(meaning::sheets(work)?);
    let fluency = claims(fluency::sheets(work, &[])?);
    meaning::record(work, meaning.clone(), vec![])?;
    fluency::record(work, fluency.clone(), vec![])?;
    let manifest_path = work.join("fluency/manifest.json");
    let sheet_path = sheet(work, "fluency", 1);
    let review_path = work.join("fluency/review.json");
    let original_manifest = fs::read(&manifest_path)?;
    let original_sheet = fs::read(&sheet_path)?;
    let previous_review = fs::read(&review_path)?;
    meaning::record(work, meaning.clone(), vec![correction()])?;
    assert_eq!(fluency::status(work)?, EditorialStatus::Stale);
    assert!(fluency::record(work, fluency.clone(), vec![]).is_err());
    assert_eq!(fs::read(&review_path)?, previous_review);

    let replacement = fluency::sheets(work, &[])?;
    assert!(replacement.request.starts_with("editorial4:"));
    assert_ne!(replacement.request, fluency.request);
    assert_ne!(replacement.sheets[0].request, fluency.sheets[0]);
    let replacement = claims(replacement);
    let mut changed = correction();
    changed.detail = "Confirm who wrote the letter.".into();
    meaning::record(work, meaning, vec![changed])?;
    assert!(fluency::record(work, replacement, vec![]).is_err());
    assert_eq!(fs::read(&review_path)?, previous_review);
    let final_claim = claims(fluency::sheets(work, &[])?);
    assert_eq!(
        fluency::record(work, final_claim.clone(), vec![])?,
        EditorialStatus::Accepted
    );
    assert_eq!(fluency::status(work)?, EditorialStatus::Accepted);
    let bound_review = fs::read(&review_path)?;
    assert_eq!(fluency::sheets(work, &[])?.request, final_claim.request);
    assert_eq!(
        fluency::record(work, final_claim, vec![])?,
        EditorialStatus::Accepted
    );
    assert_eq!(fs::read(&review_path)?, bound_review);

    fs::write(manifest_path, original_manifest)?;
    fs::write(sheet_path, original_sheet)?;
    assert!(fluency::record(work, fluency, vec![]).is_err());
    assert_eq!(fs::read(review_path)?, bound_review);
    Ok(())
}

#[test]
fn review_rebind_control() -> TestResult {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let work = temp.path();
    translated(work, 1)?;
    let meaning = claims(meaning::sheets(work)?);
    let fluency = claims(fluency::sheets(work, &[])?);
    assert!(fluency::record(work, fluency.clone(), vec![]).is_err());
    meaning::record(work, meaning, vec![])?;
    assert_eq!(
        fluency::record(work, fluency.clone(), vec![])?,
        EditorialStatus::Accepted
    );
    let path = work.join("fluency/review.json");
    let before = fs::read(&path)?;
    assert_eq!(
        fluency::record(work, fluency, vec![])?,
        EditorialStatus::Accepted
    );
    assert_eq!(fs::read(&path)?, before);
    assert!(archives(work, "fluency")?.is_empty());
    Ok(())
}
