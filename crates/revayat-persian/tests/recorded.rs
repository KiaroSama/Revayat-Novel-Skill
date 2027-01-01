use revayat_core::{Block, BookDocument, Chapter, SourceFormat, TextRun};
use revayat_persian::{falint, famorph, glossary};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io};

const MORPH: &str = include_str!("fixtures/famorph.jsonl");
const TYPOGRAPHY: &str = include_str!("fixtures/falint.jsonl");
const GLOSSARY: &str = include_str!("fixtures/glossary.jsonl");

fn rows(source: &str) -> impl Iterator<Item = Result<Value, serde_json::Error>> {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(serde_json::from_str)
}

fn string(value: &Value) -> Result<&str, io::Error> {
    value.as_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("expected string, got {value}"),
        )
    })
}

#[test]
fn morphology_matches_all_468_recorded_cases() -> Result<(), Box<dyn std::error::Error>> {
    let mut checked = BTreeMap::new();
    for row in rows(MORPH) {
        let row = row?;
        let word = string(&row["args"][0])?;
        let operation = string(&row["fn"])?;
        let actual = match operation {
            "is_verb_form" => famorph::is_verb_form(word),
            "takes_comparative" => {
                famorph::takes_comparative(word, row["args"][1].as_str().unwrap_or("تری"))
            }
            other => {
                return Err(
                    io::Error::other(format!("unrecognized morphology case: {other}")).into(),
                );
            }
        };
        assert_eq!(json!(actual), row["ok"], "{row}");
        *checked.entry(operation.to_owned()).or_insert(0) += 1;
    }
    assert_eq!(
        checked,
        [
            ("is_verb_form".into(), 223),
            ("takes_comparative".into(), 245)
        ]
        .into()
    );
    Ok(())
}

fn check_text_coverage(executed: &BTreeMap<String, usize>) -> Result<(), io::Error> {
    let expected = BTreeMap::from([
        ("blank_protected".into(), 223),
        ("fix_text".into(), 115),
        ("lint_text".into(), 223),
        ("mask_literals".into(), 223),
        ("mentioned_in_prose".into(), 256),
        ("prose_of".into(), 223),
        ("standalone_spans".into(), 257),
    ]);
    if *executed != expected {
        return Err(io::Error::other(format!(
            "recorded operations differ: expected {expected:?}, executed {executed:?}"
        )));
    }
    Ok(())
}

#[derive(Default)]
struct Coverage {
    decoded: BTreeMap<String, usize>,
    executed: BTreeMap<String, usize>,
    unsupported: BTreeMap<(String, &'static str), usize>,
}

const BOOK_SHAPE: &str = "historical book or glossary shape differs from the Rust IR";

fn text_contract_counts() -> Result<Coverage, Box<dyn std::error::Error>> {
    let mut coverage = Coverage::default();
    let mut mismatches = Vec::new();
    for row in rows(TYPOGRAPHY).chain(rows(GLOSSARY)) {
        let row = row?;
        let operation = string(&row["fn"])?;
        *coverage.decoded.entry(operation.to_owned()).or_default() += 1;
        if row.get("ok").is_none() {
            *coverage
                .unsupported
                .entry((operation.to_owned(), "historical error contract"))
                .or_default() += 1;
            continue;
        }
        let args = &row["args"];
        let actual = match operation {
            "mask_literals" => {
                let (masked, keep) = falint::mask_literals(string(&args[0])?)?;
                json!({"$tuple": [masked, keep]})
            }
            "blank_protected" => json!(falint::blank_protected(
                string(&args[0])?,
                row["kwargs"]["latin"].as_bool().unwrap_or(false)
            )?),
            "fix_text" if args[1].is_null() || args[1]["$undefined"] == true => json!(
                falint::fix_text(string(&args[0])?, &falint::Options::default())?
            ),
            "lint_text" => serde_json::to_value(falint::lint_text(string(&args[0])?)?)?,
            "standalone_spans" => {
                let text = string(&args[0])?;
                json!(glossary::standalone_spans(text, string(&args[1])?).into_iter().map(|range| json!({"$tuple":[text[..range.start].chars().count(), text[..range.end].chars().count()]})).collect::<Vec<_>>())
            }
            "mentioned_in_prose" => json!(glossary::mentioned_in_prose(
                string(&args[0])?,
                string(&args[1])?
            )?),
            "prose_of" => json!(glossary::prose_of(string(&args[0])?)?),
            operation => {
                let reason = match operation {
                    "fix_book" | "lint_book" | "enforce_first_mentions" => BOOK_SHAPE,
                    "fix_text" => "historical options encoding",
                    "unmask_literals"
                    | "chapters_by_block"
                    | "obligations_for"
                    | "owed_forms"
                    | "parenthetical_policy"
                    | "render_term_table"
                    | "render_voice_cards"
                    | "voice_entry"
                    | "voice_problems" => "outside the recorded text contracts",
                    _ => {
                        return Err(io::Error::other(format!(
                            "unclassified recorded operation: {operation}"
                        ))
                        .into());
                    }
                };
                *coverage
                    .unsupported
                    .entry((operation.to_owned(), reason))
                    .or_default() += 1;
                continue;
            }
        };
        *coverage.executed.entry(operation.to_owned()).or_default() += 1;
        if actual != row["ok"] {
            mismatches.push(format!("{row}; actual={actual}"));
        }
    }
    let checked: usize = coverage.executed.values().sum();
    assert!(
        mismatches.is_empty(),
        "{}/{} mismatched: {:#?}",
        mismatches.len(),
        checked,
        &mismatches[..mismatches.len().min(15)]
    );
    Ok(coverage)
}

#[test]
fn publication_and_glossary_match_recorded_text_contracts() -> Result<(), Box<dyn std::error::Error>>
{
    Ok(check_text_coverage(&text_contract_counts()?.executed)?)
}

#[test]
fn fixture_coverage_case() -> Result<(), Box<dyn std::error::Error>> {
    let recorded = text_contract_counts()?.executed;
    for (omitted, duplicated) in [("fix_text", "lint_text"), ("prose_of", "standalone_spans")] {
        let mut changed = recorded.clone();
        *changed
            .get_mut(omitted)
            .ok_or("missing supported operation")? -= 1;
        *changed
            .get_mut(duplicated)
            .ok_or("missing supported operation")? += 1;
        assert_eq!(
            changed.values().sum::<usize>(),
            recorded.values().sum::<usize>()
        );
        assert!(
            check_text_coverage(&changed).is_err(),
            "omitted one {omitted} case"
        );
    }
    Ok(())
}

#[test]
fn fixture_coverage_control() -> Result<(), Box<dyn std::error::Error>> {
    let coverage = text_contract_counts()?;
    check_text_coverage(&coverage.executed)?;
    morphology_matches_all_468_recorded_cases()?;
    for (operation, decoded) in &coverage.decoded {
        let unsupported: usize = coverage
            .unsupported
            .iter()
            .filter(|((name, _), _)| name == operation)
            .map(|(_, count)| count)
            .sum();
        assert_eq!(
            *decoded,
            coverage.executed.get(operation).copied().unwrap_or(0) + unsupported,
            "{operation}"
        );
    }
    for (name, count) in [
        ("fix_book", 178),
        ("lint_book", 194),
        ("enforce_first_mentions", 159),
    ] {
        assert_eq!(
            coverage.unsupported.get(&(name.into(), BOOK_SHAPE)),
            Some(&count)
        );
    }

    let mut book = BookDocument::new(SourceFormat::Text, "0".repeat(64), "خانه", "fa");
    book.chapters.push(Chapter {
        id: "c1".into(),
        title: "خانه".into(),
        blocks: vec![Block::Paragraph {
            page_break_before: None,
            id: "b1".into(),
            style: None,
            align: None,
            rtl: true,
            runs: vec![TextRun {
                text: "كتاب علی".into(),
                ..TextRun::default()
            }],
        }],
        ..Chapter::default()
    });
    assert_eq!(falint::lint_book(&book)?.findings[0].unit, "b1");
    assert_eq!(
        falint::fix_book(&mut book, &falint::Options::default())?.changed,
        ["b1"]
    );
    assert_eq!(falint::lint_book(&book)?.count, 0);
    let mut entry = glossary::make_entry(1, "Ali", "person", 1, []);
    entry.locked = true;
    entry.target = "علی".into();
    entry.first_form = "علی (Ali)".into();
    let glossary = glossary::Glossary {
        entries: vec![entry],
        ..Default::default()
    };
    let mut mentions = [glossary::MentionBlock {
        id: "b1".into(),
        chapter: "c1".into(),
        target: book.chapters[0].blocks[0].runs()[0].text.clone(),
    }];
    let report = glossary::enforce_first_mentions(&glossary, &mut mentions)?;
    assert_eq!(
        report.introduced.get("g0001").map(String::as_str),
        Some("b1")
    );
    assert_eq!(mentions[0].target, "کتاب علی (Ali)");
    Ok(())
}
