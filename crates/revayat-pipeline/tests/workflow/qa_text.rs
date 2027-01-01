use super::*;

fn paragraph(id: &str, contents: &str, verbatim: bool) -> Block {
    Block::Paragraph {
        page_break_before: None,
        id: id.into(),
        style: None,
        align: None,
        rtl: true,
        runs: vec![TextRun {
            text: contents.into(),
            verbatim,
            ..Default::default()
        }],
    }
}

fn review_pair(
    language: &str,
    before: &str,
    after: &str,
    verbatim: bool,
) -> Result<qa::QaReport, Box<dyn Error>> {
    let work = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let mut book = source();
    book.language = language.into();
    book.title = "روایت".into();
    book.chapters.truncate(1);
    book.chapters[0].title = "بخش نخست".into();
    book.chapters[0].blocks = vec![paragraph("b1", before, verbatim)];
    let issued = chunk::build_worksheets(
        &book,
        &work.path().join("chunks"),
        chunk::ChunkBudget::default(),
    )?;
    assert_eq!(
        issued
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.units)
            .any(|unit| unit.id == "b1"),
        !verbatim
    );
    book.chapters[0].blocks[0] = paragraph("b1", after, verbatim);
    let path = work.path().join("book.json");
    save_book(&path, &book)?;
    let before_qa = fs::read(&path)?;
    let report = qa::qa_work_dir(work.path())?;
    assert_eq!(fs::read(path)?, before_qa);
    Ok(report)
}

#[test]
fn qa_nonprose_case() -> Result<(), Box<dyn Error>> {
    for (before, after, verbatim) in [
        ("10 9 8 7", "10 9 8 7", false),
        ("10 9 8 7", "۱۰ ۹ ۸ ۷", false),
        ("ISBN 978-1-2", "ISBN 978-1-2", false),
        (
            "https://example.test/edition",
            "https://example.test/edition",
            false,
        ),
        ("let n = 1", "let n = 1", true),
    ] {
        let qa = review_pair("en", before, after, verbatim)?;
        assert!(
            !qa.report
                .findings
                .iter()
                .any(|f| f.unit == "b1" && f.severity == revayat_core::Severity::Error),
            "{before:?}: {:?}",
            qa.report.findings
        );
    }
    for (before, after) in [
        (
            "https://example.test/edition",
            "https://example.test/changed",
        ),
        ("10 9 8 7", "۱۰ ۹ ۸ ۶"),
    ] {
        let qa = review_pair("en", before, after, false)?;
        assert!(
            qa.report
                .findings
                .iter()
                .any(|f| f.unit == "b1" && f.code == "nonprose-changed"),
            "{before:?}: {:?}",
            qa.report.findings
        );
    }
    let mut book = source();
    book.title = "https://example.test/نسخه".into();
    book.chapters[0].title = "98 97".into();
    book.chapters[0].blocks = vec![paragraph("b1", "https://example.test/منبع", false)];
    book.chapters.truncate(1);
    assert!(
        qa::qa_check(&book)
            .report
            .findings
            .iter()
            .any(|f| f.code == "untranslated-book")
    );
    assert!(
        !revayat_persian::falint::lint_book(&book)?
            .findings
            .iter()
            .any(|finding| { finding.unit == "b1" && finding.issue.code == "untranslated" })
    );
    let mixed = review_pair(
        "en",
        "Read https://example.test/نسخه",
        "Read https://example.test/نسخه",
        false,
    )?;
    assert!(
        mixed
            .report
            .findings
            .iter()
            .any(|finding| finding.unit == "b1" && finding.code == "copied-source")
    );
    Ok(())
}

#[test]
fn qa_nonprose_control() -> Result<(), Box<dyn Error>> {
    for contents in [
        "Read https://example.test/edition now",
        "This foreign sentence must be translated",
        "https://example..test/",
    ] {
        let qa = review_pair("en", contents, contents, false)?;
        assert!(
            qa.report
                .findings
                .iter()
                .any(|f| f.unit == "b1" && f.code == "copied-source"),
            "{contents:?}: {:?}",
            qa.report.findings
        );
    }
    let qa = review_pair("en", "Read this edition", "این ویرایش را بخوانید.", false)?;
    assert!(
        !qa.report
            .findings
            .iter()
            .any(|f| f.unit == "b1" && f.code == "copied-source")
    );
    Ok(())
}

#[test]
fn qa_source_copy_case() -> Result<(), Box<dyn Error>> {
    for (language, source, target) in [
        ("ar", "ذهب الطفل إلى الباب.", "ذهب الطفل إلى الباب."),
        ("ur-PK", "بچہ دروازے تک گیا۔", "بچہ دروازے تک گیا۔"),
        ("ar", "«ذهب الطفل إلى الباب.»", "«ذهب  الطفل إلى الباب.»"),
    ] {
        let qa = review_pair(language, source, target, false)?;
        assert!(
            qa.report.findings.iter().any(|f| {
                f.unit == "b1"
                    && f.code == "copied-source"
                    && f.severity == revayat_core::Severity::Error
            }),
            "{language}: {:?}",
            qa.report.findings
        );
    }
    let qa = review_pair("und", "ذهب الطفل إلى الباب.", "ذهب الطفل إلى الباب.", false)?;
    assert!(
        qa.report
            .findings
            .iter()
            .any(|f| f.unit == "b1" && f.code == "copied-source-language-undecided")
    );
    Ok(())
}

#[test]
fn qa_source_copy_control() -> Result<(), Box<dyn Error>> {
    for (language, source, target, verbatim) in [
        ("ar", "ذهب الطفل إلى الباب.", "کودک تا در رفت.", false),
        ("fa-IR", "کودک تا در رفت.", "کودک تا در رفت.", false),
        ("ar", "مریم", "مریم", false),
        ("ar", "مريم حسن", "مريم حسن", true),
        (
            "ar",
            "«ذهب الطفل إلى الباب.»",
            "«ذهب الطفل إلى الباب.»",
            true,
        ),
    ] {
        let qa = review_pair(language, source, target, verbatim)?;
        assert!(
            !qa.report
                .findings
                .iter()
                .any(|f| f.unit == "b1" && f.severity == revayat_core::Severity::Error),
            "{language}: {:?}",
            qa.report.findings
        );
    }
    Ok(())
}
