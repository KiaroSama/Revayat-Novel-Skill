use super::*;

const STRETCH: &str = "<a:stretch>";
const TRANSFORM: &str = "<a:xfrm>";

#[test]
fn word_crops_case() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (book, _) = fixture(&assets)?;
    let good = temp.path().join("good.docx");
    let bad = temp.path().join("bad.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    for (from, to, detail) in [
        (STRETCH, r#"<a:srcRect l="15000"/><a:stretch>"#, "crop"),
        (TRANSFORM, r#"<a:xfrm rot="5400000">"#, "transform"),
        (TRANSFORM, r#"<a:xfrm flipH="true">"#, "transform"),
        (
            STRETCH,
            r#"<a:blip r:embed="unused"/><a:stretch>"#,
            "multiple",
        ),
    ] {
        rewrite_part(&good, &bad, "word/document.xml", |xml| {
            assert!(xml.contains(from), "missing {detail} fixture");
            xml.replace(from, to)
        })?;
        let target = temp.path().join("output");
        let result = read_docx(&bad, &target);
        assert!(
            matches!(result, Err(revayat_ooxml::OoxmlError::Unsupported(ref message)) if message.contains(detail)),
            "expected unsupported {detail}"
        );
        assert!(
            !target.exists(),
            "published assets for unsupported {detail}"
        );
    }
    Ok(())
}

#[test]
fn word_crops_control() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let assets = temp.path().join("assets");
    let (book, bytes) = fixture(&assets)?;
    let good = temp.path().join("good.docx");
    let identity = temp.path().join("identity.docx");
    build_docx(
        &book,
        &good,
        &BuildOptions {
            assets_dir: assets,
            ..Default::default()
        },
    )?;
    rewrite_part(&good, &identity, "word/document.xml", |xml| {
        xml.replace(
            STRETCH,
            r#"<a:srcRect l="0" t="0" r="0" b="0"/><a:stretch>"#,
        )
        .replace(TRANSFORM, r#"<a:xfrm rot="0" flipH="false" flipV="0">"#)
    })?;
    for (source, output) in [(&good, "original"), (&identity, "identity")] {
        let target = temp.path().join(output);
        let copy = read_docx(source, &target)?;
        assert_eq!(copy.assets.len(), 1);
        assert_eq!(fs::read(target.join(&copy.assets[0].rel_path))?, bytes);
    }
    Ok(())
}
