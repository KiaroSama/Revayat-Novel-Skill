use super::*;

const GUIDE: &str = include_str!("../../../../skills/revayat-novel/references/web-novels.md");
const COMMANDS: &[&[&str]] = &[
    &["chunk", "build"],
    &["pages", "build"],
    &["build"],
    &["meaning", "record"],
    &["glossary", "check"],
    &["fluency", "apply"],
    &["falint", "lint"],
    &["qa", "docx"],
    &["doc-qa", "review"],
    &["qa", "check"],
    &["doc-qa", "check"],
];

fn flags_match_help(route: &[&str], example: &str) -> Result<bool, Box<dyn Error>> {
    let output = Command::new(bin()).args(route).arg("--help").output()?;
    assert!(output.status.success(), "{route:?}: {output:?}");
    let help = String::from_utf8(output.stdout)?;
    Ok(example
        .split_whitespace()
        .filter(|word| word.starts_with("--"))
        .all(|flag| help.split_whitespace().any(|token| token == flag)))
}

#[test]
fn mode_parity_case() -> Result<(), Box<dyn Error>> {
    assert!(
        !GUIDE.contains("--neighbour-chars"),
        "guide advertises a retired flag"
    );
    let (_, table) = GUIDE
        .split_once("## Commands for the six stages")
        .ok_or("missing command table")?;
    let examples: Vec<_> = table
        .lines()
        .take_while(|line| !line.starts_with("## "))
        .filter(|line| line.starts_with('|'))
        .filter_map(|line| line.split('`').nth(1))
        .collect();
    assert_eq!(examples.len(), COMMANDS.len());
    for route in COMMANDS {
        let command = format!("revayat-novel {} ", route.join(" "));
        let example = examples
            .iter()
            .find(|example| example.starts_with(&command))
            .ok_or_else(|| format!("missing example for {}", route.join(" ")))?;
        assert!(
            flags_match_help(route, example)?,
            "unsupported flag in {example}"
        );
    }
    Ok(())
}

#[test]
fn mode_parity_control() -> Result<(), Box<dyn Error>> {
    for route in [&["chunk", "build"][..], &["pages", "build"][..]] {
        assert!(flags_match_help(
            route,
            "<work> --neighbors 0 --max-chars 6000"
        )?);
        assert!(!flags_match_help(route, "<work> --not-a-real-mode")?);
    }
    Ok(())
}
