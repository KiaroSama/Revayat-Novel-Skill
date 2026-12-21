# Clock dependency in the CLI snapshot tests

Proposal recorded 2026-12-21 against `51fc1f8d541451d91cad9be7b5c8da4bb007a6f5` and the dependency graph after trimming unused direct edges.

## Evidence

The locked all-target inverse tree reaches `humantime` 2.4.0 through both `trycmd` 1.2.1 and its dependency `humantime-serde` 1.1.1. The workspace enters both paths through the `revayat-cli` dev dependency on `trycmd`. The corresponding normal-edge tree is empty. The snapshot test reads the fixtures in `tests/cmd/*.toml` and checks the CLI against them. [CLI snapshot test](../../crates/revayat-cli/tests/cli_trycmd.rs), [CLI manifest](../../crates/revayat-cli/Cargo.toml)

The local RustSec audit returned zero vulnerabilities and reported RUSTSEC-2026-0542 as an unmaintained warning. The upstream advisory lists zero patched versions. `trycmd` 1.2.1 was the latest stable release checked and declares dependencies on both `humantime` and `humantime-serde`. [RustSec advisory](https://rustsec.org/advisories/RUSTSEC-2026-0542.html), [trycmd dependency metadata](https://crates.io/api/v1/crates/trycmd/1.2.1/dependencies)

## Alternatives

Keep `trycmd` and retain its snapshots. This preserves existing CLI coverage and leaves the dev warning visible in the audit. A supported update that removes the dependency would be preferable to rewriting the snapshots. A different harness would need to prove equivalent output, exit-code and fixture handling.

## Cases

| Input | Outcome | Reason |
| --- | --- | --- |
| Locked inverse tree with normal, build and dev edges | Shows `trycmd` under the CLI dev dependencies. | Both paths to `humantime` start at the snapshot harness. |
| Locked inverse tree with normal edges only | Empty on all targets. | The runtime workspace graph has zero paths to `humantime`. |
| Existing `cli_trycmd_snapshots` test | The expected control is one pass with the existing snapshots. | A harness change must preserve the CLI contract. |

## Decision

Retain the snapshot harness and keep the advisory visible. The production clock dependency has a separate decision. [Runtime clock](clock-dependency.md)

## Revisit

Recheck both inverse trees when the lock changes. Revisit the harness if a compatible `trycmd` release removes the dependency, RustSec reports a vulnerability affecting test execution, or the crate becomes reachable in the runtime graph.
