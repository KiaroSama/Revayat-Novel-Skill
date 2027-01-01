use std::{fs::File, io::Write};

use revayat_core::{Chapter, SourceFormat};
use zip::{ZipWriter, write::SimpleFileOptions};

use super::*;
use crate::{BuildOptions, Package, check_docx_with_profile};

#[test]
fn font_profile_qa_rejects_an_emitted_face_or_alignment_change()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let mut book = BookDocument::new(
        SourceFormat::Text,
        sha256_bytes(b"typography"),
        "Title",
        "en",
    );
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        blocks: vec![Block::Heading {
            page_break_before: None,
            id: "opening".into(),
            level: 1,
            runs: vec![TextRun {
                text: "Opening".into(),
                ..Default::default()
            }],
        }],
        ..Default::default()
    });
    let mut profile = FontProfile {
        schema: SCHEMA.into(),
        revision: published_digest(&book)?,
        font_pack: FONT_PACK.into(),
        roles: FontRole::ALL
            .into_iter()
            .map(|key| {
                (
                    key,
                    Role {
                        source: SourceRole {
                            evidence: "Synthetic role".into(),
                            family: None,
                            size_half_points: None,
                            weight: None,
                            italic: None,
                            alignment: None,
                        },
                        face: Face::Regular,
                        size_half_points: 24,
                        italic: false,
                        alignment: Alignment::Start,
                    },
                )
            })
            .collect(),
        blocks: BTreeMap::new(),
    };
    let opening = profile
        .roles
        .get_mut(&FontRole::ChapterOpening)
        .ok_or("missing opening role")?;
    opening.face = Face::Medium;
    opening.alignment = Alignment::Center;
    let good = temp.path().join("good.docx");
    let bad = temp.path().join("bad.docx");
    BuildOptions::default().build_with_profile(&book, &good, Some(&profile), |_| Ok(()))?;
    let report = check_docx_with_profile(&good, Some(&book), Some(&profile))?;
    assert!(report.summary(None).ok, "{report:?}");
    let mut source = Package::open(&good)?;
    let xml = source.xml("word/document.xml")?;
    let names: Vec<_> = source.names().map(str::to_owned).collect();
    for (from, to) in [
        ("Vazirmatn Medium", "Vazirmatn Light"),
        (r#"<w:jc w:val="center"/>"#, r#"<w:jc w:val="start"/>"#),
    ] {
        assert!(xml.contains(from));
        let mutated = xml.replace(from, to);
        let mut zip = ZipWriter::new(File::create(&bad)?);
        for name in &names {
            zip.start_file(name, SimpleFileOptions::default())?;
            if name == "word/document.xml" {
                zip.write_all(mutated.as_bytes())?;
            } else {
                zip.write_all(&source.read(name)?)?;
            }
        }
        zip.finish()?;
        let report = check_docx_with_profile(&bad, Some(&book), Some(&profile))?;
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code == "font-profile-role"),
            "{report:?}"
        );
    }
    Ok(())
}
