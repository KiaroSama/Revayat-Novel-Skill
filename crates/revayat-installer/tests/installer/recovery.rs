use super::*;
use revayat_installer::install_with_bin;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn recovery_snapshot(path: &Path) -> std::io::Result<BTreeMap<PathBuf, Option<Vec<u8>>>> {
    let mut snapshot = BTreeMap::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let member = entry.path();
        if entry.file_type()?.is_dir() {
            snapshot.insert(member.clone(), None);
            snapshot.extend(recovery_snapshot(&member)?);
        } else {
            snapshot.insert(member.clone(), Some(fs::read(member)?));
        }
    }
    Ok(snapshot)
}

#[test]
fn receipt_conflict_case() -> Result<(), Box<dyn Error>> {
    for phase in ["prepared", "rolled_back"] {
        let f = Fixture::new()?;
        fs::create_dir(f.base.join(".codex"))?;
        fs::create_dir(f.base.join(".claude"))?;
        fs::write(f.base.join("AGENTS.md"), b"Local instructions\n")?;
        install(f.options(Agent::All, Scope::Project, false))?;
        fs::write(f.source.join("SKILL.md"), b"second")?;
        let installed = install(f.options(Agent::All, Scope::Project, true))?;
        let receipt = installed.receipt.ok_or("missing receipt")?;
        let mut record: Value = serde_json::from_slice(&fs::read(&receipt)?)?;
        record["phase"] = json!(phase);
        let journal = f.state().join("journal.json");
        fs::write(&journal, serde_json::to_vec(&record)?)?;
        let before = recovery_snapshot(&f.base)?;

        assert!(
            matches!(recover(&f.base), Err(InstallError::Conflict(path)) if path == receipt),
            "{phase}"
        );
        assert!(
            recovery_snapshot(&f.base)? == before,
            "{phase} mutated the tree"
        );
    }
    Ok(())
}

#[test]
fn receipt_conflict_control() -> Result<(), Box<dyn Error>> {
    for prepared in [false, true] {
        let f = Fixture::new()?;
        install(f.options(Agent::Codex, Scope::Project, false))?;
        fs::write(f.source.join("SKILL.md"), b"second")?;
        let installed = install(f.options(Agent::Codex, Scope::Project, true))?;
        let receipt = installed.receipt.ok_or("missing receipt")?;
        let journal = f.state().join("journal.json");
        if prepared {
            let mut record: Value = serde_json::from_slice(&fs::read(&receipt)?)?;
            record["phase"] = json!("prepared");
            fs::remove_file(&receipt)?;
            fs::write(&journal, serde_json::to_vec(&record)?)?;
        } else {
            fs::copy(&receipt, &journal)?;
        }

        let recovered = recover(&f.base)?.ok_or("missing recovery")?;
        assert_eq!(recovered.committed, !prepared);
        assert_eq!(recovered.receipt.as_ref(), Some(&receipt));
        assert!(!recovered.cleanup_pending && !journal.exists());
        let expected = if prepared {
            b"first".as_slice()
        } else {
            b"second"
        };
        assert_eq!(
            fs::read(installed.destinations[0].join("SKILL.md"))?,
            expected
        );
        assert!(recover(&f.base)?.is_none());
    }
    Ok(())
}

#[test]
fn untrusted_journal_cannot_redirect_an_install_or_its_backup() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let first = install(f.options(Agent::Codex, Scope::Project, false))?;
    fs::write(f.source.join("SKILL.md"), "second")?;
    let second = install(f.options(Agent::Codex, Scope::Project, true))?;
    let receipt = second.receipt.ok_or("missing receipt")?;
    let record: Value = serde_json::from_slice(&fs::read(&receipt)?)?;
    let journal = f.state().join("journal.json");
    let other = f.base.join("notes");
    fs::write(&other, "local changes")?;
    for (pointer, replacement) in [
        ("/base", json!("..")),
        ("/token", json!("../../other")),
        ("/participants/0/destination", json!("notes")),
        ("/participants/0/backup", json!("../elsewhere")),
        ("/participants/0/old", json!("0".repeat(63))),
        ("/participants/0/new", json!("G".repeat(64))),
        ("/participants/0/stage", json!("notes")),
        ("/participants/0/kind", json!("file")),
        ("/participants", json!([])),
    ] {
        let mut broken = record.clone();
        *broken
            .pointer_mut(pointer)
            .ok_or("unexpected receipt shape")? = replacement;
        let bytes = serde_json::to_vec(&broken)?;
        fs::write(&journal, &bytes)?;
        assert!(
            matches!(recover(&f.base), Err(InstallError::InvalidState(_))),
            "{pointer}"
        );
        assert_eq!(fs::read(&journal)?, bytes);
        assert_eq!(fs::read_to_string(&other)?, "local changes");
        assert_eq!(
            fs::read_to_string(first.destinations[0].join("SKILL.md"))?,
            "second"
        );
        assert_eq!(
            fs::read_to_string(second.backups[0].join("SKILL.md"))?,
            "first"
        );
    }
    fs::write(&journal, b"{")?;
    assert!(matches!(
        recover(&f.base),
        Err(InstallError::InvalidState(_))
    ));
    // A completed transaction may have a receipt already, but only an exact match is safe.
    fs::write(&journal, serde_json::to_vec_pretty(&record)?)?;
    let pending = recover(&f.base)?.ok_or("missing pending transaction")?;
    assert!(pending.committed && pending.cleanup_pending);
    assert_eq!(pending.journal.as_ref(), Some(&journal));
    assert!(pending.receipt.is_none());
    assert_eq!(fs::read(&journal)?, serde_json::to_vec_pretty(&record)?);
    fs::copy(&receipt, &journal)?;
    assert!(recover(&f.base)?.is_some());
    assert!(!journal.exists());
    Ok(())
}

#[test]
fn prepared_install_recovers_when_only_the_old_directory_has_moved() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    install(f.options(Agent::Claude, Scope::Project, false))?;
    fs::write(f.source.join("SKILL.md"), b"new")?;
    let installed = install(f.options(Agent::Claude, Scope::Project, true))?;
    let receipt = installed.receipt.ok_or("receipt")?;
    let mut record: Value = serde_json::from_slice(&fs::read(&receipt)?)?;
    let stage = f.base.join(
        record["participants"][0]["stage"]
            .as_str()
            .ok_or("missing stage")?,
    );
    record["phase"] = json!("prepared");
    fs::remove_file(receipt)?;
    fs::rename(&installed.destinations[0], &stage)?;
    fs::write(f.state().join("journal.json"), serde_json::to_vec(&record)?)?;
    let restored = recover(&f.base)?.ok_or("missing recovery")?;
    assert!(!restored.committed);
    assert_eq!(
        fs::read(installed.destinations[0].join("SKILL.md"))?,
        b"first"
    );
    assert!(recover(&f.base)?.is_none());
    Ok(())
}

#[test]
fn rolled_back_status_ignores_later_install_of_unrelated_participant() -> Result<(), Box<dyn Error>>
{
    for (absent, reinstalled) in [
        (Agent::Claude, Agent::Kiro),
        (Agent::Opencode, Agent::Antigravity),
    ] {
        let f = Fixture::new()?;
        let scope = Scope::Project;
        for agent in [absent, reinstalled] {
            fs::create_dir(f.base.join(agent.home(scope).ok_or("missing home")?))?;
        }
        let installed = install(f.options(Agent::All, scope, false))?;
        let receipt = installed.receipt.ok_or("missing receipt")?;
        let mut record: Value = serde_json::from_slice(&fs::read(&receipt)?)?;
        record["phase"] = json!("prepared");
        fs::remove_file(&receipt)?;
        fs::write(f.state().join("journal.json"), serde_json::to_vec(&record)?)?;
        assert!(!recover(&f.base)?.ok_or("missing recovery")?.committed);
        assert_eq!(inspect(&f.base, absent, scope).status, Status::Absent);
        assert_eq!(inspect(&f.base, reinstalled, scope).status, Status::Absent);

        let later = install(f.options(reinstalled, scope, false))?;
        order_status_receipts(&receipt, &later.receipt.ok_or("missing receipt")?)?;
        assert_eq!(fs::read(later.destinations[0].join("SKILL.md"))?, b"first");
        assert_eq!(
            inspect(&f.base, reinstalled, scope).status,
            Status::Committed
        );
        let before = recovery_snapshot(&f.base)?;
        assert_eq!(inspect(&f.base, absent, scope).status, Status::Absent);
        assert_eq!(recovery_snapshot(&f.base)?, before);

        let stage = record["participants"][0]["stage"]
            .as_str()
            .ok_or("missing stage")?;
        fs::write(f.base.join(stage).join("SKILL.md"), b"changed")?;
        assert_eq!(inspect(&f.base, absent, scope).status, Status::Conflict);
        assert_eq!(
            inspect(&f.base, reinstalled, scope).status,
            Status::Committed
        );
    }
    Ok(())
}

#[test]
fn invalid_binary_sources_and_damaged_managed_markers_refuse_before_promotion()
-> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let bin = f.base.join("release");
    let options = || f.options(Agent::Codex, Scope::Project, false);
    assert!(install_with_bin(options(), Some(&bin)).is_err());
    fs::create_dir(&bin)?;
    assert!(install_with_bin(options(), Some(&bin)).is_err());
    let source = bin.join("revayat-novel.exe");
    for bytes in [&b"M"[..], b"not a binary", b"\x7fELF"] {
        fs::write(&source, bytes)?;
        assert!(matches!(
            install_with_bin(options(), Some(&bin)),
            Err(InstallError::Payload(_))
        ));
    }
    assert!(!f.base.join(".codex/skills/revayat-novel").exists());
    let pointer = f.base.join("AGENTS.md");
    for bad in [
        &b"<!-- BEGIN revayat-novel -->\n"[..],
        b"\xff\xfe",
        b"<!-- END revayat-novel -->",
    ] {
        fs::write(&pointer, bad)?;
        assert!(matches!(
            install(f.options(Agent::Opencode, Scope::Project, true)),
            Err(InstallError::Conflict(_))
        ));
        assert_eq!(fs::read(&pointer)?, bad);
    }
    for args in [
        vec!["--path"],
        vec!["--agent", "--force"],
        vec!["--scope", "other"],
        vec!["--unknown"],
    ] {
        let raw: Vec<_> = args.into_iter().map(String::from).collect();
        assert!(matches!(
            run(&raw, &f.base, &f.base, &f.source),
            Err(InstallError::Arguments(_))
        ));
    }
    Ok(())
}

#[test]
fn pointer_preserves_utf8_bom_surrounding_prose_and_line_endings() -> Result<(), Box<dyn Error>> {
    let f = Fixture::new()?;
    let path = f.base.join("AGENTS.md");
    let head = "\u{feff}# Local notes\r\n\r\n";
    let tail = "\r\nAfter the plugin.\r\n";
    fs::write(
        &path,
        format!(
            "{head}<!-- BEGIN revayat-novel -->\r\nstale pointer\r\n<!-- END revayat-novel -->{tail}"
        ),
    )?;
    install(f.options(Agent::Opencode, Scope::Project, false))?;
    let updated = fs::read_to_string(&path)?;
    assert!(updated.starts_with(head) && updated.ends_with(tail));
    assert!(updated.contains(".opencode/skills/revayat-novel/SKILL.md"));
    assert!(!updated.contains("stale pointer"));
    assert!(!updated.replace("\r\n", "").contains('\n'));
    install(f.options(Agent::Antigravity, Scope::Project, false))?;
    let both = fs::read_to_string(path)?;
    assert_eq!(both.matches("<!-- BEGIN revayat-novel -->").count(), 1);
    assert!(both.contains(".agents/skills/revayat-novel/SKILL.md"));
    assert!(both.contains(".opencode/skills/revayat-novel/SKILL.md"));
    Ok(())
}
