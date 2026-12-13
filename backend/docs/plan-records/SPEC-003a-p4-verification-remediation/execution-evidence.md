# SPEC-003a p4 execution evidence

- **Execution date** 2026-12-10
- **Scope** [Audited remediation tasks](00_OVERVIEW.md) and [initial verifier findings](../SPEC-003a/SPEC-003a-VERIFICATION-REPORT.md)

| Task | Red or baseline | Green evidence |
| --- | --- | --- |
| 01 | Canonical JSON and field digest golden passed with 1.0.154. The patched-version assertion failed on the old lock. | The same golden and the new lock assertion passed with `serde_json` 1.0.157. The locked workspace passed 378 tests, with 89 D1 cases ignored by the default run. Engine A passed 32 tests, including the comparison of all 1,211 vectors. Rustfmt, host and wasm32 Clippy and `make check` passed. |
| 02 | The exact version assertion failed on the old `^4.0.0` manifest. | Clean `npm ci` installed Wrangler 4.172.1, Miniflare 5.20261207.1 and ws 8.23.1. The canonical replay test and legacy client SQL test each passed, along with rustfmt, host Clippy and `make check`. |
| 03 | The CLI stdout assertion failed on raw formatting controls in the synthetic release. | Both local preview tests passed. The CLI emitted visible Unicode escapes in the baseline, verdict and advice output, preserved Thai text and stored bytes, and retained the incomplete-draft result. Rustfmt and strict crate Clippy passed. |
| 04 | The rollback test failed when the old implementation accepted a target with a damaged chunk. | Four library D1 tests passed. The store rejected the corrupt target and the prior active ID, generation and payload remained available. Other rollback and atomic write cases passed. Rustfmt and strict crate Clippy passed. |
| 05 | Test-only change for behavior already implemented. | Four workflow D1 tests passed. Confirmation of a published release left the prior evidence and generation intact. A and B retained their distinct score traces after activation and rollback. Rustfmt and strict crate Clippy passed. |
| 06 | Documentation and final regression. | All 15 local documentation links resolved. The locked workspace suite passed 378 tests. Rustfmt, host and wasm32 Clippy and `git diff --check` passed. The serial D1 component runs covered all 89 cases. The final `make test` and `make check` both passed. |

## Dependency scan

- **Cargo OSV, 2026-12-10.** Scanned 157 distinct registry package versions. The query returned zero advisories for `serde_json` 1.0.157. The remaining results matched the [initial verification inventory](../SPEC-003a/SPEC-003a-VERIFICATION-REPORT.md#a06-dependency-inventory). `chrono` 0.4.45 RUSTSEC-2026-0543, `crypto-bigint` 0.5.5 RUSTSEC-2026-0387, `rsa` 0.9.10 GHSA-c38w-74pg-36hr and RUSTSEC-2023-0071, and `url` 2.5.8 RUSTSEC-2026-0592.
- **npm OSV, 2026-12-10.** Scanned all 136 distinct exact npm package versions in the portable lock and found zero advisories. npm 11 warned that `node-domexception` is deprecated and identified packages with install scripts. The install, runtime version checks and local D1 tests passed.

The D1 build refreshed the cached `d1-local` and `seed-build` packages of the temporary Cargo target before the legacy read check so the test loaded fixtures in the active checkout.

## Full local D1 regression

The initial `make -j1 test-d1` process stopped after logging 51 passing admin cases and no test assertion failures. Disk space was 440 MiB when the interruption was detected. After releasing disposable scratch files, the remaining 14 admin cases passed in a serial run that excluded the 51 recorded cases. The complete knowledge suite passed 13 cases, the legacy client read passed one and the migration and seed suite passed 10. All 89 distinct cases passed on Wrangler 4.172.1.
