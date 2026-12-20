# Installing Revayat Novel

Revayat Novel 3.5.2 ships a single native Rust CLI (`revayat-novel`) with a built-in recoverable installer (`crates/revayat-installer`). You do not need Python, pip, PowerShell scripts, or Bash wrappers.

## Install into an agent

Run from the repository root (or pass `--payload <path-to-skills/revayat-novel>`):

```powershell
.\bin\revayat-novel.exe install --agent claude --scope user
```

```bash
./bin/revayat-novel install --agent codex --scope project
```

Supported `--agent` values: `claude`, `kiro`, `codex`, `cursor`, `cline`, `hermes`, `opencode`, `antigravity`, and `all`.

Supported `--scope` values: `user` and `project`. Pass `--path <dir>` to override the base directory, `--force` to replace an existing install atomically, and `--status` to inspect installed state without writing files.

The standalone book skill includes both required [Persian
guides](../skills/revayat-novel/references/writing-voice.md) in its own
`references/writing-voice.md`. Plugin installs also expose the full
`persian` and `persian-writing` skills.

## Recovery and safety guarantees

- Every install acquires an OS-level lock (`fs2`) and writes a versioned install journal before touching destination files.
- Re-running after an interrupted install recovers cleanly from the backup directory.
- Git-tracked `AGENTS.md` files are never overwritten; the installer refuses rather than clobbering tracked workspace files.
- [payload.txt](../crates/revayat-installer/payload.txt) lists the 26 skill files copied alongside the `revayat-novel` binary, including the writing guides and the bundled Vazirmatn v33.003 font pack.
