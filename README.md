<p align="center"><img src="crates/revayat-cli/assets/Logo.png" width="240" alt="Revayat Novel"></p>

<h1 align="center">Revayat Novel · روایت</h1>

<div align="center">

[![CI](https://img.shields.io/github/actions/workflow/status/KiaroSama/Revayat-Novel-Skill/ci.yml?style=flat-square&label=CI)](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/ci.yml)
[![Workspace function coverage](https://kiarosama.github.io/Revayat-Novel-Skill/coverage.svg)](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/ci.yml)
[![Gitleaks](https://img.shields.io/github/actions/workflow/status/KiaroSama/Revayat-Novel-Skill/gitleaks.yml?style=flat-square&label=Gitleaks)](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/gitleaks.yml)
[![License](https://img.shields.io/github/license/KiaroSama/Revayat-Novel-Skill?style=flat-square&color=4f46e5)](LICENSE)
[![Latest Git tag](https://img.shields.io/github/v/tag/KiaroSama/Revayat-Novel-Skill?style=flat-square&color=7c3aed&label=Version)](https://github.com/KiaroSama/Revayat-Novel-Skill/tags)
[![Rust 1.101.0](https://img.shields.io/badge/Rust-1.101.0-8b5cf6?style=flat-square)](#installation)
[![64-bit Windows and Linux](https://img.shields.io/badge/Platform-Windows%20%7C%20Linux%20%2864--bit%29-0891b2?style=flat-square)](#installation)
[![Plugin formats](https://img.shields.io/badge/Plugins-multi--host-0284c7?style=flat-square)](#plugin-formats)
[![Bundled Vazirmatn v33.003](https://img.shields.io/badge/Font-Vazirmatn%20v33.003-059669?style=flat-square)](#vazirmatn-font)
[![Six-stage multi-agent workflow](https://img.shields.io/badge/Workflow-6--stage%20multi--agent-d97706?style=flat-square)](#six-stage-workflow)
[![Repository size](https://img.shields.io/github/repo-size/KiaroSama/Revayat-Novel-Skill?style=flat-square&color=ca8a04)](#repository-layout)
[![Pure Rust](https://img.shields.io/badge/Built%20with-Pure%20Rust-ea580c?style=flat-square)](#architecture)
[![Seven bundled skills](https://img.shields.io/badge/Skills-7%20bundled-65a30d?style=flat-square)](skills/README.md)
[![Support donations](https://img.shields.io/badge/Support-donations-d04a9a)](#donate)

</div>

**Translate a whole book into Persian and get an editable Word file a publisher can work from.**

Revayat Novel is an agent skill for PDF, EPUB, DOCX, plain text, and web novels. It
handles scanned pages, keeps illustrations at their original size where the source
specifies it, and gives the translator a shared glossary so names stay consistent
across chapters. Import one web chapter by URL, a directory of saved HTML
chapters, or a prepared EPUB. The [web intake guide](skills/revayat-novel/references/web-novels.md)
explains how to retain snapshots and resume a run.

<div align="right"><a href="README.fa.md">فارسی</a></div>

## Installation

Build or install the native `revayat-novel` binary for 64-bit Windows or Linux
(x64 or arm64). Install the binary separately from the plugin. If a signed
package for your target is
available on [Releases](https://github.com/KiaroSama/Revayat-Novel-Skill/releases),
use that package and follow its notes. To build from this checkout, use Rust
`1.101.0` through [rustup](https://rustup.rs/). Use a native linker on Linux
and Visual Studio Build Tools with the C++ workload and Windows SDK on Windows.
Install a C/C++ toolchain and CMake if needed to build the locked TLS dependencies.

Linux, from the repository root:

```bash
cargo build --release --locked --bin revayat-novel
install -Dm755 target/release/revayat-novel bin/revayat-novel
./bin/revayat-novel doctor --json
./bin/revayat-novel install --agent claude --scope project --path "/path/to/project"
```

Windows, from the repository root in PowerShell 7:

```powershell
cargo build --release --locked --bin revayat-novel
New-Item -ItemType Directory -Force bin | Out-Null
Copy-Item target/release/revayat-novel.exe bin
.\bin\revayat-novel.exe doctor --json
.\bin\revayat-novel.exe install --agent claude --scope project --path 'C:\work\my project'
```

Use an existing project directory. The installer supports `claude`, `kiro`,
`codex`, `cursor`, `cline`, `hermes`, `opencode`, and `antigravity`.
`--agent all` only installs into agent homes that already exist. Use
`--scope user` for your user profile and `--status` with the same selection to
check the installation. The installer stages the book skill, fonts and binary,
and keeps backups when replacing an installation with `--force`. Add the
appropriate `bin/` directory to `PATH` if your agent cannot find `revayat-novel`.

`doctor --json` reports the native build target, fonts, manifests, and optional
tools it can find. Run `revayat-novel doctor --verify-package --root .` in the
repository to check the bundled font bytes, guides and host manifests. A
failed integrity check returns a nonzero exit code. Optional tools can be absent.

Install Tesseract with English (`eng`) and Persian (`fas`)
language packs for OCR as needed. LibreOffice (`soffice`) or Microsoft Word on
Windows is needed to render Word documents for visual review. The CLI checks
fixed LibreOffice install paths in platform order. On Linux, it checks
`/usr/bin`, `/bin`, then the package directories under `/usr/lib` and
`/usr/lib64`. On Windows, it checks `C:\Program Files` before
`C:\Program Files (x86)`. On macOS, it checks `/Applications`.
Custom and portable LibreOffice installations outside those locations require a
supported system install for this renderer. The core CLI runs without external
renderers.

## CPU and GPU processing

CPU is the default. It skips GPU initialization. Add `--device gpu` to offload
color detection, cleanup of scanned pages and alpha compositing during visual QA.
Windows supports Vulkan or DirectX 12. Linux uses Vulkan. A missing hardware
adapter or a failed dispatch falls back to CPU and reports the reason on stderr.
OCR, document parsing, Word layout and language review use separate tools.
This setting only controls computation inside Revayat Novel.

Version 3.8.0 ships with an open [Snyk advisory for naga](https://security.snyk.io/vuln/SNYK-RUST-NAGA-7251687)
through wgpu. Snyk lists no fixed version.
[NIST](https://nvd.nist.gov/vuln/detail/CVE-2024-36761) lists versions before 25.0.0.
Both locked packages are at 31.0.1. The GPU path compiles only the
bundled `scan.wgsl`. Pages supply pixels and cannot select a shader. The
`embedded_shader_is_the_only_scan_program` test checks the call and the shader
bytes. Keep the default CPU mode to skip this path.

    revayat-novel --device cpu clean-scan survey page.png
    revayat-novel --device gpu clean-scan run page.png --out clean.png

### Scan a batch of pages

    revayat-novel clean-scan batch scans --mode survey --json
    revayat-novel clean-scan batch page01.png page02.jpg --mode preview --out previews
    revayat-novel --device gpu clean-scan batch scans --out cleaned --json

Use a new output directory for cleanup or preview. The default mode is `run`.
The command processes one page at a time and initializes the selected device once.
Files keep their argument order. Each folder contributes its immediate images in
filename order. An unreadable page gets an error and keeps its number. Later
pages still run. Check the exit status and the [per-page report](skills/revayat-novel/references/watermarks.md#batch-scanning)
before using the output.

A PDF project keeps a private copy of its source and per-page evidence.
Run `pages render WORK PAGE` after preview and before review. Keep the work
directory private. See [editorial review](docs/editorial.md) for evidence formats.

## Plugin formats

| Host or format | Metadata |
| --- | --- |
| Claude Code | [Plugin](.claude-plugin/plugin.json), [marketplace](.claude-plugin/marketplace.json) |
| Codex | [Plugin](.codex-plugin/plugin.json), [marketplace](.agents/plugins/marketplace.json) |
| Cursor | [Plugin](.cursor-plugin/plugin.json), [marketplace](.cursor-plugin/marketplace.json) |
| Antigravity | [Plugin](.antigravity-plugin/plugin.json) |
| Agent Plugins | [Standard manifest](plugin.json) |
| Copilot, Devin, Kimi | [Copilot](.copilot-plugin/plugin.json), [Devin](.devin-plugin/plugin.json), [Kimi](.kimi-plugin/plugin.json) |
| Gemini CLI, Muse | [Gemini](gemini-extension.json), [Muse](.muse-plugin/plugin.json), [marketplace](.muse-plugin/marketplace.json) |
| Hermes, OpenCode, Pi | [Hermes](.hermes-plugin/INSTALL.md), [OpenCode](.opencode/INSTALL.md), [Pi](.pi/extensions/INSTALL.md) |

The doctor command checks package files. Confirm discovery in your installed host
before using a real book. CI measures workspace function coverage on Linux x64
and requires more than 85%.

In Claude Code, add the marketplace and install the plugin:

```text
/plugin marketplace add KiaroSama/Revayat-Novel-Skill
/plugin install revayat-novel@revayat-novel-skill
```

Use `/revayat-novel:translate-book` to start, `/revayat-novel:revayat-novel-resume`
to resume, and `/revayat-novel:revayat-novel-qa` to check a candidate. Persian
drafting and independent fluency review use all four `persian`, `persian-writing`, `avoid-ai-writing`, and `ux-writing`.
The standalone book skill includes all four full local guides. See [Bundled
skills](skills/README.md) for the full Persian, English, and Russian inventory.

## Vazirmatn font

The [Vazirmatn v33.003 bundle](skills/revayat-novel/assets/fonts/vazirmatn/) contains
Regular, Bold, Medium and Light under the [SIL Open Font License](skills/revayat-novel/assets/fonts/vazirmatn/OFL.txt).
The Word builder uses Vazirmatn for Persian text and includes the font in the
package. Use render QA to check what the actual viewer drew. Document XML alone
cannot prove the viewer used the embedded font or kept the intended layout.

## Six-stage workflow

Give the agent the source and an output path, for example: “Translate
`book.epub` into Persian and deliver an editable Word document at `edition.docx`.”
Use a separate work directory per book. The
[full workflow](skills/revayat-novel/references/multi-agent-workflow.md) gives
stage inputs, review roles, and sign-off criteria.

1. **Initial translation:** Inspect the edition, then extract or import it. Read
   all four required writing guides before drafting. Write natural Persian that preserves
   the narrator's register and each speaker's voice. Look up names, titles, and
   specialist terms using live publisher, author, or field-specific sources.
   Record spelling decisions and source URLs in the glossary. Keep unpublished
   manuscript text out of public queries.
2. **Typesetting and layout:** Merge accepted worksheets and build an RTL DOCX.
   Keep source dimensions where defined, original image bytes and aspect ratios,
   real Word footnotes and a clickable table of contents.
3. **Independent review:** Check source meaning and Persian fluency separately.
   Read all four required writing guides before the fluency pass.
   Send all findings to the coordinator before making edits. If a second reviewer
   is unavailable, disclose that the review was a separate pass by the same agent.
4. **Apply edits:** Merge corrected replies, keep locked terminology and inline
   emphasis, and rebuild the candidate. Recheck approvals for the changed revision.
5. **Re-check the file:** Run book, document, and render checks on the same
   candidate. Collect the results, fix issues together, and rerun affected checks.
6. **Final review and delivery:** Deliver only against the completed sign-off for
   the current revision. Include the Word file and the workflow log.

Parallel work is optional and requires your approval. `batch plan-shards` splits
one book into independent assignments and `batch merge-shards` reunites replies.
`batch plan-books` makes a bulk plan with separate work directories and outputs.
Run all six stages per book. One coordinator owns the glossary, shared book,
merges, and log, even when several agents translate or review.

In mixed-direction Persian text, `RLI` (`U+2067`) and `PDI` (`U+2069`) isolate a
Persian line that starts with English. Prefix that line with `RLM` (`U+200F`) in
plain text or automatic direction. Word uses paragraph RTL, logical start
alignment and complex-script fonts; reversing strings would corrupt the text.

### Review dialogue and inner speech

Run `revayat-novel speech-review view work` to follow a quotation across
paragraphs or inspect an italic passage. A reviewer decides whether each
passage is speech, thought, narration, a title or still unclear. The
[review file and commands](docs/decisions/speech-review.md#decision) keep
those choices separate from the manuscript. After an edit, generate a fresh
view. Unmarked speech still needs a human reading.

### Prepare a reading edition

Use the `revision` from `revayat-novel qa check work --json` to identify the
book under review. A draft can have a revision while sign-off is incomplete.

- Use `build --font-profile` to apply the [seven font roles](docs/decisions/font-profile.md#decision) from `work/font-profile.json`. Inspect the rendered pages for substituted fonts, joined letters and clipping.
- Use `build --illustration-profile` for [reviewed lettering](docs/decisions/illustration-profile.md#decision). Supply a lossless PNG and a mask for each edited placement. The original stays in the package. A changed pixel outside the mask invalidates the edit.
- To deliver a separate reading PDF, use `edition-pdf prepare`, `record` and `check` with the approved Word document. Check the actual link destinations and page images. Word-only delivery needs no separate PDF approval.

## CLI examples

With `revayat-novel` on `PATH`, these are individual format and QA steps. They
assume that the agent has completed the translation and review steps between
extraction and the final build. Use `<command> --help` for supported options.

```text
revayat-novel extract "book.epub" --out "work/book"
revayat-novel web-import "https://example.org/novel/chapter-01" --out "work/web-book"
revayat-novel build "work/book" --out "output/edition.docx"
revayat-novel doc-qa check --help
revayat-novel persian-lint --check --style "excerpt.txt"
revayat-novel eval-score --answers "evaluation-answers.json"
```

Pass a single `.txt` or `.md` file to import UTF-8 plain text. Markdown
characters are literal on this route. For a directory, save chapters as
`.html` or `.htm` and use names such as `01.html` and `02.html` to establish
lexical order.

## Logs and limits

Keep work files in private storage or a dedicated folder outside your
checkout. A new work folder created by intake inside a Git checkout gets a
local ignore file. Check any preexisting work folder, separately placed logs,
and render directories before staging. Keep original sources and review files
out of version control.

The coordinator writes a UTF-8 `translation_YYYY-MM-DD_HH-mm-ss_UTC.log` beside
the Word file. Record intake, changes, refusal reasons, review results, and the
output revision. For per-command logs, pass `--log-dir <work>`; the binary writes
them under `<work>/logs/`. Preserve the workflow log and work directory for
resuming, and redact logs before sharing them. See
[preservation and logging](skills/revayat-novel/references/preservation-and-logging.md).

Ask before lengthy OCR or a book over roughly 200,000 source characters. OCR
coverage does not prove recognition accuracy. Reflowable sources may not define
fixed page geometry. Stop when extraction misses source material or when review
or rendering coverage is unknown. The [evaluation cases](evaluation/cases.json)
and [offline sandbox](tests/sandbox/README.md) are finite checks, not literary
certification or a complete security audit.

## Architecture

The CLI and workspace are written in Rust. `book.json` is the authoritative
intermediate representation. A locked, validated write applies accepted replies
and preserves recovery evidence. The DOCX writer consumes the book and its
assets; the QA tools inspect package structure and bind review evidence to a
specific revision. Optional local programs cover OCR and Word rendering.

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/` | CLI, book contracts, ingestion, Persian text, OOXML, pipeline, installer, and evaluation |
| `bin/` | Staged executable (`revayat-novel.exe` on Windows, `revayat-novel` on Linux) |
| [`skills/`](skills/README.md) | Book workflow, bundled writing skills and font assets |
| [`commands/`](commands/) | Claude Code commands |
| [`evaluation/`](evaluation/) | Recorded translation cases and review protocol |
| [`.github/workflows/`](.github/workflows/) | Rust CI, dependency and secret checks, and offline sandbox |

The original orchestration draws on [deusyu/translate-book](https://github.com/deusyu/translate-book).
The book representation follows the layout-preservation idea in [BabelDOC](https://github.com/funstory-ai/BabelDOC).

## Releases and tags

After pushing, dispatch both [CI](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/ci.yml)
and [Sandbox validation](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/workflows/sandbox-validation.yml)
on the pushed branch. Check that both runs and the automatic Gitleaks scan
passed for the exact commit before releasing from `main`.

The live Version badge follows [Git tags](https://github.com/KiaroSama/Revayat-Novel-Skill/tags). Download packages from [GitHub Releases](https://github.com/KiaroSama/Revayat-Novel-Skill/releases).

The release workflow signs binaries in the protected `revayat-novel-signing` GitHub Actions environment. During publication, it creates the supplied version tag at the build commit SHA if the tag is missing. An existing tag must point to that same commit.

The [signature verification instructions](docs/signing/README.md) cover Windows Authenticode, Linux Ed25519, `SHA256SUMS.txt` checksums, and the GitHub build provenance attestation.

Windows x64 benchmarks (median of five runs per command):

| Command | v2.0.0 (Python) | v3.0.0 (pure Rust) | Change |
| --- | --- | --- | --- |
| `doctor --json` | 2194.1 ms / 137.0 MB RAM | 42.3 ms / 6.3 MB RAM | 98.1% faster, 95.4% less RAM |
| `persian-lint` (500 lines) | 160.9 ms / 18.1 MB RAM | 59.2 ms / 7.6 MB RAM | 63.2% faster, 57.9% less RAM |
| `chunk build` (sample book) | 255.0 ms / 24.1 MB RAM | 41.1 ms / 7.5 MB RAM | 83.9% faster, 68.8% less RAM |
| `persian-lookup` (200 lines) | 142.5 ms / 14.7 MB RAM | 184.7 ms / 8.1 MB RAM | 29.7% slower, 45.3% less RAM |
| Standalone footprint | 238 Python and shell scripts (2.5 MB), plus the Python runtime and virtual environment | 1 native binary (22.4 MB), 0 Python dependencies | |

## Author

[Kiaro Sama](https://github.com/KiaroSama) · [Kiaro.Sama.Dev@gmail.com](mailto:Kiaro.Sama.Dev@gmail.com)

## License

Copyright Kiaro Sama. Revayat Novel is licensed under [GPL-3.0-or-later](LICENSE).

## Donate

If this project helps you, donations are appreciated.

| Currency | Network | Address |
| --- | --- | --- |
| Bitcoin (BTC) | Bitcoin | `bc1qmth5m03pu5hujw5xw5jmywam3jj3sqwqupesdt` |
| USDT, BNB, USDC, etc. | BEP20 | `0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef` |
| USDT, TRX, USDC, etc. | TRC20 | `TWBA3xFTqgZAeAYMxqo85xWnzvty3DcAhw` |
| Ethereum (ETH) | ERC20 | `0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef` |
| TON | TON | `UQCN8Umo_OfOWqImZetQsrNStPcmLkMAKajFyiCOhso23NDb` |
| Litecoin (LTC) | LTC | `ltc1qntqnnrunadurnw4cshv3qgspywrueyyeyngwuy` |
| Solana (SOL) | Solana | `7B2wkczUjmkDhETwQuknBL8sUsbuV7nErxc317TmQuwR` |
| Polygon (POL) | Polygon | `0x0Bd0BA443a8B9cf15922bf7f0Bb0a4b495fD06Ef` |
