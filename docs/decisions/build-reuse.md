# Reusing release binaries for installer smoke tests

Proposal recorded 2026-12-21 against `51fc1f8d541451d91cad9be7b5c8da4bb007a6f5`.

## Evidence

Two successful GitHub-hosted runs used the same commit on 2026-12-20. CI built and checked an unsigned artifact for each of the four native targets with Rust 1.100.1. Its x64 installer jobs each built an additional release binary using the host's default target. Release & Sign ran CI again for validation, then built the four release binaries in separate jobs. Both matrices selected the target explicitly. CI checked the embedded logo, binary version, reported build target and font. The release build checked the logo and version, including the executable icon on Windows. [CI run](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/runs/50684272691), [Release & Sign run](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/runs/50686034946)

| Native target | CI matrix build and stage | CI installer build and smoke | Release validation matrix build and stage | Release validation installer build and smoke | Release build and checks |
| --- | ---: | ---: | ---: | ---: | ---: |
| Linux x64 | 272 s | 212 s | 273 s | 296 s | 271 s |
| Linux arm64 | 188 s | — | 180 s | — | 171 s |
| Windows x64 | 558 s | 560 s | 426 s | 436 s | 424 s |
| Windows arm64 | 371 s | — | 216 s | — | 363 s |

Each number is a hosted step duration from `gh run view <run-id> --json jobs,headSha`. Installer steps combine compilation with checks across eight project targets. Uploading each unsigned CI build took 2–3 seconds. The available runs lack a matched cold and warm sample, installer download time and a separate installer compilation timer. The wide Windows spread makes elapsed time a poor estimate of the savings. [CI jobs](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/runs/50684272691), [Release jobs](https://github.com/KiaroSama/Revayat-Novel-Skill/actions/runs/50686034946)

## Alternatives

Keep compiling inside each installer smoke job. This preserves independent scheduling and avoids an artifact dependency. Each CI invocation spends two additional compilations and tests the installer with locally built bytes.

Have each x64 installer smoke job consume the matching unsigned binary from its own successful CI matrix job. Bind the artifact to the workflow run, source commit, target, version and producer-recorded digest. Restore the executable mode after Linux extraction and verify the staged logo and identity before exercising the original installer checks. This saves two build invocations per CI run and may add queue time while the installer waits for the matrix. An archive transfer, identity checks and a longer wait on a failed upstream leg are additional costs. The separate four-target release build remains the sole source for signing.

## Cases

| Input | Expected outcome | Reason |
| --- | --- | --- |
| Same-run Linux x64 artifact with matching identity and digest | Stage with mode `0755`, pass binary and logo checks, and verify installed bytes across the eight destinations. | The artifact archive may discard the executable bit. The installer must deliver the verified binary. |
| Same-run Windows x64 artifact with matching identity and digest | Pass binary and logo checks and verify the installed hashes across all eight destinations. | Windows uses the corresponding native executable and checks its installed copies. |
| Missing artifact, failed producer, mismatched target, commit, version, run or digest | Fail the installer smoke job before running the binary. | The trust boundary is the producing job in the same workflow run. |
| Any CI artifact presented for signing | Reject it at release handoff. | Signing consumes only the release matrix outputs from the protected release workflow. |
| Same-commit hosted samples with and without a warm cache | Measure compilation, upload, download, installer checks and end-to-end workflow time per target. | Step durations from two successful runs show repeated work. Measuring reuse requires paired cold and warm observations. |

These are proposed acceptance cases. The existing runs establish the current matrix and installer results. Checks against downloaded installer artifacts and warm-cache timing remain pending.

## Decision

Keep the current workflow. The first option to measure is reuse inside CI for the two x64 installer jobs. Keep the native matrix, installer checks and independently built signing inputs in any follow-up.

## Revisit

Reconsider after a hosted comparison on the same commit shows that reuse lowers runner time without materially delaying installer results. Require cold and warm samples for both x64 targets, all eight installer destinations, matching installed bytes, executable permissions and logo checks. Repeat the mismatched identity case and confirm that signing still uses independently built release outputs.
