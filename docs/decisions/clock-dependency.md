# Runtime clock dependency

Proposal recorded 2026-12-21 against `51fc1f8d541451d91cad9be7b5c8da4bb007a6f5` and the dependency graph after trimming unused direct edges.

## Evidence

The locked normal-edge tree for all targets shows `revayat-core` as the only direct workspace consumer of `chrono` 0.4.46. The ingest crate also reaches it through `lopdf` 0.48.0. The core stores `DateTime<Utc>` in workflow records and uses UTC for the log filename and log entries. The existing UTC test checks fresh filenames and exact formatting at the Unix epoch. [Record type](../../crates/revayat-core/src/runstate.rs), [Log implementation](../../crates/revayat-core/src/runlog.rs), [UTC control](../../crates/revayat-core/tests/workflow.rs)

The local RustSec audit returned zero vulnerabilities and reported the current RUSTSEC-2026-0543 maintenance notice. The advisory lists zero patched versions. The released alternative `time` 0.3.55 uses the MIT or Apache-2.0 license and declares Rust 1.88.0. [RustSec advisory](https://rustsec.org/advisories/RUSTSEC-2026-0543.html), [time release metadata](https://crates.io/crates/time/0.3.55)

## Alternatives

Retain `chrono` to preserve the current UTC values, serialization and filename grammar. The audit continues to surface the maintenance notice. Moving core to `time` would require a compatibility check on every persisted timestamp format and on filename collision handling. Removing the runtime dependency would also require resolving the `lopdf` path. That migration has no measured cost or hosted result yet.

## Cases

| Input | Outcome | Reason |
| --- | --- | --- |
| Locked all-target normal inverse tree | Shows a direct core consumer and a transitive ingest consumer through `lopdf`. | Migrating core alone would leave an active `chrono` path. |
| Current epoch log control and two log creations | The expected control is exact UTC text and distinct filenames. | The current output and collision behavior are part of the log contract. |
| Historical record with a UTC timestamp, including fractional seconds | A migration would read existing records and preserve timestamp semantics and the supported serialized form. | Changing the stored representation could invalidate older workflow records. |
| UTC date rollover and filename collision | A migration would preserve the UTC-based filename and allocate a new suffix on collision. | Filename generation must keep prior log files intact. |

## Decision

Retain `chrono` and keep the warning visible. A migration requires a plan for both the core and `lopdf` paths, with compatibility tests for historical records and exact filename output.

## Revisit

Recheck the advisory and inverse tree if the lock changes. Reconsider when RustSec reports an actionable vulnerability, `lopdf` can resolve without `chrono`, or the project can demonstrate compatible serialization and filename behavior across the supported targets.
