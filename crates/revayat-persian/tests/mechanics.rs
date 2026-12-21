use revayat_persian::{falint, famorph, isolate_persian_line, lookup, persian_lint};

#[test]
fn english_first_persian_line_is_isolated_once() {
    let text = "PDF را باز کن.\r\n";
    let isolated = isolate_persian_line(text);
    assert_eq!(isolated, "\u{200f}\u{2067}PDF را باز کن.\u{2069}\r\n");
    assert_eq!(isolate_persian_line(&isolated), isolated);
    assert_eq!(isolate_persian_line("PDF only"), "PDF only");
}

#[test]
fn publication_does_not_join_the_noun_for_wine() -> Result<(), Box<dyn std::error::Error>> {
    assert!(!famorph::is_verb_form("سفید"));
    assert_eq!(
        falint::fix_text("می سفید و **می رود**", &falint::Options::default())?,
        "می سفید و **می‌رود**"
    );
    Ok(())
}

#[test]
fn mi_prefix_case() -> Result<(), Box<dyn std::error::Error>> {
    for (source, expected, joins) in [
        ("می سفید", "می سفید", 0),
        ("می سفید و **می رود**", "می سفید و **می‌رود**", 1),
    ] {
        let (fixed, stats) = persian_lint::normalize(source, persian_lint::Digits::Keep)?;
        assert_eq!(fixed, expected);
        assert_eq!(stats.get("zwnj_mi_prefix").copied().unwrap_or(0), joins);
        assert_eq!(
            falint::fix_text(source, &falint::Options::default())?,
            fixed
        );
    }
    Ok(())
}

#[test]
fn mi_prefix_control() -> Result<(), Box<dyn std::error::Error>> {
    for (source, expected, joins) in [
        ("می رود", "می‌رود", 1),
        ("نمی رود", "نمی‌رود", 1),
        ("می‌رود و نمی‌رود", "می‌رود و نمی‌رود", 0),
    ] {
        let (fixed, stats) = persian_lint::normalize(source, persian_lint::Digits::Keep)?;
        assert_eq!(fixed, expected);
        assert_eq!(stats.get("zwnj_mi_prefix").copied().unwrap_or(0), joins);
        assert_eq!(
            falint::fix_text(source, &falint::Options::default())?,
            fixed
        );
        assert_eq!(
            persian_lint::normalize(&fixed, persian_lint::Digits::Keep)?.0,
            fixed
        );
    }
    Ok(())
}

#[test]
fn literal_mask_case() -> Result<(), Box<dyn std::error::Error>> {
    for (input, expected) in [
        (
            "\0كتاب `كتاب 12` \0 https://example.test/4",
            "\0کتاب `كتاب 12` \0 https://example.test/4",
        ),
        (
            "\0\x30\0 كتاب https://example.test/4",
            "\0\x30\0 کتاب https://example.test/4",
        ),
    ] {
        assert_eq!(
            persian_lint::normalize(input, persian_lint::Digits::Keep)?.0,
            expected
        );
        assert_eq!(
            falint::fix_text(input, &falint::Options::default())?,
            expected
        );
    }
    Ok(())
}

#[test]
fn literal_mask_control() -> Result<(), Box<dyn std::error::Error>> {
    for (input, expected) in [
        ("كتاب `كتاب 12`", "کتاب `كتاب 12`"),
        (
            "كتاب `كتاب 12` و https://example.test/4",
            "کتاب `كتاب 12` و https://example.test/4",
        ),
    ] {
        let standalone = persian_lint::normalize(input, persian_lint::Digits::Keep)?.0;
        assert_eq!(standalone, expected);
        assert_eq!(
            falint::fix_text(input, &falint::Options::default())?,
            expected
        );
        assert_eq!(
            persian_lint::normalize(&standalone, persian_lint::Digits::Keep)?.0,
            standalone
        );
    }
    Ok(())
}

#[test]
fn standalone_mechanics_preserves_protected_tokens() -> Result<(), Box<dyn std::error::Error>> {
    let (fixed, stats) =
        persian_lint::normalize("كتاب 12 `كتاب 12`", persian_lint::Digits::Persian)?;
    assert_eq!(fixed, "کتاب ۱۲ `كتاب 12`");
    assert_eq!(stats.get("digits_to_persian"), Some(&2));
    assert_eq!(
        persian_lint::normalize(&fixed, persian_lint::Digits::Persian)?.0,
        fixed
    );
    Ok(())
}

#[test]
fn lookup_matches_inflected_final_token_and_keeps_the_first_entry()
-> Result<(), Box<dyn std::error::Error>> {
    let rows =
        lookup::parse_tsv("business partner\tشریک تجاری\nbusiness partner\tشریک\nAI\tهوش مصنوعی\n");
    let hits = lookup::find_en(&rows, "BUSINESS partners, not aid")?;
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].fa, "شریک تجاری");
    Ok(())
}
