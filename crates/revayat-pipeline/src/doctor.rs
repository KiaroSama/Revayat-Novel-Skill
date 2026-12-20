use std::{
    collections::BTreeMap,
    env,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::render;

const FONT_DIR: &str = "assets/fonts/vazirmatn";
const FONTS: [&str; 5] = [
    "Vazirmatn-Regular.ttf",
    "Vazirmatn-Bold.ttf",
    "Vazirmatn-Medium.ttf",
    "Vazirmatn-Light.ttf",
    "OFL.txt",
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
}

fn resolve_root(root: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let nested = root.join("skills/revayat-novel");
    if nested.is_dir() {
        return (Some(nested), Some(root.into()));
    }
    if root.join("SKILL.md").is_file() || root.join(FONT_DIR).is_dir() {
        let repo = root
            .parent()
            .and_then(Path::parent)
            .filter(|path| path.join("skills/revayat-novel").is_dir())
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
        .map(|name| {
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
        ("tesseract", render::tesseract()),
        ("libreoffice", render::libreoffice()),
        ("word", render::word()),
    ]);
    DoctorReport {
        version: env!("CARGO_PKG_VERSION"),
        build_target: env!("REVAYAT_BUILD_TARGET"),
        requires_python: false,
        skill_root,
        fonts,
        manifests,
        optional_tools,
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
