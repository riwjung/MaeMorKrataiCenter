# SPEC-003a p4 remediation plan audit

- **Audited** 2026-12-10
- **Scope** [User-confirmed remediation estimate](SPEC-003a-REMEDIATION-ESTIMATE.md) and [p4 overview](../SPEC-003a-p4-verification-remediation/00_OVERVIEW.md)
- **Baseline** [Original execution order](SPEC-003a-PLAN-AUDIT.md), [verification report](SPEC-003a-VERIFICATION-REPORT.md) and 14 completed tasks
- **Verdict** ALIGNED

## Findings and fixes

| Area | Finding | Planned fix |
| --- | --- | --- |
| A06 Rust JSON | The existing workspace lock resolves `serde_json` 1.0.154. The audit listed three advisories. | Refresh only that package resolution to 1.0.157. Use the original serializer to anchor the canonical-byte and evidence-digest assertions, then re-run them against the replacement. |
| A06 Wrangler | The old pinned tool uses an affected `ws`, and CI installed an unlocked transitive graph. The legacy harness used `npx` resolution. | Add the exact portable npm lock and use `npm ci`. Both local D1 harnesses call the installed executable. Verify the resolved graph and scan exact lock entries. |
| A03 CLI output | Valid release text can contain characters interpreted as terminal controls. | Encode those scalars at the shared CLI output boundary. Real CLI tests check output bytes for baseline, verdict and advice, including Thai text. |
| A08 rollback | A published header could point to unreadable chunks. | Read and validate the full target before switching. Keep the current active check and guard the transaction with the validated header and expected active selection. |
| Regression coverage | The original workflow exercised editing published content and distinguished releases by wording. | Confirm against the current published revision and compare saved evidence. Give the releases different scores and assert their exact traces through activation and rollback. |
| Standards and operator docs | Some instructions still described `npx` or omitted the host-only crate from the copyable wasm32 Clippy command. | Align installation instructions, CLI behavior, rollback architecture, Makefile test comments and the documented check command with the plan. |

## Execution order

| Order in SPEC-003a | Task | Requirement |
| --- | --- | --- |
| 15 | [p4/01](../SPEC-003a-p4-verification-remediation/01_SHARED_JSON_RESOLUTION.md) | Shared Rust JSON lock and v1 compatibility |
| 16 | [p4/02](../SPEC-003a-p4-verification-remediation/02_LOCAL_WRANGLER_TOOLCHAIN.md) | Locked local Wrangler installation and D1 harnesses |
| 17 | [p4/03](../SPEC-003a-p4-verification-remediation/03_TERMINAL_SAFE_PREVIEW.md) | Console-safe local preview |
| 18 | [p4/04](../SPEC-003a-p4-verification-remediation/04_CHECKED_ROLLBACK_TARGET.md) | Checked rollback target |
| 19 | [p4/05](../SPEC-003a-p4-verification-remediation/05_REVIEW_AND_PINNING_REGRESSIONS.md) | Published confirmation and numerical release pinning |
| 20 | [p4/06](../SPEC-003a-p4-verification-remediation/06_DOCUMENTATION.md) | Operator documentation and full regression |

02 edits the CLI install guidance before 03 edits its display output. 04 owns the decoder and rollback edits. 05 tests the resulting API with the patched toolchain and depends on 04. 06 reflects all preceding tasks. The proposed DDL, release format and HTTP responsibilities are already defined by the approved spec and original plans.

## Acceptance coverage added

| Evidence | Criteria and findings |
| --- | --- |
| 01 canonical v1 and field digest goldens, 02 equivalent D1 reimport | 30–31, 40–41, 55 and A06 |
| 02 patched executable and both local D1 harnesses, 06 full suite | 39–41, 49, 54, 59–60 and A06 |
| 03 normal Unicode, visible control escapes, answer order and incomplete preview | 6, 13–15, 33–34, 46–47, 49, 58 and A03 |
| 04 checked target, intact active release and existing stale request behavior | 37–38, 48, 52–53 and A08 |
| 05 published evidence immutability, active selection and pinned numerical results | 20–22, 29, 36, 52, 55–57 |

The original audit remains the complete mapping for all 60 criteria. Separate API criteria still belong to SPEC-003b and SPEC-003c.

## Audit evidence

- Applied the nine patch blocks across all six tasks in order to an isolated checkout. The resulting source passed `rustfmt`. The independent Plan Auditor checked patch applicability, ownership, coverage and the execution gates.
- Captured the expected CLI output and rollback integrity assertion failures before applying their code changes in a temporary copy. The serializer compatibility test passed with both 1.0.154 and 1.0.157 using the same golden bytes and digests.
- The scratch workspace passed 378 host tests, including parity across all 1,211 vectors. Host and wasm32 Clippy and `make check` passed. With Wrangler 4.172.1, all 13 knowledge D1 cases passed, plus the legacy client D1 and fresh migration smoke cases. The first legacy client run reused a helper compiled against another checkout. Rebuilding it for the verification checkout restored the correct fixture path. The full legacy D1 run against the patched toolchain remains an execution gate under 06.
- Installed the candidate npm lock with `npm ci` on macOS. The installed binaries reported Wrangler 4.172.1, Miniflare 5.20261207.1 and ws 8.23.1. OSV returned zero matches across 136 exact npm package versions. The updated 157-package Cargo lock scan found the previously recorded workspace advisories for `chrono`, `crypto-bigint`, `rsa` and `url`. The original `serde_json` findings cleared. [Original dependency inventory](SPEC-003a-VERIFICATION-REPORT.md#a06-dependency-inventory) · [OSV batch API](https://google.github.io/osv.dev/post-v1-querybatch/)

## Open questions

None. Execute p4 in the audited order, then rerun `/gb-verify` before closing the security findings.
