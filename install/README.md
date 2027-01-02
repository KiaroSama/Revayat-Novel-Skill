# Installing Revayat Novel

Revayat Novel 3.8.0 ships a single native Rust CLI (`revayat-novel`) with a built-in recoverable installer (`crates/revayat-installer`). You do not need Python, pip, PowerShell scripts, or Bash wrappers.

## Install into an agent

Run from the repository root (or pass `--payload <path-to-skills/revayat-novel>`):

```powershell
.\bin\revayat-novel.exe install --agent claude --scope user
```

```bash
./bin/revayat-novel install --agent codex --scope project
```

Supported `--agent` values: `claude`, `kiro`, `codex`, `cursor`, `cline`, `hermes`, `opencode`, `antigravity`, and `all`.

Supported `--scope` values: `user` and `project`. Use `--scope project --path <dir>` to select an explicit base directory for installation or status. Relative paths resolve from the current project. Use `--force` to replace an existing install atomically and `--status` to inspect installed state without writing files.

After a rollback, a status check for one agent considers that agent’s files and any shared pointer it still owns. Installing a different agent later does not change the status of an absent target.

Status checks read up to 1,000 installer receipts. The limit counts only receipt files. If the report gives `receipt-history-capacity`, its receipt count is a lower bound. List `receipt-*.json` in `.revayat-novel-installer` beneath the selected base directory to inventory the retained history. Keep the receipts and their backup directories for recovery.

The standalone book skill includes all four required [writing
guides](../skills/revayat-novel/references/writing-voice.md) through its own
`references/editorial-skills/` full local static guides. Plugin installs also expose the full
`persian`, `persian-writing`, `avoid-ai-writing`, and `ux-writing` skills.

## Recovery and safety guarantees

- Every install acquires an OS-level lock (`fs2`) and writes a versioned install journal before touching destination files.
- Re-running after an interrupted install recovers cleanly from the backup directory.
- Git-tracked `AGENTS.md` files are never overwritten; the installer refuses rather than clobbering tracked workspace files.
- [payload.txt](../crates/revayat-installer/payload.txt) lists the skill files copied alongside the `revayat-novel` binary, including the writing guides and the bundled Vazirmatn v33.003 font pack.
