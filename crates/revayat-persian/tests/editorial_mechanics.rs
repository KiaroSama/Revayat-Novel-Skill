use revayat_persian::{falint, lookup, persian_lint};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn normalization_protects_technical_literals_while_fixing_persian_typography() -> TestResult {
    let source = concat!(
        "1. كتاب 12% داشت, و گفت: \" خوب \"; سپس رفت?  \n",
        "او گفت... و نمی دانست!بعد كتاب ها را دید.\n",
        "خانه ام بزرگ ترین خانه بود؛ سه ای هم جدا ماند.\n",
        "  ـ  كـتاب ٤ و 1,000 و T-800.\n",
        "`كتاب ٣` https://example.test/كتاب a+1@example.test v2.3.4\n",
        "    code('كتاب ٣')\n````\nكتاب ٣\n````"
    );
    let (fixed, stats) = persian_lint::normalize(source, persian_lint::Digits::Persian)?;
    for expected in [
        "1. کتاب ۱۲٪ داشت،",
        "«خوب»؛",
        "رفت؟\n",
        "گفت… و نمی‌دانست! بعد کتاب‌ها",
        "خانه‌ام بزرگ‌ترین خانه بود؛ سه ای",
        "– کتاب ۴ و ۱,۰۰۰ و T-800",
        "`كتاب ٣` https://example.test/كتاب a+1@example.test v2.3.4",
        "    code('كتاب ٣')",
    ] {
        assert!(
            fixed.contains(expected),
            "missing {expected:?} in {fixed:?}"
        );
    }
    assert_eq!(stats.get("kashida_removed"), Some(&1));
    assert!(
        persian_lint::normalize(&fixed, persian_lint::Digits::Persian)?
            .1
            .is_empty()
    );
    let changes = persian_lint::line_changes(source, &fixed);
    assert_eq!(
        changes.iter().map(|line| line.line).collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    assert_eq!(
        changes[0].before,
        source.lines().next().ok_or("missing source line")?
    );
    Ok(())
}

#[test]
fn digit_modes_are_distinct_and_do_not_modify_versions() -> TestResult {
    let source = "مجموع ۱۲ و ٣ و 4 کنار v1.2.3";
    let (latin, stats) = persian_lint::normalize(source, persian_lint::Digits::Latin)?;
    assert_eq!(latin, "مجموع 12 و 3 و 4 کنار v1.2.3");
    assert_eq!(stats.get("digits_to_latin"), Some(&3));
    assert_eq!(
        persian_lint::normalize(source, persian_lint::Digits::Keep)?.0,
        source
    );
    let (persian, stats) = persian_lint::normalize(source, persian_lint::Digits::Persian)?;
    assert_eq!(persian, "مجموع ۱۲ و ۳ و ۴ کنار v1.2.3");
    assert_eq!(stats.get("digits_to_persian"), Some(&2));
    Ok(())
}

#[test]
fn style_suggestions_distinguish_probable_edits_from_protected_content() -> TestResult {
    let text = concat!(
        "او میرفت و میمون دید. لباس تر بود—لازم به ذکر است که دارای جیب است.\n",
        "`میرفت و لباس تر بود—لازم به ذکر است`"
    );
    let mechanics = persian_lint::suggestions(text, false)?;
    for kind in ["maybe_glued_mi", "maybe_comparative_tar", "em_dash"] {
        assert_eq!(mechanics.iter().filter(|item| item.kind == kind).count(), 1);
    }
    assert_eq!(mechanics.len(), 3);
    let with_style = persian_lint::suggestions(text, true)?;
    assert_eq!(
        with_style
            .iter()
            .filter(|item| item.kind == "style")
            .count(),
        2
    );
    assert!(
        with_style
            .iter()
            .any(|item| item.kind == "maybe_glued_mi" && item.context.contains("میرفت"))
    );
    assert!(
        !with_style
            .iter()
            .any(|item| item.kind == "maybe_glued_mi" && item.context.contains("میمون"))
    );
    assert!(persian_lint::suggestions("`میرفت و لباس تر بود—لازم به ذکر است`", true)?.is_empty());
    Ok(())
}

#[test]
fn publication_fixes_across_inline_styles_without_editing_technical_literals() -> TestResult {
    let source = "  \"**كتاب**\"، می سفید **نمی رود** و بزرگ ترين 14... `كتاب 14` [[fn:fn0001]]  ";
    let fixed = falint::fix_text(source, &falint::Options::default())?;
    assert_eq!(
        fixed,
        "  «**کتاب**»، می سفید **نمی‌رود** و بزرگ‌ترین ۱۴… `كتاب 14` [[fn:fn0001]]  "
    );
    assert_eq!(
        falint::fix_text(&fixed, &falint::Options::default())?,
        fixed
    );
    let controls = falint::Options {
        quotes: false,
        persian_digits: false,
        punctuation: false,
        ellipsis: false,
        zwnj: false,
    };
    assert_eq!(
        falint::fix_text("\"كتاب 12...\" و نمی رود?", &controls)?,
        "\"کتاب 12...\" و نمی رود?"
    );
    let lint = falint::lint_text("«كتاب؟؟ و می سفید و چوب تری و آب تر و PDFپرونده")?;
    for expected in [
        "arabic-forms",
        "guillemets",
        "double-punctuation",
        "zwnj-prefix-undecided",
        "zwnj-comparative-undecided",
        "zwnj-comparative",
        "script-collision",
    ] {
        assert!(
            lint.iter().any(|item| item.code == expected),
            "missing {expected}"
        );
    }
    Ok(())
}

#[test]
fn digit_punctuation_case() -> TestResult {
    for (input, converted, kept) in [
        ("شماره 12?", "شماره ۱۲؟", "شماره 12?"),
        ("شماره ۱۲ ?", "شماره ۱۲؟", "شماره ۱۲؟"),
        ("شماره 42;", "شماره ۴۲؛", "شماره 42;"),
    ] {
        for (persian_digits, expected) in [(true, converted), (false, kept)] {
            let options = falint::Options {
                persian_digits,
                ..Default::default()
            };
            let once = falint::fix_text(input, &options)?;
            assert_eq!(falint::fix_text(&once, &options)?, once, "{input}");
            assert_eq!(once, expected);
        }
    }
    Ok(())
}

#[test]
fn digit_punctuation_control() -> TestResult {
    for input in [
        "نشانی https://example.test/12?key=1",
        "نسخه v1.2.3?",
        "مقدار `كتاب 12?`",
    ] {
        for persian_digits in [true, false] {
            let options = falint::Options {
                persian_digits,
                ..Default::default()
            };
            let once = falint::fix_text(input, &options)?;
            assert_eq!(once, input);
            assert_eq!(falint::fix_text(&once, &options)?, once);
        }
    }
    Ok(())
}

#[test]
fn persian_lookup_matches_first_glossary_form_and_deduplicates_by_english() -> TestResult {
    let entries = lookup::parse_tsv(concat!(
        "\t # comment\r\n",
        "term\tگزینه اصلی / گزینه دوم\tsource note\n",
        "term\tگزینه اصلی\tduplicate note\n",
        "only English\n",
        "\tبی‌کلید\n",
        "other\tگزینه جانبی"
    ));
    assert_eq!(entries.len(), 3);
    assert!(lookup::find_fa(&entries, "گزینه دوم").is_empty());
    assert_eq!(
        lookup::find_fa(&entries, "گزینه اصلی")[0].note,
        "source note"
    );
    assert_eq!(lookup::find_fa(&entries, "گزینه اصلی").len(), 1);
    let present = lookup::brief("هوش مصنوعی", lookup::Direction::PersianToEnglish)?;
    assert!(
        present
            .glossary
            .iter()
            .any(|entry| entry.en.contains("AI") || entry.en.contains("artificial intelligence"))
    );
    let absent = lookup::brief("xyqzxqzzq", lookup::Direction::EnglishToPersian)?;
    assert!(absent.idioms.is_empty() && absent.glossary.is_empty());
    Ok(())
}
