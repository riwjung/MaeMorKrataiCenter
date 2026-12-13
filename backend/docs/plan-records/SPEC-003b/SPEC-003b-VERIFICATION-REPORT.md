# SPEC-003b verification report

- **Date** 2026-12-11 (Asia/Bangkok)
- **Result** FAIL. Local suites pass. Retention under sustained load, the saved-reading error contract, security event visibility and the Turnstile destination guard need remediation.
- **Scope** The six customer operations, migration 0004 and 0005, the published release reader, owner-reviewed policy installation, the direct Clef and Turnstile adapters, and scheduled retention. All four execution manifests are complete. [SPEC-003b](../../specs/SPEC-003b-customer-reading-api.md) · [Plan Audit](SPEC-003b-PLAN-AUDIT.md)

## Local verification

| Check | Evidence |
| --- | --- |
| `cargo test --workspace --locked` | 436 passed, zero failures, 107 ignored by the host command. The customer D1 suites ran separately. |
| Rustfmt and host Clippy with warnings denied | Passed. |
| wasm32 Clippy and `make check` | Passed with the workspace's host-only crate exclusions. |
| `make test-d1-reading` | 17 passed. The 16 store cases cover upgrades, guards, concurrent commit order, and failure rollback. The admission case verifies UTC accounting and caps. |
| Local `reading-policy-local` D1 test | One passed. Owner-approved installation in isolated local D1 reopens the same policy. |
| `make smoke-reading-local` | Passed. The fixture exercised approved predefined fallback, successful and late typed responses, last-slot races, uniform responses for ordinary inaccessible readings, restart, the question marker and scheduled deletion. |
| OpenAPI v0.3.0 and coverage references | Six documented operations. All 59 acceptance rows and 60 named symbols in the Plan Audit resolve to actual tests or helpers. Independent review confirmed 58 named Rust tests in the execution logs and both named Python helpers in the loopback flow. |
| Synthetic expiry capacity check | Production delete SQL removed 400 of 500 expiring readings per simulated hour, leaving 100, 200 and 300 expired readings after three hours with matching counts of saved parts and traces. |

The loopback Worker uses an isolated D1 database, a synthetic release, a temporary Clef binding and a loopback Turnstile verifier. Customer activation evidence, actual model behavior and production resource measurements remain separate under D41, D48 and D50. No cloud targets, provider inference, commit or push ran.

## Acceptance and decision coverage

Numbering follows section 5 of the approved spec. The [individual scenario map](SPEC-003b-PLAN-AUDIT.md#3-acceptance-coverage) names the tests. Verification reviewed the implemented boundaries and reports deviations below.

| Criteria | Evidence or deviation | Decisions |
| --- | --- | --- |
| 1–14 | Intake and lifecycle tests exercise server-owned suggestion selection, release-local options, the 0.85 thresholds, Unicode lengths, manual selection, revision and relationship status. | D20, D22, D27, D30, D32, D33, D37, D42, D47 |
| 15–26 | Policy, safety, provider and Worker tests cover stop precedence, unsafe and partial results, typed activation gating, exact-text fallback approval and request data minimization. Thai policy evidence in these tests is synthetic. | D38, D42, D48, D50 |
| 27–31 | Confirmation and local D1 tests exercise explicit confirmation, unchanged selection authorization, policy and release generation races, and ten-minute expiry. An expired confirmation still present in D1 yields the structured rescreen action. After cleanup, no old clearance authorizes a draw. | D23, D28, D37, D43, D50 |
| 32–42 | Lifecycle tests, release D1 tests and Worker smoke cover pinned releases, baseline and fourth-card order, replay, stable committed outcomes, rollback and the D22 unavailable copy. | D21–D23, D28, D31, D33, D44, D46 |
| 43–46, 48 | Marker privacy, owner trace separation, protected access, expiry and deletion tests pass for the covered cases. **AC45 has a retention capacity failure (V003B-01).** The SPEC-003c owner endpoint remains outside this implementation. | D39, D40, D44, D45, D48 |
| 47, 49–52 | Guest intake and ordinary saved-session checks pass. **AC47 has an error-contract gap (V003B-02)** at the path extractor. Turnstile destination validation and security event visibility are audit findings. | D12, D40, D45, D46, D49 |
| 53–57 | Unit, D1 and Worker tests check quota admission, rollover, last-slot concurrency, deadline, and the intended intake/start statuses. Provider billing proof is a launch dependency. | D38, D41, D49 |
| 58–59 | Tested successes and ordinary failures use no-store. Existing master-data cache behavior and D12 routing tests pass. The framework-level error exception in V003B-02 also affects shared envelope and localized copy. | D05, D12, D13, D39, D49 |

D36 and D51 define scope and approval. D01–D04 and D06–D16 govern established auth and master-data features. The reading API adds guest session authority and leaves existing admin and master-data handlers on their established interfaces. This run used the workspace host regressions and the new reading D1 and Worker suites. It did not rerun all legacy local D1 suites.

### Contract observations

The approved Shared Contract maps a purged pending confirmation to the ordinary inaccessible response. A client follows a fresh intake to get a current confirmation. Generic middleware retains the existing D12 English errors, while customer reading copy and reading-specific business outcomes are Thai. Saved selections contain the pinned relationship key and saved result. The current DTO has no separate field for the historical relationship label. [Shared Contract](SPEC-003b-ESTIMATE.md)

## OWASP review

| Category | Result | Evidence |
| --- | --- | --- |
| A01 Broken access control | Pass on reading authority | The bearer is checked independently of the public ID. SQL guards bind the previously verified identity, freshness and deadlines. Private traces are absent from the customer DTO. |
| A02 Cryptographic failures | Pass within the change | The reading proof and draw use system entropy. The stored verifier is bound to the intake identity and compared in constant time. The limiter key is provided as an environment secret. |
| A03 Injection | Pass within the change | Worker D1 statements bind values. Input JSON uses typed bodies. Customer output is plain text inside JSON. |
| A04 Insecure design | **Fail** | V003B-01. Expired results and traces can build an unbounded deletion backlog at an allowed traffic rate. |
| A05 Security misconfiguration | **Fail in Turnstile configuration** | V003B-04. The deployed verification destination is configured securely in-tree but lacks a runtime boundary. Reading no-store and CORS behavior were checked locally. |
| A06 Vulnerable components | No newly introduced advisory found in scanned versions | Compared 45 current RustSec advisories by package name and version with `Cargo.lock`. `npm audit` against the pinned backend/admin lock reported zero findings. Four inherited Rust findings remain under TODO-006. |
| A07 Identification and authentication failures | Pass on tested authorization and expiry paths | Scoped proofs, guest verification, bounded admission and exact expiry are enforced. V003B-02 concerns malformed path error formatting. |
| A08 Software and data integrity | Pass within the change | Policy identity and published releases have digest and generation checks. Stage parts are ordered and verified before reconstruction. Guarded writes save stages and traces atomically. |
| A09 Security logging and monitoring failures | **Fail** | V003B-03. No sanitized application events distinguish bearer denial, Turnstile refusal, quota and provider failures or a saturated cleanup. Marker checks found no sensitive text in project logs. |
| A10 SSRF | **Fail under the destination guardrail** | V003B-04. The newly exercised transport accepts an unchecked operator-configured destination for secrets. No customer-controlled URL input was identified. |

### Existing dependency findings

The lock retains `chrono` 0.4.45 (unmaintained), `crypto-bigint` 0.5.5 (timing), `rsa` 0.9.10 (private-key timing) and `url` 2.5.8 (stack exhaustion in origin calculation). The reading path makes bearer, release digest and admission checks without calling the affected URL origin function or using RSA private keys. The workspace admin signing path is separately tracked. The advisory check used the RustSec catalog and version matching, not the `cargo audit` binary. [TODO-006](../../../TODO.md#todo-006-hardening-clippyrustfmt-https-url-guard-audit-logs-timing-parity-cargo-audit) · [chrono](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) · [crypto-bigint](https://rustsec.org/advisories/RUSTSEC-2026-0387.html) · [rsa](https://rustsec.org/advisories/RUSTSEC-2023-0071.html) · [url](https://rustsec.org/advisories/RUSTSEC-2026-0592.html)

## Disposition

Keep the spec approved and the executed plans available for remediation. Route the [retention finding](../SPEC-003b-p1-release-session-store/failure-feedback.md) and the [Worker/HTTP findings](../SPEC-003b-p4-client-api-verification/failure-feedback.md) back to Workflow 02 before rerunning verification.
