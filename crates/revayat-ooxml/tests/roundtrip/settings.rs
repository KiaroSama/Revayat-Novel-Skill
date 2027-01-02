use super::*;

#[test]
fn mirrored_margins_survive_docx_roundtrip_and_bind_layout_qa()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (mut book, _) = fixture(&assets)?;
    let plain = temp.path().join("plain.docx");
    let good = temp.path().join("facing.docx");
    let changed = temp.path().join("changed.docx");
    let options = BuildOptions {
        assets_dir: assets.clone(),
        ..Default::default()
    };
    let legacy = book.to_json()?;
    let legacy_digest = revayat_core::published_digest(&book)?;
    assert!(!legacy.contains("mirror_margins"));
    assert_eq!(BookDocument::from_json(&legacy)?, book);
    let explicit_false = legacy.replacen(
        r#""source_format":"#,
        r#""mirror_margins": false, "source_format":"#,
        1,
    );
    assert_ne!(explicit_false, legacy);
    let decoded = BookDocument::from_json(explicit_false)?;
    assert_eq!(decoded.to_json()?, legacy);
    assert_eq!(revayat_core::published_digest(&decoded)?, legacy_digest);

    build_docx(&book, &plain, &options)?;
    assert!(!Package::open(&plain)?.contains("word/settings.xml"));
    assert!(!read_docx(&plain, &assets)?.mirror_margins);

    book.mirror_margins = true;
    assert_ne!(revayat_core::published_digest(&book)?, legacy_digest);
    assert_eq!(BookDocument::from_json(book.to_json()?)?, book);
    build_docx(&book, &good, &options)?;
    let mut package = Package::open(&good)?;
    let rels = package.relationships("word/document.xml")?;
    let settings: Vec<_> = rels
        .values()
        .filter(|rel| rel.kind.ends_with("/settings"))
        .collect();
    assert_eq!(settings.len(), 1);
    assert_eq!(settings[0].target, "word/settings.xml");
    assert!(!settings[0].external);
    let types = package.content_types()?;
    assert_eq!(
        types.get("word/settings.xml").map(String::as_str),
        Some("application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml")
    );
    let xml = String::from_utf8(package.read("word/settings.xml")?)?;
    assert!(xml.contains("<w:mirrorMargins/>"));
    assert!(read_docx(&good, &assets)?.mirror_margins);
    assert!(check_docx(&good, Some(&book))?.summary(None).ok);
    assert!(
        check_docx(&plain, Some(&book))?
            .findings
            .iter()
            .any(|finding| finding.code == "page-geometry")
    );
    for value in ["", r#"<w:mirrorMargins w:val="off"/>"#] {
        rewrite_part(&good, &changed, "word/settings.xml", |xml| {
            xml.replace("<w:mirrorMargins/>", value)
        })?;
        assert!(!read_docx(&changed, &assets)?.mirror_margins);
        assert!(
            check_docx(&changed, Some(&book))?
                .findings
                .iter()
                .any(|finding| finding.code == "page-geometry")
        );
    }

    rewrite_part(&good, &changed, "word/settings.xml", |xml| {
        xml.replace("<w:mirrorMargins/>", "<w:mirrorMargins/><w:mirrorMargins/>")
    })?;
    assert!(read_docx(&changed, &assets).is_err());
    assert!(check_docx(&changed, Some(&book)).is_err());
    Ok(())
}
