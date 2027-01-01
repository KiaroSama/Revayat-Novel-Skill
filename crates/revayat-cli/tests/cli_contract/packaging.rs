use super::{bin, repo_root};
use revayat_installer::{Agent, Options, Scope, install};
use serde_json::{Value, json};
use std::{error::Error, fs, path::Path, process::Command};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MARKETPLACES: [&str; 4] = [
    ".muse-plugin/marketplace.json",
    ".claude-plugin/marketplace.json",
    ".agents/plugins/marketplace.json",
    ".cursor-plugin/marketplace.json",
];
const GUIDES: [&str; 6] = [
    "persian",
    "persian-writing",
    "avoid-ai-writing",
    "ux-writing",
    "humanizer",
    "great-russian",
];
const REQUIRED: [&str; 4] = [
    "persian",
    "persian-writing",
    "avoid-ai-writing",
    "ux-writing",
];
const HEADINGS: [&str; 2] = ["## Persian guide", "## Persian Writing guide"];

fn marketplace_matches(doc: &Value, path: &str, version: &str) -> bool {
    let Some(plugins) = doc["plugins"].as_array() else {
        return false;
    };
    let mut entries = plugins
        .iter()
        .filter(|item| item["name"] == "revayat-novel");
    let Some(entry) = entries.next() else {
        return false;
    };
    if entries.next().is_some() {
        return false;
    }
    match path {
        ".cursor-plugin/marketplace.json" => {
            entry["source"] == "./" && entry.get("version").is_none()
        }
        ".agents/plugins/marketplace.json" => {
            entry["source"]
                == json!({"source": "url", "url": "https://github.com/KiaroSama/Revayat-Novel-Skill.git"})
                && entry["version"] == version
        }
        _ => entry["source"] == "./" && entry["version"] == version,
    }
}

#[test]
fn marketplace_schema_case() -> Result<(), Box<dyn Error>> {
    for path in MARKETPLACES {
        let doc: Value = serde_json::from_slice(&fs::read(repo_root().join(path))?)?;
        let entry = &doc["plugins"][0];
        let mut duplicate = doc.clone();
        duplicate["plugins"]
            .as_array_mut()
            .ok_or("missing plugins")?
            .push(entry.clone());
        let mut bad_source = doc.clone();
        bad_source["plugins"][0]["source"] = json!("../outside");
        assert!(!marketplace_matches(&duplicate, path, VERSION));
        assert!(!marketplace_matches(&bad_source, path, VERSION));
        if path == ".cursor-plugin/marketplace.json" {
            assert!(marketplace_matches(&doc, path, VERSION));
        } else {
            let mut missing = doc;
            missing["plugins"][0]
                .as_object_mut()
                .ok_or("missing entry")?
                .remove("version");
            assert!(!marketplace_matches(&missing, path, VERSION));
        }
    }
    Ok(())
}

#[test]
fn marketplace_schema_control() -> Result<(), Box<dyn Error>> {
    for path in MARKETPLACES {
        let doc: Value = serde_json::from_slice(&fs::read(repo_root().join(path))?)?;
        assert!(marketplace_matches(&doc, path, VERSION), "{path}");
    }
    Ok(())
}

fn guides_match(inventory: &str, standalone: &str) -> bool {
    GUIDES
        .iter()
        .all(|guide| inventory.contains(&format!("]({guide}/SKILL.md)")))
        && HEADINGS
            .iter()
            .all(|heading| standalone.lines().any(|line| line == *heading))
}

#[test]
fn guide_counting_case() -> Result<(), Box<dyn Error>> {
    let root = repo_root();
    let inventory = fs::read_to_string(root.join("skills/README.md"))?;
    let standalone =
        fs::read_to_string(root.join("skills/revayat-novel/references/writing-voice.md"))?;
    for guide in GUIDES {
        let missing = inventory.replace(&format!("]({guide}/SKILL.md)"), "](missing.md)");
        assert!(!guides_match(&missing, &standalone), "{guide}");
    }
    for heading in HEADINGS {
        let missing = standalone
            .lines()
            .filter(|line| *line != heading)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!guides_match(&inventory, &missing), "{heading}");
    }
    Ok(())
}

#[test]
fn guide_counting_control() -> Result<(), Box<dyn Error>> {
    let root = repo_root();
    for document in ["README.md", "CONTEXT.md", "AGENTS.md"] {
        assert!(
            fs::read_to_string(root.join(document))?.contains("](skills/README.md)"),
            "{document}"
        );
    }
    let inventory = fs::read_to_string(root.join("skills/README.md"))?;
    let temporary = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let payload = root.join("skills/revayat-novel");
    let installation = install(Options {
        base: temporary.path(),
        payload: &payload,
        agent: Agent::Claude,
        scope: Scope::Project,
        force: false,
    })?;
    let installed =
        fs::read_to_string(installation.destinations[0].join("references/writing-voice.md"))?;
    assert!(guides_match(&inventory, &installed));
    for guide in REQUIRED {
        let local = format!("references/editorial-skills/{guide}/GUIDE.md");
        let native = fs::read_to_string(root.join(format!("skills/{guide}/SKILL.md")))?;
        assert_eq!(
            fs::read_to_string(installation.destinations[0].join(local))?,
            native.replace(
                "../revayat-novel/references/writing-voice.md",
                "../../writing-voice.md",
            ),
            "{guide}"
        );
        assert!(installed.contains(&format!("revayat-novel:{guide}")));
        assert!(
            installation.destinations[0]
                .join(format!("references/editorial-skills/{guide}/LICENSE"))
                .is_file()
        );
    }
    assert!(guides_match(
        &inventory.replace("# Bundled skills", "# Skill inventory"),
        &installed
    ));
    let package = &installation.destinations[0];
    assert!(package.ends_with(".claude/skills/revayat-novel"));
    let output = verify_package(temporary.path(), package)?;
    let report: Value = serde_json::from_slice(&output.stdout)?;
    assert!(output.status.success(), "{report}");
    assert_eq!(report["integrity"]["valid"], true);
    assert_eq!(report["integrity"]["manifests"], json!({}));
    Ok(())
}

fn verify_package(current_dir: &Path, root: &Path) -> std::io::Result<std::process::Output> {
    Command::new(bin())
        .current_dir(current_dir)
        .args(["doctor", "--verify-package", "--json", "--root"])
        .arg(root)
        .output()
}

#[test]
fn doctor_refuses_a_repository_with_missing_manifests() -> Result<(), Box<dyn Error>> {
    let temporary = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let repo = temporary.path();
    let skill = repo.join("skills/revayat-novel");
    let source = repo_root().join("skills/revayat-novel");
    let fonts = "assets/fonts/vazirmatn";
    fs::create_dir_all(skill.join(fonts))?;
    fs::create_dir_all(skill.join("references"))?;
    for name in ["Regular", "Bold", "Medium", "Light"] {
        let path = format!("{fonts}/Vazirmatn-{name}.ttf");
        fs::copy(source.join(&path), skill.join(path))?;
    }
    for path in [
        "SKILL.md",
        "assets/fonts/vazirmatn/OFL.txt",
        "references/extraction.md",
        "references/multi-agent-workflow.md",
        "references/review-contracts.md",
        "references/writing-voice.md",
    ] {
        fs::copy(source.join(path), skill.join(path))?;
    }
    fs::write(repo.join("Cargo.toml"), "[workspace]\n")?;
    let skills = repo.join("skills");
    for (current_dir, root) in [
        (repo, repo),
        (repo, skill.as_path()),
        (skill.as_path(), Path::new(".")),
        (skills.as_path(), Path::new("revayat-novel")),
    ] {
        let output = verify_package(current_dir, root)?;
        assert_eq!(output.status.code(), Some(1), "{}", root.display());
        let report: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(report["integrity"]["valid"], false);
        assert_eq!(report["integrity"]["manifests"]["universal"], false);
        assert_eq!(report["integrity"]["manifests"]["claude"], false);
        for files in ["fonts", "guides"] {
            let checks = report["integrity"][files].as_object().ok_or(files)?;
            assert!(!checks.is_empty() && checks.values().all(|value| value == true));
        }
    }
    Ok(())
}

fn release_default(workflow: &str) -> Option<&str> {
    workflow
        .lines()
        .skip_while(|line| *line != "      tag:")
        .skip(1)
        .take_while(|line| line.starts_with("        "))
        .find_map(|line| line.trim().strip_prefix("default: "))
        .map(|value| value.trim_matches(['\'', '"']))
}

#[test]
fn version_checks_case() -> Result<(), Box<dyn Error>> {
    let root = repo_root();
    let workflow = fs::read_to_string(root.join(".github/workflows/release.yml"))?;
    for bad in ["0.0.0", "v-current"] {
        let mismatched = workflow.replace(
            &format!("default: '{VERSION}'"),
            &format!("default: '{bad}'"),
        );
        assert_eq!(release_default(&mismatched), Some(bad));
        assert_ne!(release_default(&mismatched), Some(VERSION));
        let path = MARKETPLACES[0];
        let mut manifest: Value = serde_json::from_slice(&fs::read(root.join(path))?)?;
        manifest["plugins"][0]["version"] = json!(bad);
        assert!(!marketplace_matches(&manifest, path, VERSION));
    }
    Ok(())
}

#[test]
fn version_checks_control() -> Result<(), Box<dyn Error>> {
    let root = repo_root();
    let workflow = fs::read_to_string(root.join(".github/workflows/release.yml"))?;
    assert_eq!(release_default(&workflow), Some(VERSION));
    let cli = Command::new(bin()).arg("--version").output()?;
    assert!(cli.status.success());
    assert_eq!(
        std::str::from_utf8(&cli.stdout)?.trim_end(),
        format!("revayat-novel {VERSION}")
    );
    for path in [
        ".claude-plugin/plugin.json",
        ".codex-plugin/plugin.json",
        "plugin.json",
    ] {
        let manifest: Value = serde_json::from_slice(&fs::read(root.join(path))?)?;
        assert_eq!(manifest["version"], VERSION, "{path}");
    }
    marketplace_schema_control()?;
    Ok(())
}
