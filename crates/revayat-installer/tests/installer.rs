use revayat_installer::{
    Agent, InstallError, Options, Scope, Status, inspect, install, recover, run, run_with_bin,
};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

struct Fixture {
    _temp: tempfile::TempDir,
    base: PathBuf,
    source: PathBuf,
}

impl Fixture {
    fn new() -> Result<Self, Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path().canonicalize()?;
        let base = root.join("project with spaces");
        let source = root.join("payload");
        fs::create_dir(&base)?;
        for member in include_str!("../payload.txt").lines() {
            let target = source.join(member);
            fs::create_dir_all(target.parent().ok_or("missing payload parent")?)?;
            fs::write(target, b"fixture")?;
        }
        fs::write(source.join("SKILL.md"), b"first")?;
        fs::write(
            source.join("references/multi-agent-workflow.md"),
            b"workflow",
        )?;
        Ok(Self {
            _temp: temp,
            base,
            source,
        })
    }

    fn options(&self, agent: Agent, scope: Scope, force: bool) -> Options<'_> {
        Options {
            base: &self.base,
            payload: &self.source,
            agent,
            scope,
            force,
        }
    }

    fn state(&self) -> PathBuf {
        self.base.join(".revayat-novel-installer")
    }
}

#[test]
fn all_installs_each_agent_in_its_scope() -> Result<(), Box<dyn Error>> {
    for scope in [Scope::User, Scope::Project] {
        let f = Fixture::new()?;
        let opencode = if scope == Scope::User {
            ".config/opencode"
        } else {
            ".opencode"
        };
        let homes = [
            ".claude", ".kiro", ".codex", ".cursor", ".cline", ".hermes", opencode, ".agents",
        ];
        for home in homes {
            fs::create_dir_all(f.base.join(home))?;
        }
        let original = b"\xef\xbb\xbfExisting instructions\r\n";
        fs::write(f.base.join("AGENTS.md"), original)?;
        let receipt = install(f.options(Agent::All, scope, false))?;
        assert!(receipt.committed);
        assert_eq!(receipt.destinations.len(), 8);
        for home in homes {
            assert_eq!(
                fs::read(f.base.join(home).join("skills/revayat-novel/SKILL.md"))?,
                b"first"
            );
        }
        let pointer = fs::read(f.base.join("AGENTS.md"))?;
        assert!(pointer.starts_with(original));
        let text = std::str::from_utf8(&pointer)?;
        assert!(text.contains(&format!("{opencode}/skills/revayat-novel/SKILL.md")));
        assert!(text.contains(".agents/skills/revayat-novel/SKILL.md"));
        let status = inspect(&f.base, Agent::All, scope);
        assert_eq!(
            (status.status, status.installed, status.participants),
            (Status::Committed, 8, 9)
        );
    }
    Ok(())
}

#[test]
fn all_does_not_create_missing_agent_homes() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    fs::create_dir(f.base.join(".kiro"))?;
    let receipt = install(f.options(Agent::All, Scope::Project, false))?;
    assert_eq!(receipt.destinations.len(), 1);
    assert!(!f.base.join(".claude").exists());
    Ok(())
}

fn matches_payload_inventory(mut files: Vec<&str>) -> bool {
    files.sort_unstable();
    files.into_iter().eq(include_str!("../payload.txt").lines())
}

#[test]
fn payload_inventory_case() -> Result<(), Box<dyn Error>> {
    let fixture: Vec<&str> = include_str!("../payload.txt").lines().collect();
    let guide = "references/writing-voice.md";
    assert!(fixture.contains(&guide));
    let removed = fixture
        .iter()
        .copied()
        .filter(|name| *name != guide)
        .collect();
    let mut duplicate = fixture.clone();
    duplicate.push(guide);
    let mut extra = fixture;
    extra.push("references/extra.md");
    for wrong in [removed, duplicate, extra] {
        assert!(!matches_payload_inventory(wrong));
    }
    Ok(())
}

#[test]
fn payload_inventory_control() -> Result<(), Box<dyn Error>> {
    let json: Vec<String> = serde_json::from_str(include_str!("../../../install/payload.json"))?;
    assert!(matches_payload_inventory(
        json.iter().map(String::as_str).collect()
    ));
    let f = Fixture::new()?;
    for home in [
        ".claude",
        ".kiro",
        ".codex",
        ".cursor",
        ".cline",
        ".hermes",
        ".opencode",
        ".agents",
    ] {
        fs::create_dir(f.base.join(home))?;
    }
    let payload = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../skills/revayat-novel")
        .canonicalize()?;
    let installed = install(Options {
        payload: &payload,
        ..f.options(Agent::All, Scope::Project, false)
    })?;
    assert_eq!(installed.destinations.len(), 8);
    for destination in &installed.destinations {
        for file in include_str!("../payload.txt").lines() {
            assert_eq!(
                fs::read(destination.join(file))?,
                fs::read(payload.join(file))?,
                "{destination:?}/{file}"
            );
        }
    }
    Ok(())
}

#[test]
fn force_is_required_and_preserves_exact_previous_tree() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let first = install(f.options(Agent::Claude, Scope::Project, false))?;
    let destination = &first.destinations[0];
    fs::write(destination.join("personal-notes.md"), b"private")?;
    fs::write(f.source.join("SKILL.md"), b"second")?;
    assert!(matches!(
        install(f.options(Agent::Claude, Scope::Project, false)),
        Err(InstallError::OverwriteRequired(_))
    ));
    assert_eq!(fs::read(destination.join("SKILL.md"))?, b"first");
    let updated = install(f.options(Agent::Claude, Scope::Project, true))?;
    let backup = &updated.backups[0];
    assert_eq!(fs::read(backup.join("personal-notes.md"))?, b"private");
    assert_eq!(fs::read(backup.join("SKILL.md"))?, b"first");
    assert_eq!(fs::read(destination.join("SKILL.md"))?, b"second");
    assert!(!destination.join("personal-notes.md").exists());
    assert_eq!(inspect(&f.base, Agent::Claude, Scope::Project).backups, 1);
    Ok(())
}

#[test]
fn native_binaries_and_vendored_fonts_are_included() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let fonts = f.source.join("assets/fonts/vazirmatn");
    let vendored = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../skills/revayat-novel/assets/fonts/vazirmatn");
    fs::create_dir_all(&fonts)?;
    for name in ["Vazirmatn-Regular.ttf", "OFL.txt"] {
        fs::copy(vendored.join(name), fonts.join(name))?;
    }
    fs::create_dir_all(f.source.join("bin"))?;
    // Minimal format headers keep the fixture portable. No payload is ever executed.
    fs::write(f.source.join("bin/revayat-novel.exe"), b"MZ fixture PE")?;
    let elf = f.source.join("bin/revayat-novel");
    fs::write(&elf, b"\x7fELF fixture ELF")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&elf, fs::Permissions::from_mode(0o755))?;
    }
    fs::write(f.source.join("bin/local-secret.txt"), b"excluded")?;
    fs::write(f.source.join("references/.env"), b"excluded")?;
    fs::write(f.source.join("references/private-draft.md"), b"excluded")?;
    let result = install(f.options(Agent::Cursor, Scope::Project, false))?;
    let dest = &result.destinations[0];
    for file in [
        "bin/revayat-novel.exe",
        "bin/revayat-novel",
        "assets/fonts/vazirmatn/Vazirmatn-Regular.ttf",
        "assets/fonts/vazirmatn/OFL.txt",
        "references/multi-agent-workflow.md",
    ] {
        assert_eq!(
            fs::read(dest.join(file))?,
            fs::read(f.source.join(file))?,
            "{file}"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(dest.join("bin/revayat-novel"))?
                .permissions()
                .mode()
                & 0o777,
            0o755
        );
    }
    assert!(!dest.join("bin/local-secret.txt").exists());
    assert!(!dest.join("references/.env").exists());
    assert!(!dest.join("references/private-draft.md").exists());
    Ok(())
}

#[test]
fn incomplete_payload_preserves_a_previous_installation() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let old = install(f.options(Agent::Claude, Scope::Project, false))?;
    fs::write(f.source.join("SKILL.md"), b"replacement")?;
    fs::remove_file(f.source.join("references/multi-agent-workflow.md"))?;
    assert!(matches!(
        install(f.options(Agent::Claude, Scope::Project, true)),
        Err(InstallError::Payload(_))
    ));
    assert_eq!(fs::read(old.destinations[0].join("SKILL.md"))?, b"first");
    Ok(())
}

#[test]
fn cli_stages_an_external_bin_directory_or_executable() -> Result<(), Box<dyn Error>> {
    for directory in [false, true] {
        let f = Fixture::new()?;
        let shipped = f._temp.path().canonicalize()?.join("published binaries");
        fs::create_dir(&shipped)?;
        let exe = shipped.join(if directory {
            "revayat-novel.exe"
        } else {
            "unpacked.exe"
        });
        fs::write(&exe, b"MZ fixture PE")?;
        let args = [
            "--scope".into(),
            "project".into(),
            "--agent".into(),
            "claude".into(),
        ];
        let source = if directory { &shipped } else { &exe };
        let output = run_with_bin(&args, &f.base, &f.base, &f.source, Some(source))?;
        assert_eq!(output.exit_code, 0);
        assert_eq!(
            fs::read(
                f.base
                    .join(".claude/skills/revayat-novel/bin/revayat-novel.exe")
            )?,
            b"MZ fixture PE"
        );
    }
    Ok(())
}

#[test]
fn force_does_not_override_a_git_tracked_pointer() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    for args in [&["init", "-q"][..], &["add", "--", "AGENTS.md"][..]] {
        if args[0] == "add" {
            fs::write(f.base.join("AGENTS.md"), b"tracked\n")?;
        }
        assert!(
            std::process::Command::new("git")
                .arg("-C")
                .arg(&f.base)
                .args(args)
                .status()?
                .success()
        );
    }
    assert!(matches!(
        install(f.options(Agent::Antigravity, Scope::Project, true)),
        Err(InstallError::Conflict(_))
    ));
    assert_eq!(fs::read(f.base.join("AGENTS.md"))?, b"tracked\n");
    assert!(!f.base.join(".agents").exists());
    Ok(())
}

#[test]
fn status_is_read_only_and_conflicts_on_modified_install() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let status = run(
        &[
            "--status".into(),
            "--scope".into(),
            "project".into(),
            "--agent".into(),
            "claude".into(),
        ],
        &f.base,
        &f.base,
        &f.source,
    )?;
    assert_eq!(status.exit_code, 0);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&status.json)?["status"],
        "absent"
    );
    assert!(!f.state().exists());
    let result = install(f.options(Agent::Claude, Scope::Project, false))?;
    fs::write(result.destinations[0].join("SKILL.md"), b"edited")?;
    assert_eq!(
        inspect(&f.base, Agent::Claude, Scope::Project).status,
        Status::Conflict
    );
    Ok(())
}

#[test]
fn install_scope_case() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let home = f.base.with_file_name("test home");
    let destination = f.base.with_file_name("path override");
    fs::create_dir(&home)?;
    fs::create_dir(&destination)?;
    for explicit_scope in [false, true] {
        for status in [false, true] {
            let mut args = vec![
                "--agent".into(),
                "claude".into(),
                "--path".into(),
                destination
                    .to_str()
                    .ok_or("non-Unicode fixture path")?
                    .into(),
            ];
            if explicit_scope {
                args.extend(["--scope".into(), "user".into()]);
            }
            if status {
                args.push("--status".into());
            }
            let result = run(&args, &f.base, &home, &f.source);
            assert!(
                matches!(result, Err(InstallError::Arguments(_))),
                "{args:?}"
            );
            for root in [&home, &f.base, &destination] {
                assert_eq!(fs::read_dir(root)?.count(), 0, "{root:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn install_scope_control() -> Result<(), Box<dyn Error>> {
    for relative in [false, true] {
        let f = Fixture::new()?;
        let home = f.base.with_file_name("test home");
        let destination = if relative {
            f.base.join("path override")
        } else {
            f.base.with_file_name("path override")
        };
        fs::create_dir(&home)?;
        fs::create_dir(&destination)?;
        let path = if relative {
            "path override"
        } else {
            destination.to_str().ok_or("non-Unicode fixture path")?
        };
        let mut args = ["--agent", "claude", "--scope", "project", "--path", path]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>();
        assert_eq!(run(&args, &f.base, &home, &f.source)?.exit_code, 0);
        assert_eq!(
            fs::read(destination.join(".claude/skills/revayat-novel/SKILL.md"))?,
            b"first"
        );
        args.push("--status".into());
        let status = run(&args, &f.base, &home, &f.source)?;
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&status.json)?["status"],
            "committed"
        );
        for root in [&home, &f.base] {
            assert!(!root.join(".revayat-novel-installer").exists());
            assert!(!root.join(".claude").exists());
        }
    }
    Ok(())
}

#[test]
fn status_uses_the_receipt_for_the_selected_agent() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    assert!(install(f.options(Agent::Claude, Scope::Project, false))?.committed);
    assert!(install(f.options(Agent::Kiro, Scope::Project, false))?.committed);
    fs::write(
        f.base.join(".claude/skills/revayat-novel/SKILL.md"),
        b"edited",
    )?;
    assert_eq!(
        inspect(&f.base, Agent::Claude, Scope::Project).status,
        Status::Conflict
    );
    assert_eq!(
        inspect(&f.base, Agent::Kiro, Scope::Project).status,
        Status::Committed
    );
    assert_eq!(
        inspect(&f.base, Agent::Codex, Scope::Project).status,
        Status::Absent
    );
    Ok(())
}

fn order_status_receipts(first: &Path, second: &Path) -> std::io::Result<()> {
    for (receipt, seconds) in [(first, 1_700_000_000), (second, 1_700_000_010)] {
        let timestamp = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        fs::File::options()
            .write(true)
            .open(receipt)?
            .set_times(fs::FileTimes::new().set_modified(timestamp))?;
    }
    Ok(())
}

#[test]
fn status_participants_case() -> Result<(), Box<dyn Error>> {
    for (older, newer) in [(Agent::Claude, Agent::Kiro), (Agent::Kiro, Agent::Claude)] {
        let f = Fixture::new()?;
        let first = install(f.options(older, Scope::Project, false))?;
        let second = install(f.options(newer, Scope::Project, false))?;
        let receipts = [
            first.receipt.ok_or("missing first receipt")?,
            second.receipt.ok_or("missing second receipt")?,
        ];
        order_status_receipts(&receipts[0], &receipts[1])?;
        let changed = first.destinations[0].join("SKILL.md");
        fs::write(&changed, b"edited")?;
        let before = [fs::read(&receipts[0])?, fs::read(&receipts[1])?];

        let status = inspect(&f.base, Agent::All, Scope::Project);
        assert_eq!((status.status, status.installed), (Status::Conflict, 2));
        assert_eq!(fs::read(&changed)?, b"edited");
        assert_eq!([fs::read(&receipts[0])?, fs::read(&receipts[1])?], before);
    }
    Ok(())
}

#[test]
fn status_participants_control() -> Result<(), Box<dyn Error>> {
    for (older, newer) in [
        (Agent::Opencode, Agent::Antigravity),
        (Agent::Antigravity, Agent::Opencode),
    ] {
        let f = Fixture::new()?;
        let first = install(f.options(older, Scope::Project, false))?;
        let second = install(f.options(newer, Scope::Project, false))?;
        let first = first.receipt.ok_or("missing first receipt")?;
        let second = second.receipt.ok_or("missing second receipt")?;
        order_status_receipts(&first, &second)?;
        let pointer = f.base.join("AGENTS.md");
        let before = fs::read(&pointer)?;
        for agent in [older, newer, Agent::All] {
            let status = inspect(&f.base, agent, Scope::Project);
            assert_eq!(status.status, Status::Committed, "{agent:?}");
            assert_eq!(status.participants, if agent == Agent::All { 3 } else { 2 });
        }
        assert_eq!(fs::read(&pointer)?, before);
    }
    Ok(())
}

#[test]
fn installer_status_limit_case() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let installed = install(f.options(Agent::Claude, Scope::Project, false))?;
    let receipt = installed.receipt.ok_or("missing receipt")?;
    let original = fs::read(&receipt)?;
    let mut history: serde_json::Value = serde_json::from_slice(&original)?;
    history["phase"] = "rolled_back".into();
    for n in 0..999 {
        let token = format!("fixture{n}");
        history["token"] = token.clone().into();
        history["participants"][0]["stage"] =
            format!(".revayat-novel-installer/txn-{token}/stage-0").into();
        history["participants"][0]["backup"] =
            format!(".revayat-novel-installer/txn-{token}/backup-0").into();
        fs::write(
            f.state().join(format!("receipt-{token}.json")),
            serde_json::to_vec(&history)?,
        )?;
    }
    let boundary = inspect(&f.base, Agent::Claude, Scope::Project);
    assert_eq!(
        (boundary.status, boundary.receipts),
        (Status::Committed, 1000)
    );

    fs::write(f.state().join("receipt-extra00.json"), b"{}")?;
    let before = fs::read_dir(f.state())?.count();
    let status = inspect(&f.base, Agent::Claude, Scope::Project);
    assert_eq!(status.status, Status::Unknown);
    assert_eq!(status.cause, Some("receipt-history-capacity"));
    assert_eq!(status.receipts, 1001);
    assert_eq!(fs::read_dir(f.state())?.count(), before);
    assert_eq!(fs::read(&receipt)?, original);
    Ok(())
}

#[test]
fn installer_status_limit_control() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let installed = install(f.options(Agent::Claude, Scope::Project, false))?;
    for n in 0..1000 {
        fs::write(f.state().join(format!("history-{n}")), b"fixture")?;
    }
    for entries in [1000, 1001] {
        let before = fs::read_dir(f.state())?.count();
        let status = inspect(&f.base, Agent::Claude, Scope::Project);
        assert_eq!(
            (status.status, status.receipts),
            (Status::Committed, 1),
            "{entries}"
        );
        assert_eq!(fs::read_dir(f.state())?.count(), before);
        if entries == 1000 {
            fs::write(f.state().join("history-1000"), b"fixture")?;
        }
    }
    let receipt = installed.receipt.ok_or("missing receipt")?;
    fs::write(&receipt, b"{")?;
    let status = inspect(&f.base, Agent::Claude, Scope::Project);
    assert_eq!(
        (status.status, status.cause),
        (Status::Unknown, Some("unverifiable-state"))
    );
    assert_eq!(fs::read(&receipt)?, b"{");
    Ok(())
}

#[test]
fn recovery_validates_every_participant_before_rollback() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    fs::create_dir_all(f.base.join(".agents/skills/revayat-novel"))?;
    fs::write(f.base.join(".agents/skills/revayat-novel/SKILL.md"), b"old")?;
    fs::write(f.base.join("AGENTS.md"), b"original\n")?;
    let result = install(f.options(Agent::Antigravity, Scope::Project, true))?;
    let receipt = result.receipt.ok_or("missing receipt")?;
    let mut record: serde_json::Value = serde_json::from_slice(&fs::read(&receipt)?)?;
    record["phase"] = "prepared".into();
    fs::remove_file(receipt)?;
    fs::write(f.state().join("journal.json"), serde_json::to_vec(&record)?)?;
    assert_eq!(
        inspect(&f.base, Agent::Antigravity, Scope::Project).status,
        Status::Prepared
    );
    let pointer = fs::read(f.base.join("AGENTS.md"))?;
    fs::write(f.base.join("AGENTS.md"), b"unexpected change")?;
    assert!(matches!(recover(&f.base), Err(InstallError::Conflict(_))));
    assert_eq!(
        fs::read(f.base.join(".agents/skills/revayat-novel/SKILL.md"))?,
        b"first"
    );
    assert!(f.state().join("journal.json").is_file());
    fs::write(f.base.join("AGENTS.md"), pointer)?;
    let rolled_back = recover(&f.base)?.ok_or("expected recovery")?;
    assert!(!rolled_back.committed);
    assert!(!f.state().join("journal.json").exists());
    assert_eq!(
        fs::read(f.base.join(".agents/skills/revayat-novel/SKILL.md"))?,
        b"old"
    );
    assert_eq!(fs::read(f.base.join("AGENTS.md"))?, b"original\n");
    Ok(())
}

#[test]
fn committed_interruption_retains_backups_and_finishes_receipt() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let initial = install(f.options(Agent::Kiro, Scope::Project, false))?;
    fs::write(f.source.join("SKILL.md"), b"new")?;
    let next = install(f.options(Agent::Kiro, Scope::Project, true))?;
    let receipt = next.receipt.ok_or("missing receipt")?;
    let journal = f.state().join("journal.json");
    fs::copy(&receipt, &journal)?;
    assert_eq!(
        inspect(&f.base, Agent::Kiro, Scope::Project).status,
        Status::CleanupPending
    );
    assert!(recover(&f.base)?.is_some_and(|r| r.committed && !r.cleanup_pending));
    assert!(!journal.exists());
    assert_eq!(fs::read(initial.destinations[0].join("SKILL.md"))?, b"new");
    assert_eq!(fs::read(next.backups[0].join("SKILL.md"))?, b"first");
    assert!(receipt.is_file());
    Ok(())
}

#[test]
fn refuses_a_symlink_or_reparse_ancestor() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let outside = f._temp.path().canonicalize()?.join("outside");
    fs::create_dir(&outside)?;
    let link = f.base.join(".claude");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, &link)?;
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .stdout(std::process::Stdio::null())
            .status()?;
        assert!(status.success(), "could not create junction");
    }
    let outcome = install(f.options(Agent::Claude, Scope::Project, true));
    #[cfg(windows)]
    fs::remove_dir(link)?;
    assert!(matches!(outcome, Err(InstallError::UnsafePath(_))));
    assert!(!outside.join("skills").exists());
    Ok(())
}

#[test]
fn installer_does_not_mutate_when_os_lock_is_held() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    assert!(recover(&f.base)?.is_none());
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(f.state().join("lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock)?;
    assert!(matches!(
        install(f.options(Agent::Claude, Scope::Project, true)),
        Err(InstallError::Busy)
    ));
    assert!(!f.base.join(".claude").exists());
    drop(lock);
    assert!(install(f.options(Agent::Claude, Scope::Project, false))?.committed);
    Ok(())
}

#[path = "installer/recovery.rs"]
mod recovery;
