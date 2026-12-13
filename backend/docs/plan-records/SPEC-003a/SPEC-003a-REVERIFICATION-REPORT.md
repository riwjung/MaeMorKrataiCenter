# SPEC-003a verification after p4 remediation

- **Date** 2026-12-10
- **Spec** [Engine A Core and Knowledge Data](../../specs/SPEC-003a-engine-a-knowledge-data.md)
- **Inputs** [Initial verification](SPEC-003a-VERIFICATION-REPORT.md), [remediation audit](SPEC-003a-REMEDIATION-PLAN-AUDIT.md) and [p4 execution evidence](../SPEC-003a-p4-verification-remediation/execution-evidence.md)
- **Verdict** PASS for SPEC-003a

## Verification results

| Check | Result |
| --- | --- |
| `cargo test --workspace --locked` | 378 passed, zero failures, 89 local D1 cases excluded by the default host run. |
| Rustfmt, strict host and wasm32 Clippy, `make check`, `git diff --check` | Passed. Wasm32 exclusions match CI for the four host tools. |
| Reference | Rust matched all 1,211 vectors. Seven Python oracle tests passed and regeneration matched all checked-in results. |
| Fresh serial local D1 | 89 passed with Wrangler 4.172.1. Admin write 65, Engine A knowledge 13, client read 1, migration and seed 10. |
| Local Worker smoke | Built both Workers from the remediated source and applied the migrations and checked-in seed to an isolated D1 directory. Client `GET /v1/cards` returned HTTP 200 JSON with 78 cards. Admin `GET /v1/admin/cards` returned HTTP 401 JSON for a request without credentials. |

The full D1 regression ran the same component suites as `make test-d1` in one local serial lane. The admin suite was split by test module. The union of passed names matched all 65 ignored admin cases. The two HTTP probes ran on loopback with temporary dev configurations and local persistence. The probes exercised the shared JSON dependency in the existing Worker responses and the established admin authorization boundary. SPEC-003a adds the pure engine and local tools.

## Acceptance evidence

The independent verifier checked all 60 criteria and D17–D35 against the [full mapping](SPEC-003a-PLAN-AUDIT.md#3-acceptance-criteria), the actual source and test assertions. D01–D16 still govern the existing platform behavior. The Worker smoke and legacy D1 suite exercised the original boundaries and migration compatibility.

| Area | Evidence in this round |
| --- | --- |
| Numerical engine and Thai content | Existing baseline, expansion and parity suites passed. Serialization compatibility asserts identical v1 bytes and field digests against goldens captured before the dependency upgrade. |
| CLI output and missing data | The synthetic CLI tests compare full output bytes for baseline, verdict and advice. Visible control escapes preserve Thai text, line order, advice target, stored bytes, missing-data wording and safe diagnostics. |
| Atomic release lifecycle | The isolated target-corruption case checks rejection before switching, identical active ID and generation and continued readability of the prior release. The review workflow checks that published confirmation is rejected and cannot mutate evidence or its generation. |
| Release pinning | Distinct A/B score sets assert exact totals and rendered text through activation and rollback. The test suite also covers latest review, incomplete evidence and stale active requests. |
| HTTP acceptance | 16, 27 and 51 belong to SPEC-003b intake. 19 belongs to SPEC-003c HTTP authorization. The local storage and evaluation invariants for 21, 22, 36 and 52 passed. Their session and options integration belongs to SPEC-003b. |

## OWASP review

| Area | Disposition | Evidence |
| --- | --- | --- |
| A01 Access control | Pass for the local boundary | Isolated state, revision and published-state guards. The protected legacy admin route still requires authorization. SPEC-003c owns knowledge HTTP roles. |
| A02 Cryptographic failures | Pass for SPEC-003a | SHA-256 validates stored bytes and review evidence. The existing Worker crypto dependency review remains tracked. |
| A03 Injection | Closed | CLI result lines encode C0, DEL and C1 controls at the output boundary. Thai and stored text are preserved. SQL data uses typed literals and subprocess arguments are fixed. |
| A04 Insecure design | Pass | Publication uses guarded reviewed revision and evidence, and uses the active generation to distinguish an A → B → A switch. The local test fixture verifies atomic writes and contention behavior. |
| A05 Security misconfiguration | Pass | Locked test installation, explicit `--local`, private persistence and controlled subprocess environments. The wasm32 gates exclude host adapters. |
| A06 Vulnerable components | Closed for the audited change | The old Wrangler `ws` and three `serde_json` advisories no longer match the updated dependency resolutions. The exact inventory and baseline Worker findings follow. |
| A07 Authentication | Pass for the existing boundary | The local tool supplies storage and no new account or HTTP authentication surface. The protected Worker probe returned 401. SPEC-003c owns authenticated review provenance. |
| A08 Integrity | Closed | `load` and `rollback` share a full decoder that checks chunk layout, size, SHA-256, v1 JSON and release ID. The active switch uses the verified header and expected active generation. |
| A09 Security logging | Pass | Reader evidence provenance is persisted. Diagnostics use safe keyed tokens and exclude source contents. |
| A10 SSRF | Pass | The new engine has no outbound HTTP client. The test adapters run an installed Wrangler with fixed local arguments. |

### Current dependency inventory

The public OSV batch query checked 157 distinct registry crate versions and 136 npm lock package versions. The installed local graph was checked as Wrangler 4.172.1 → Miniflare 5.20261207.1 → ws 8.23.1. No npm advisories matched. `serde_json` 1.0.157 had no matches for RUSTSEC-2026-0649, 0650 or 0659. [OSV batch API](https://google.github.io/osv.dev/post-v1-querybatch/) · [ws advisory](https://github.com/websockets/ws/security/advisories/GHSA-37g9-w4hg-h9qr) · [serde_json advisory](https://rustsec.org/advisories/RUSTSEC-2026-0650.html)

The exact Cargo inventory still reports four previously present versions in the admin and client graphs. They are outside the Engine A, knowledge-local and d1-local graphs. The audit disposition applies to SPEC-003a and its remediation. Track the existing Worker dependencies under [TODO-006](../../../TODO.md#todo-006-hardening-clippyrustfmt-https-url-guard-audit-logs-timing-parity-cargo-audit).

| Existing package | Disposition |
| --- | --- |
| `chrono` 0.4.45 | Worker SDK transitive maintenance notice. [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) |
| `crypto-bigint` 0.5.5 | Existing P-256 graph. The admin continues to sign ES256. Review applicability to the actual signing operations and wasm build while evaluating a safe dependency upgrade. [RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387.html) |
| `rsa` 0.9.10 | Existing JWT public-key verification calls. The Moderate advisory concerns private-key operations. [GHSA-c38w-74pg-36hr](https://github.com/advisories/GHSA-c38w-74pg-36hr) |
| `url` 2.5.8 | Existing Worker SDK graph. Review affected origin handling in that graph. The new local tool and engine accept no URLs. [RUSTSEC-2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592.html) |

## Disposition

SPEC-003a implementation and its p4 corrections meet the approved scope. The initial failed report remains part of the archive. Customer and admin API work continue in SPEC-003b and SPEC-003c under their own specifications.

The plan security records cover [p1 release contract](../SPEC-003a-p1-release-contract/security-audit.md), [p2 pure evaluator](../SPEC-003a-p2-engine-a/security-audit.md), [p3 local D1](../SPEC-003a-p3-d1-local/security-audit.md) and [p4 remediation](../SPEC-003a-p4-verification-remediation/security-audit.md).
