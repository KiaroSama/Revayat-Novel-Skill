use super::*;

#[test]
fn language_guide_case() -> Result<(), Box<dyn Error>> {
    let help = Command::new(bin())
        .args(["persian-lint", "--help"])
        .output()?;
    assert!(help.status.success());
    let standalone = String::from_utf8(help.stdout)?;
    for option in ["--check", "--style", "--digits", "persian", "latin", "keep"] {
        assert!(standalone.contains(option), "{option}");
    }
    let help = Command::new(bin())
        .args(["falint", "fix", "--help"])
        .output()?;
    assert!(help.status.success());
    assert!(String::from_utf8(help.stdout)?.contains("--keep-digits"));
    let book_guide =
        include_str!("../../../../skills/revayat-novel/references/persian-typography.md");
    let standalone_guide =
        include_str!("../../../../skills/persian/references/typography-and-rtl.md");
    for reference in [
        book_guide,
        standalone_guide,
        include_str!("../../../../skills/persian/SKILL.md"),
    ] {
        for unsupported in ["--quotes", "--ellipsis", "--keep-arabic", "--strict"] {
            assert!(
                !reference.contains(unsupported),
                "unsupported flag {unsupported}"
            );
        }
    }
    assert!(book_guide.contains("--keep-digits") && standalone_guide.contains("--digits"));
    Ok(())
}

#[test]
fn language_guide_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let prose = temp.path().join("prose.txt");
    let quote = temp.path().join("quoted-source.txt");
    let original = "این متن می‌باشد.";
    let excerpt = "الكتاب العربي";
    fs::write(&prose, original)?;
    fs::write(&quote, excerpt)?;
    for (extra, exit, expected) in [(&[][..], 0, true), (&["--style"][..], 1, false)] {
        let out = Command::new(bin())
            .args(["persian-lint", "--check", "--json"])
            .args(extra)
            .arg(&prose)
            .output()?;
        assert_eq!(out.status.code(), Some(exit));
        let json: Value = serde_json::from_slice(&out.stdout)?;
        assert_eq!(json["ok"], expected);
        assert_eq!(json["changes"], serde_json::json!([]));
        assert_eq!(fs::read_to_string(&prose)?, original);
        assert_eq!(fs::read_to_string(&quote)?, excerpt);
    }
    Ok(())
}
