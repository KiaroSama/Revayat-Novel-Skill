# Changelog

## 3.8.0

- Bundle native `persian`, `persian-writing`, `avoid-ai-writing`, and `ux-writing` skills with full MIT licenses and pinned upstream sources; require all four guides during translation, resume, independent review, and prose edits (7 skills total).
- Merge 17 intake, layout, table, section, illustration, and scan fixes (#41 through #57), covering EPUB covers, facing-page margins, equal-width columns, section page numbering and vertical alignment, table row page-break controls, legacy horizontal merges, direct paragraph page breaks, captioned image grouping, non-regular file rejection, and visible scan color coverage.
- Upgrade the toolchain and workflows to Rust 1.101.0 and `zizmor-action` v0.10.0, format `.hermes-plugin/plugin.yaml` as standard YAML, add `deny.toml` for license and advisory checks, and keep all 15 host manifests synchronized at 3.8.0.
- Cache compiled idiom and glossary `RegexSet` banks across `persian-lookup` calls, replace repeated worksheet Markdown rendering during chunk budgeting with a zero-allocation byte, character, and word counter, and streamline Arabic-letter and kashida normalization passes in `persian-lint`.
- The [naga advisory](https://security.snyk.io/vuln/SNYK-RUST-NAGA-7251687) remains open on Snyk with no fixed version. Locked `naga` and `wgpu` 31.0.1 fall outside the [NIST affected range](https://nvd.nist.gov/vuln/detail/CVE-2024-36761) (`< 25.0.0`), and GPU mode runs only the embedded `scan.wgsl` shader.

## 3.7.0

- Use `clean-scan batch` to survey, clean or preview folders and individual scans in one invocation. The GPU initializes once when selected. CPU remains the default.
- Review ordered results with `--json`. A damaged file leaves a gap in the numbered outputs and the remaining pages continue. The command exits with a failure status if any page failed.
- The [naga advisory](https://security.snyk.io/vuln/SNYK-RUST-NAGA-7251687) remains open. Snyk lists no fixed version. The locked naga and wgpu 31.0.1 are outside the [NIST range](https://nvd.nist.gov/vuln/detail/CVE-2024-36761). GPU mode uses only the embedded scan shader.

## 3.6.1

- Reject a worksheet that drops bold or italic styling from literal text or moves the styling to another word.
- Restore trimmed spacing between worksheet segments without adding spaces inside a literal or a footnote marker.
- Detect duplicate static tables of contents and misplaced title or contents paragraphs during Word review.
- Keep technical literals such as plain URLs out of Persian spelling checks while still flagging the surrounding prose.
- Prefer visible chapters when a page also contains a hidden article. Skip hidden table captions, rows and cells during import.
- Report the state of the requested installation after a rollback, even when a different agent was installed later.
- Verify the offline sandbox with all 13 host manifest groups. Require a stable published release with explicit publication flags before reusing signed files.
- Update the locked versions of cipher and windows-sys for compatible consumers. Keep the [naga advisory](https://security.snyk.io/vuln/SNYK-RUST-NAGA-7251687) visible. The locked versions of naga and wgpu are outside the [affected range listed by NIST](https://nvd.nist.gov/vuln/detail/CVE-2024-36761).

## 3.6.0

- Review speech and inner thoughts with `speech-review view`, `record` and `status`. A changed manuscript invalidates the earlier classifications.
- Apply an optional seven-role Vazirmatn profile. Check the emitted formatting and the fonts used in the rendered PDF before recording approval.
- Choose reviewed lettering for each illustration placement. Check it against a lossless edit mask and keep the original artwork in the Word package.
- Review a reading PDF separately with `edition-pdf prepare`, `record` and `check`. The review follows the approved Word document, page images, navigation and selected profiles.
- Keep the full stem of dotted Word filenames during PDF export. Detect malformed native numbering, missing table merges and changes to image crops.
- Verify OCR transcripts and derived images against the retained source. Keep exploratory MinerU output separate from books ready for page review.
- Keep a recovery record while merging a page. A retry checks both the book and the request before adopting an interrupted write.
- Keep `persian-lint --check` read-only. Refuse conflicting output modes and preserve literal text, links and note references during correction.
- Follow quotations across paragraphs and pages. Validate locked glossary entries before issuing worksheets and count overlapping aliases once.
- Protect completed adjudication records from accidental replacement. Reject malformed evaluation inputs and keep manuscript excerpts out of operational logs.
- Check Word line breaks and reject unsupported containers that would silently lose text. Report the limits of page-image comparisons.
- Verify installed files against their own receipts. Distinguish a full receipt history from damaged state and preserve network paths in installation instructions.
- Add `doctor --verify-package` to check guides, fonts and manifests. Require an exact source commit and verified release files before reusing a published version.
- Retain optional GPU processing with the open [naga advisory](https://security.snyk.io/vuln/SNYK-RUST-NAGA-7251687). Snyk lists no fixed version. A regression test pins the bundled scan shader and checks its call site. CPU remains the default.

## 3.5.2

- Map display type, body text, opening lines and emphasis to their Persian equivalents. Verify the actual fonts in the rendered copy.
- Write spoken dialogue and direct inner speech in conversational Persian. Keep narration in the voice of the book.
- Review translated lettering on the original artwork, including translucent areas, paper texture and optical alignment.

- Require both bundled Persian writing skills for drafting and independent fluency review. Include both local guides in standalone book installations.

## 3.5.1

- Preserve Word sections and default running text. Check each boundary and use the source dimensions for mixed-size PDF pages.
- Include optional glossary, voice and neighboring text in worksheet limits and reject replies when their inputs change.
- Suggest illustration regions on scans. Require review and verify the native image before taking a lossless crop.

## 3.5.0

- Add CPU-only and GPU-assisted scan and render processing. Compare the embedded artwork with an original PNG using `doctor --verify-logo`.
- Bind PDF page jobs to the source, rendered previews and visual evidence. Track physical pages and reviewed OCR selections.
- Preserve literal spans, protect web notes, check document text and image order, and reject incomplete installer payloads.
- Require review coverage for publication, support interrupted editorial writes and check glossary terms against book content.
- Add host packages and standalone guides. Update the Persian and Humanizer skills, Rust 1.100.1 and the Hayro PDF adapter.

## [3.0.0] - 2026-11-25

- Replaced the script-based runtime with one native `revayat-novel` binary for 64-bit Windows and Linux (x64 and arm64), built with Rust 1.100.0. The CLI handles intake, Word output, Persian lint, evaluation, and recoverable installation. OCR and Word rendering still use optional local tools.
- Added Antigravity and Agent Plugins manifests alongside Claude Code, Codex, and Cursor. The plugin bundles Vazirmatn v33.003 and updates the English writing skill to `humanizer` v4.0.0.
- Documented six translation stages, live lookup of names and terminology, optional parallel shards, bulk book plans, and bidirectional isolation for Persian text that starts with English.
- Moved CI and dependency updates to Cargo. Added native installer checks on Linux and Windows and an offline container smoke test.
- The dedicated release workflow (`.github/workflows/release.yml`) covers four 64-bit targets: Windows and Linux on x64 and arm64. The protected `revayat-novel-signing` environment handles Windows Authenticode, Linux Ed25519, and GitHub build provenance. Public verification keys are in [`docs/signing/`](docs/signing/).
- Updated all five plugin manifests to match their live schemas: Agent Plugins 1.0.0, Antigravity v1, Claude, Codex, and Cursor. The metadata includes `author.email` and Codex's `authentication: NONE`.
- `doctor` and OCR commands automatically find the Windows `Tesseract-OCR` installation path.

## 2.0.0

- The plugin includes Persian, English, and Russian writing skills. Revayat Novel still produces Persian books and selects voice guidance by the language of the editable passage.
- Python 3.11 is now the minimum for the installers and book workflow. Upgrade from Python 3.10 before updating the skill. The new minimum lets the project require Pillow 13 and its image-decoder fixes.
- Run the project validation workflows manually. Dedicated security checks still run on their own events.
