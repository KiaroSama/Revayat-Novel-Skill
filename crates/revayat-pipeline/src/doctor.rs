use std::{
    collections::BTreeMap,
    env,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::render;

const FONT_DIR: &str = "assets/fonts/vazirmatn";
const SKILL_PATH: &str = "skills/revayat-novel";
macro_rules! bundled_font {
    ($file:literal) => {
        (
            $file,
            include_bytes!(concat!(
                "../../../skills/revayat-novel/assets/fonts/vazirmatn/",
                $file
            )),
        )
    };
}

const FONTS: [(&str, &[u8]); 5] = [
    bundled_font!("Vazirmatn-Regular.ttf"),
    bundled_font!("Vazirmatn-Bold.ttf"),
    bundled_font!("Vazirmatn-Medium.ttf"),
    bundled_font!("Vazirmatn-Light.ttf"),
    bundled_font!("OFL.txt"),
];
const GUIDES: [&str; 5] = [
    "SKILL.md",
    "references/extraction.md",
    "references/multi-agent-workflow.md",
    "references/review-contracts.md",
    "references/writing-voice.md",
];
const MANIFESTS: [(&str, &[&str]); 13] = [
    (
        "claude",
        &[
            ".claude-plugin/plugin.json",
            ".claude-plugin/marketplace.json",
        ],
    ),
    (
        "codex",
        &[
            ".codex-plugin/plugin.json",
            ".agents/plugins/marketplace.json",
        ],
    ),
    (
        "cursor",
        &[
            ".cursor-plugin/plugin.json",
            ".cursor-plugin/marketplace.json",
        ],
    ),
    ("antigravity", &[".antigravity-plugin/plugin.json"]),
    ("universal", &["plugin.json"]),
    ("copilot", &[".copilot-plugin/plugin.json"]),
    ("devin", &[".devin-plugin/plugin.json"]),
    ("gemini", &["gemini-extension.json"]),
    (
        "hermes",
        &[".hermes-plugin/plugin.yaml", ".hermes-plugin/INSTALL.md"],
    ),
    ("kimi", &[".kimi-plugin/plugin.json"]),
    (
        "muse",
        &[".muse-plugin/plugin.json", ".muse-plugin/marketplace.json"],
    ),
    ("opencode", &[".opencode/INSTALL.md"]),
    ("pi", &[".pi/extensions/INSTALL.md"]),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub version: &'static str,
    pub build_target: &'static str,
    pub requires_python: bool,
    pub skill_root: Option<PathBuf>,
    pub fonts: BTreeMap<&'static str, bool>,
    pub manifests: BTreeMap<&'static str, bool>,
    pub optional_tools: BTreeMap<&'static str, Option<PathBuf>>,
    pub integrity: PackageIntegrity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageIntegrity {
    pub valid: bool,
    pub fonts: BTreeMap<String, bool>,
    pub guides: BTreeMap<String, bool>,
    pub manifests: BTreeMap<String, bool>,
}

fn read_package_file(path: &Path, limit: usize) -> Option<Vec<u8>> {
    if !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= limit).then_some(bytes)
}

fn yaml_scalar<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}:");
    text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(&prefix)?;
        let val = rest.trim();
        let val = val
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| val.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
            .unwrap_or(val);
        Some(val)
    })
}

fn manifest_valid(root: &Path, relative: &str) -> bool {
    let Some(bytes) = read_package_file(&root.join(relative), 1024 * 1024) else {
        return false;
    };
    if relative.ends_with(".md") {
        return std::str::from_utf8(&bytes).is_ok_and(|text| !text.trim().is_empty());
    }
    if relative.ends_with(".yaml") || relative.ends_with(".yml") {
        return std::str::from_utf8(&bytes).is_ok_and(|text| {
            yaml_scalar(text, "name") == Some("revayat-novel")
                && yaml_scalar(text, "version") == Some(env!("CARGO_PKG_VERSION"))
                && yaml_scalar(text, "skills") == Some("./skills/")
        });
    }
    let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    if let Some(plugins) = manifest
        .get("plugins")
        .and_then(serde_json::Value::as_array)
    {
        return plugins
            .iter()
            .find(|plugin| plugin["name"] == "revayat-novel")
            .is_some_and(|plugin| {
                plugin
                    .get("version")
                    .map_or(relative == ".cursor-plugin/marketplace.json", |version| {
                        version == env!("CARGO_PKG_VERSION")
                    })
            });
    }
    manifest["version"] == env!("CARGO_PKG_VERSION")
}

fn package_integrity(skill: Option<&Path>, repo: Option<&Path>) -> PackageIntegrity {
    let fonts: BTreeMap<_, _> = FONTS
        .into_iter()
        .map(|(name, expected)| {
            let valid = skill.is_some_and(|root| {
                read_package_file(&root.join(FONT_DIR).join(name), expected.len()).as_deref()
                    == Some(expected)
            });
            (name.to_owned(), valid)
        })
        .collect();
    let guides: BTreeMap<_, _> = GUIDES
        .into_iter()
        .map(|name| {
            let valid = skill.is_some_and(|root| manifest_valid(root, name));
            (name.to_owned(), valid)
        })
        .collect();
    let manifests: BTreeMap<_, _> = repo
        .into_iter()
        .flat_map(|root| {
            MANIFESTS.into_iter().map(move |(host, manifests)| {
                (
                    host.to_owned(),
                    manifests.iter().all(|path| manifest_valid(root, path)),
                )
            })
        })
        .collect();
    PackageIntegrity {
        valid: fonts
            .values()
            .chain(guides.values())
            .chain(manifests.values())
            .all(|&valid| valid),
        fonts,
        guides,
        manifests,
    }
}

fn resolve_root(root: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let nested = root.join(SKILL_PATH);
    if nested.is_dir() {
        return (Some(nested), Some(root.into()));
    }
    if root.join("SKILL.md").is_file() || root.join(FONT_DIR).is_dir() {
        let repo = root
            .canonicalize()
            .or_else(|_| std::path::absolute(root))
            .ok()
            .as_deref()
            .filter(|path| path.ends_with(SKILL_PATH))
            .and_then(|path| path.ancestors().nth(2))
            .filter(|path| {
                path.join("Cargo.toml").is_file()
                    || path.join("skills/README.md").is_file()
                    || MANIFESTS
                        .iter()
                        .flat_map(|(_, manifests)| manifests.iter())
                        .any(|manifest| path.join(manifest).exists())
            })
            .map(Path::to_owned);
        return (Some(root.into()), repo);
    }
    (None, Some(root.into()))
}

pub fn run_doctor(repo_or_skill_root: Option<&Path>) -> DoctorReport {
    let (skill_root, repo) = if let Some(root) = repo_or_skill_root {
        resolve_root(root)
    } else {
        env::current_exe()
            .ok()
            .and_then(|file| file.parent().map(Path::to_owned))
            .into_iter()
            .chain(env::current_dir().ok())
            .flat_map(|path| path.ancestors().map(Path::to_owned).collect::<Vec<_>>())
            .find_map(|root| {
                let resolved = resolve_root(&root);
                resolved.0.is_some().then_some(resolved)
            })
            .unwrap_or_default()
    };
    let fonts = FONTS
        .into_iter()
        .map(|(name, _)| {
            (
                name,
                skill_root
                    .as_ref()
                    .is_some_and(|root| root.join(FONT_DIR).join(name).is_file()),
            )
        })
        .collect();
    let manifests = MANIFESTS
        .into_iter()
        .map(|(name, paths)| {
            (
                name,
                repo.as_ref()
                    .is_some_and(|root| paths.iter().all(|path| root.join(path).is_file())),
            )
        })
        .collect();
    let optional_tools = BTreeMap::from([
        ("tesseract", revayat_ingest::locate_tesseract()),
        ("libreoffice", render::libreoffice()),
        ("word", render::word()),
    ]);
    let integrity = package_integrity(skill_root.as_deref(), repo.as_deref());
    DoctorReport {
        version: env!("CARGO_PKG_VERSION"),
        build_target: env!("REVAYAT_BUILD_TARGET"),
        requires_python: false,
        skill_root,
        fonts,
        manifests,
        optional_tools,
        integrity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_skill_and_automatic_repository_resolution_report_distinct_assets()
    -> Result<(), Box<dyn std::error::Error>> {
        let scratch = tempfile::tempdir()?;
        std::fs::write(scratch.path().join("SKILL.md"), "standalone fixture")?;
        let standalone = run_doctor(Some(scratch.path()));
        assert_eq!(standalone.skill_root.as_deref(), Some(scratch.path()));
        assert!(standalone.fonts.values().all(|present| !present));
        assert!(standalone.manifests.values().all(|present| !present));
        let automatic = run_doctor(None);
        assert!(
            automatic
                .skill_root
                .as_ref()
                .is_some_and(|root| root.join("SKILL.md").is_file())
        );
        Ok(())
    }
}
