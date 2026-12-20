# Revayat Novel

A book translation workflow producing reviewed Persian editions while preserving
source structure, illustrations and traceable decisions.

The Rust `1.100.1` workspace (`crates/*`) provides the native CLI at
`bin/revayat-novel.exe` on Windows or `bin/revayat-novel` on Linux. The skill ships
in native manifests and standalone packages with Vazirmatn v33.003 and three editorial companions,
including `humanizer` v5.0.2. See [repository guidance](AGENTS.md) for crate owners.

## Language

**Book**: An ordered work with source content, translation and publication structure.

**Chapter**: A narrative division whose identity and order survive import and translation.

**Worksheet**: One bounded request to translate identified source units with shared context.

**Review event**: One submitted response to one particular review request, counted once.

**Native document capability**: A book-processing procedure available from Revayat Novel's own
installed payload, independent of another skill installation.

**Workflow log**: The using agent's persistent record of observable translation work,
stored beside the translated deliverable. Avoid: global agent log, private reasoning.

**Authored structure**: Source-declared table topology and ordered control-only layout events, independent of translatable prose units. Missing legacy topology is not reconstructed by guessing.

**OCR coverage proof**: Source/output-bound page inventory and mapping evidence, distinct from recognition accuracy or literary approval. Unknown coverage cannot authorize delivery.

**Source snapshot**: The retained original chapter bytes and assets used for one import.
It proves what was imported, not that a remote website has remained unchanged.

**Translation coordinator**: The using agent that owns shared terminology, book
changes, review decisions and the workflow log when workers run in parallel.

**Worker assignment**: An exclusive set of worksheet/review replies bound to one
stage and source revision; it grants no authority to change the shared book.

**Installation plan**: The complete selected set of skill destinations and instruction
changes accepted together before any existing installation is replaced.

**Owned pointer region**: The one explicitly delimited instruction section maintained
by Revayat Novel; surrounding instructions belong to the user.

**Retained backup**: An unchanged previous installation or instruction file kept for
recovery and owner inspection, not automatically discarded after replacement.

**Committed receipt**: A record that the entire installation plan was published;
unfinished receipt housekeeping does not mean that publication was rolled back.

**Recovery conflict**: A persisted or current state that differs from both recorded
states, requiring preservation and explicit resolution rather than guessed recovery.

**Six-stage workflow**: Initial translation, typesetting and layout, independent review,
application of edits, re-check and repairs, then final review and delivery. Each book
completes all stages whether one agent or a team does the work.

**Shard**: Independent worksheet or review assignments for one book and revision.
The coordinator combines replies before applying them to the book.

**Offline smoke**: The fixed `doctor`, Persian lint and evaluation cases run in a
non-root, read-only container with networking disabled. This is a CLI check with
known inputs, not a complete security audit.
