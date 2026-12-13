# SPEC-003a verification remediation estimate

- **Spec** [Engine A Core and Knowledge Data](../../specs/SPEC-003a-engine-a-knowledge-data.md), APPROVED and Spectre audit PASSED. [D35](../../decisions/D35.md) records the owner's approval and complex tier.
- **Date** 2026-12-10
- **Recommended planner tier** Opus, medium effort, or the corresponding complex planning tier in the active harness.
- **Baseline** [Original estimate](SPEC-003a-ESTIMATE.md), [ALIGNED plan audit](SPEC-003a-PLAN-AUDIT.md), 14 completed tasks and the [2026-12-10 verification report](SPEC-003a-VERIFICATION-REPORT.md).
- **Findings** [Release contract feedback](../SPEC-003a-p1-release-contract/failure-feedback.md) and [local D1 feedback](../SPEC-003a-p3-d1-local/failure-feedback.md).

## 1. Sizing

Refresh the shared Rust JSON resolution and the local Wrangler dependency tree. Encode terminal controls in CLI preview output. Validate a rollback target before it can become active. Close two focused D1 coverage gaps and update the operator and architecture docs. The existing Engine A host and wasm32 harnesses, synthetic fixtures, and isolated D1 suites cover the affected entry points. The existing migration and release format support this cut.

Estimate 43k planner tokens, including about 24k for repository, spec and verification context, 17k for complete task patches, fixtures, commands and documentation, and 2k for review. The configured target is 200k per session, with a handoff at 300k. One planner can keep the dependency refresh, CLI and D1 changes aligned in one plan.

## 2. Plans

| # | Plan name | Scope | Estimated planner tokens | Estimated tasks | Execution dependencies |
| --- | --- | --- | ---: | ---: | --- |
| 4 | `SPEC-003a-p4-verification-remediation` | A03, A06 and A08 findings, published confirmation rejection, numerical pinning coverage and documentation | 43k | 6 | Completed p1, p2 and p3 baseline. Execute after a separate remediation audit reaches ALIGNED. |

### Proposed atomic tasks

| Order | Task | Deliverable and focused proof |
| --- | --- | --- |
| 01 | Shared Rust JSON resolution | Resolve `serde_json` to `1.0.157` in the shared `Cargo.lock` and account for any required transitive change. Confirm the resolution against the three cited RustSec advisories and scan the resolved Cargo graph. Compare v1 canonical bytes, representative field digests and equivalent-import identity on synthetic data across the update. Run locked workspace tests, focused Engine A and CLI tests, and both Clippy targets. |
| 02 | Local Wrangler dependency and CI | Use the candidate chain Wrangler `4.172.1`, Miniflare `5.20261207.1`, and `ws` `8.23.1`. Pin Wrangler in `admin/package.json`, add a portable `admin/package-lock.json`, and install via `npm ci` in the D1 CI job. Keep the adapter pin, missing-tool guidance and both D1 harnesses aligned with the local locked installation. Validate a clean install, inspect and scan the complete resolved npm tree, and run the local D1 suites with the same installed executable. |
| 03 | Terminal-safe CLI preview | Encode control characters in release-derived preview lines at the CLI output boundary. Capture stdout through an actual preview invocation using a synthetic imported release. Exercise baseline and expansion output, including the advice path, with control characters and ordinary Thai and Unicode text. Assert the resulting bytes and verify the existing unavailable message, line order and safe diagnostics. |
| 04 | Checked rollback target | Reuse the existing full release decoder before activation and use its validated header for the guarded switch. Corrupt a previously published target's stored chunks in isolated D1 while keeping its header plausible. Assert a typed failure, the same active ID and generation, and a readable prior active release. Retain successful A → B → A and stale-generation coverage. |
| 05 | Published confirmation and numeric pinning | Add a direct confirmation attempt with the current published revision and a valid synthetic field. Expect the existing published-state rejection and prove evidence and its generation stay intact. Give A and B different scores or rules in the pinning fixture and assert expected trace totals or scores and display output for pinned and newly evaluated readings across publication and rollback. |
| 06 | Documentation | Update the local release preview guide, master-data D1 setup, code standards and release storage architecture. Document the locked install and tool version, console encoding and checked rollback. Add `--exclude knowledge-local` to the copyable wasm32 Clippy command and list the CLI as host-only. Record the validation commands and version evidence for the verifier. |

Tasks 01 and 02 touch independent dependency trees. Run the tasks in the listed order for single-task execution. Tasks 03, 04 and 05 use the locked local toolchain from 02. Task 05 builds on the preserved activation behavior after 04. Task 06 reflects the resulting operator behavior. Planning uses one planner and one contract.

The Plan Auditor will record a separate remediation verdict. After remediation reaches ALIGNED, add the p4 task order and a link to its audit addendum in the global execution order of [SPEC-003a-PLAN-AUDIT.md](SPEC-003a-PLAN-AUDIT.md), which `/gb-execute` reads. Preserve the original p1–p3 order, findings and all 14 completed task records so execution resumes at the first pending p4 task.

## 3. Shared Contract

| Item | Path | Contract | Owner | Used by |
| --- | --- | --- | --- | --- |
| Release bytes and evidence identity | `Cargo.lock`, `engine-a/src/knowledge/`, `tools/knowledge-local/src/storage.rs` | Preserve the v1 typed JSON format, canonical serialization, SHA-256 field evidence, raw stored payload and same-ID import semantics. The serde update is a compatible shared resolution. | 01 and completed p1/p3 | 03, 04, 05, verifier |
| Local toolchain | `admin/package.json`, `admin/package-lock.json`, `../.github/workflows/backend-ci.yml`, `tools/knowledge-local/src/{d1,main}.rs`, `tools/d1-local/src/lib.rs` | `npm ci` in `backend/admin` installs the pinned graph. CI and both harnesses execute that installed local Wrangler on the existing local D1 paths. Preserve fixed arguments, explicit `--local`, the private knowledge state and scratch files, fixed child environment policy and bounded failures. Record the resolved chain and the full graph scan. | 02 | 03–06, verifier |
| Console output | `tools/knowledge-local/src/main.rs` | Encode release-derived C0, DEL and C1 controls as visible text, including embedded line controls. Preserve CLI-generated record separators, printable text including Thai vowels and tone marks, and ordinary Unicode. Engine A output and persisted release/evidence bytes retain their existing values. | 03 | 06, verifier |
| Checked activation | `tools/knowledge-local/src/{activation,storage,review}.rs` | Preserve `Store::rollback(&self, target: &ReleaseId, expected: &Active) -> Result<Active, StoreError>`. Validate chunk order, count, length, digest, v1 JSON and release ID, then check published state before switching. Bind the atomic switch to the validated header and the expected active ID and generation. Preserve revision, state, payload digest and evidence-generation predicates, and the existing stale active result. A corrupt target leaves the prior active selection and generation intact. [D23](../../decisions/D23.md), [D28](../../decisions/D28.md). | 04 and completed p3 | 05, 06, verifier |
| Review and pinning regressions | `tools/knowledge-local/tests/d1/workflow.rs` and existing synthetic fixture helpers | Confirmation is recorded only for a matching in-review revision. Published evidence is immutable. Each pinned baseline and follow-up uses its own release's score/rule inputs, texts and display metadata through B activation and rollback. [D23](../../decisions/D23.md), [D25](../../decisions/D25.md), [D33](../../decisions/D33.md), [D34](../../decisions/D34.md). | 05 and completed p2/p3 | 06, verifier |
| Local verification | `Makefile`, `engine-a/tests/`, `tools/knowledge-local/tests/` | Run the locked workspace, formatting, host and wasm32 Clippy, `make check`, all 1,211 vectors, and the isolated D1 suites with the patched graph. Use serial D1 runs and a matching build context for the seed helper. Record exact commands, counts and any retried cases. | 01–06 | Verifier |

## 4. Notes

- The verifier identified the three serde_json advisories and the Wrangler dependency chain. The estimate stage confirmed that `serde_json` `1.0.157` is published and available and a temporary npm lock resolves the stated Wrangler, Miniflare and ws versions. Clean installation and local D1 compatibility are execution checks. Re-scan both complete resolved trees and record the remaining `chrono`, `crypto-bigint`, `rsa` and `url` entries using the existing triage in the [dependency inventory](SPEC-003a-VERIFICATION-REPORT.md#a06-dependency-inventory).
- Use checked-in reference vectors and synthetic fixtures. Keep private inputs, knowledge state and knowledge-prep content outside the checkout. The owner requires explicit instruction before cloud targets, commits or pushes. Customer intake and HTTP authorization remain assigned to SPEC-003b and SPEC-003c under the approved scope.
- Keep the original estimate, audit, verification report and completed task records intact. Record the remediation plan audit and verification as subsequent evidence.
