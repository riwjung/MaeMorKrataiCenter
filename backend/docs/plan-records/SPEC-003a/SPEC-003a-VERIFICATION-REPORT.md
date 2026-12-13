# SPEC-003a verification report

- **Date** 2026-12-10
- **Spec** [Engine A Core and Knowledge Data](../../specs/SPEC-003a-engine-a-knowledge-data.md)
- **Execution baseline** [Plan Audit](SPEC-003a-PLAN-AUDIT.md), 14 tasks complete across three plans
- **Security verdict** FAIL, with blocking findings in A03 and A06

## Functional verification

| Check | Result |
| --- | --- |
| `cargo test --workspace --locked` | 377 passed, 0 failed, 88 local D1 cases excluded by the default harness |
| `cargo fmt --all --check`, host Clippy and wasm32 Clippy | Passed. The wasm command excludes `create-user`, `seed-build`, `d1-local` and `knowledge-local` as CI does. |
| `make check`, `git diff --check` | Passed |
| Engine A crate | 31 tests passed, including one test that compared all 1,211 expected reference results |
| Independent reference | Seven Python tests passed. In-memory regeneration matched the 1,211 checked-in vectors. The launch deck keys matched all 78 seed card IDs. |
| Local knowledge D1 | 12 distinct cases passed across the component run and the serial retry of one case that returned `Database` during concurrent suite execution. |
| Full local D1 coverage | All 88 distinct cases passed across the component runs of `make test-d1` in an isolated copy. The counts are admin write 65, client read 1, migration and seed 10, and local knowledge 12. |

The initial `make test-d1` run reused a helper containing a stale absolute seed path. Rebuilding that helper restored the SQL harness. The subsequent single-threaded runs retained completed cases and reran unfinished or failed cases after concurrent local D1 commands produced transient failures. Legacy retries invoked the same pinned Wrangler `4.168.0` through a temporary `npx` launcher to avoid repeated package resolution.

This change adds a pure crate and a host-only CLI. Worker handlers, worker bindings and customer/admin HTTP routes are outside the implementation diff. Local D1 exercises migration 0003 and the storage operation paths. Synthetic fixtures and the checked-in oracle provide the reading data.

### Acceptance criteria and decisions

The criterion numbers use the order in spec section 5. The [plan audit](SPEC-003a-PLAN-AUDIT.md#3-acceptance-criteria) gives individual criterion-to-task mappings. The verifier read the corresponding actual tests and implementation.

| Criteria | Checked evidence | Decisions |
| --- | --- | --- |
| 1–15, 23–25, 33–34, 44, 46–47, 58 | `engine-a/tests/{baseline,expansion,grammar}.rs`, `evaluation/parity.rs` and Python reference. The tests check exact thresholds and roles, B weights, category and intent wording, optional text and advice targets, whole-row overrides, keyed diagnostics, and the three original texts after a follow-up. | D18, D21–D22, D24, D26, D31, D33 |
| 17–18, 26, 30–32, 35, 42–43, 45, 50, 55 | `engine-a/tests/{readiness,evidence}.rs` and `workflow::one_missing_score_confirmation_cannot_replace_the_active_release`. The cases distinguish incomplete drafts from publishable releases and verify field evidence against the latest content. | D23–D27, D30–D34 |
| 20–22, 28–29, 36–38, 48, 52–53, 56–57 | `tools/knowledge-local/tests/d1/workflow.rs` and `activation.rs` library D1 tests. They check review lock and provenance, content and evidence changes, published edit rejection, activation rollback, A → B → A, release-local labels after live rename/delete, and pinned baselines and expansions. | D23, D25, D27–D28, D33–D34 |
| 39–41, 49, 54, 59–60 | `tools/knowledge-local/tests/d1/{import,preview}.rs`, `d1.rs` library D1 tests and migration DDL tests. These exercise whole-file validation, idempotent replay, conflicts on changed data under the same ID, partial import rollback, migration from populated 0002, and preview for a draft with missing follow-up text. | D17, D29, D32 |
| 16, 19, 27, 51 | SPEC-003b owns direct A/B intake reframing, missing love status, and the no-active intake message with zero draws and Clef calls. SPEC-003c owns HTTP owner/staff authorization. The local suite checks the empty active pointer and release state guards. Customer session storage and public options in 21, 22, 36 and 52 also need SPEC-003b integration coverage. | D17, D22–D24, D27, D32–D33 |

D19–D20 apply to the later customer routing and controlled rollout. D35 records approval and complexity. D01–D16 remain relevant to the existing services. SPEC-003a adds no routes, credentials, public cache policy or changes to master-data write queries. The legacy D1 runs exercise the existing data paths after applying 0003.

### Coverage and documentation improvements

- Add a direct `confirm` call against a published release. The `InReview` guard exists in `review.rs`. The plan audit mapped criterion 20 to both published edit and confirmation rejection, but the existing published-state test directly checks editing.
- Give A and B different scores or weights in the pinning fixture so the test detects numerical drift along with changed labels and display text.
- Add `--exclude knowledge-local` to the copyable wasm Clippy command and host-only list in `docs/knowledges/code-standards.md`, which currently disagree with the CI command.

## OWASP audit

| Category | Verdict | Evidence |
| --- | --- | --- |
| A01 Broken access control | Pass within SPEC-003a | Private local state and guarded state transitions. SPEC-003c owns HTTP authentication and owner/staff permissions. |
| A02 Cryptographic failures | Pass within SPEC-003a | SHA-256 frames field identity and checks stored payload integrity. The new code has no credentials, keys or cryptographic authentication protocol. Existing workspace crypto advisories are listed below. |
| A03 Injection | **Fail** | SQL uses hex-encoded typed values. The process call uses fixed arguments without a shell, and the template grammar is closed. CLI preview sends unescaped terminal control characters from accepted release text to stdout. |
| A04 Insecure design | Pass on normal transitions | The D1 batch compares state, revision, payload digest, evidence generation and active generation. Tests check stale calls, concurrent import and partial activation. Rollback integrity under malformed local storage is noted under A08. |
| A05 Security misconfiguration | Pass within SPEC-003a | Dedicated local config, `--local`, private state and temporary SQL, cleared child environment except `PATH` and `HOME`, disabled Wrangler metrics and log writing. |
| A06 Vulnerable components | **Fail** | The pinned local Wrangler tree resolves a dependency with a confirmed High advisory. The new Rust packages also rely on an existing JSON version with published advisories. See the inventory below. |
| A07 Identification and authentication failures | Outside HTTP scope | No new authentication or session code. The future admin endpoint must derive actor and time from trusted request context when calling confirmation. |
| A08 Software and data integrity failures | Finding | Typed closed parsing, payload length and digest checks, and field evidence protect reads and publication. Rollback checks the target header, but a published row with damaged chunks can still become active before a subsequent read detects it. |
| A09 Security logging and monitoring failures | Pass within SPEC-003a | Stored confirmation includes actor, time, reference and digest. Diagnostic tokens are escaped and bounded. Child stderr, release contents and source paths stay out of failures. |
| A10 SSRF | Pass within SPEC-003a | No caller-provided URLs or network client in Engine A. The local adapter invokes `wrangler d1 execute` with a fixed binding and `--local`. |

### A03 local preview

Release fields accept text containing embedded control characters, and the CLI prints the assembled content with `writeln!`. A terminal can interpret those bytes and alter the displayed output. Apply output encoding at the CLI boundary so ordinary Thai and Unicode remain readable and stored bytes and field digests retain their identity. Add a regression check on stdout for the baseline and expansion paths. [Text validation](../../../engine-a/src/knowledge/snapshot.rs#L77) · [CLI output](../../../tools/knowledge-local/src/main.rs#L109)

### A06 dependency inventory

OSV queried 157 distinct Cargo registry package versions and 133 npm package versions from the pinned Wrangler installation lock on 2026-12-10. `Cargo.lock` adds the two local workspace-package stanzas and retains the existing dependency versions. [OSV batch API](https://google.github.io/osv.dev/post-v1-querybatch/)

- **Blocking local toolchain.** Wrangler `4.168.0` depends on Miniflare `5.20261123.1-beta`, which pins `ws` to `8.21.0`. The upstream advisory rates this version High, CVSS 7.5, and lists `8.23.0` as the first patched 8.x version. The affected package is in the local development and test toolchain. Registry manifests for Wrangler `4.172.1` and Miniflare `5.20261207.1` resolve `ws` `8.23.1`. Validate that replacement against the local D1 test suite and update the CI and CLI pins together. [ws advisory](https://github.com/websockets/ws/security/advisories/GHSA-37g9-w4hg-h9qr) · [Wrangler release](https://github.com/cloudflare/workers-sdk/releases/tag/wrangler%404.172.1) · [Miniflare package metadata](https://registry.npmjs.org/miniflare/5.20261207.1)
- **Shared Rust dependency.** `serde_json` `1.0.154` is in the affected ranges of three December advisories. The standalone `knowledge-local` dependency graph lacks the `raw_value` feature. The workspace graph enables it via Axum. The release parser deserializes a closed typed document. The D1 adapter uses `Value` for local subprocess JSON and installed package metadata. No boolean-key or `RawValue` deserialization was found in the new paths. Update the shared lock to `1.0.157` or a later patched compatible release, then retest the workspace. [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html) · [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html) · [RUSTSEC-2026-0659](https://rustsec.org/advisories/RUSTSEC-2026-0659.html)
- **Existing workspace findings outside the new Engine A and CLI graphs.** OSV also returned `chrono` `0.4.45` (unmaintained), `crypto-bigint` `0.5.5` (timing variations), `rsa` `0.9.10` (timing side channel), and `url` `2.5.8` (stack overflow in `Url::origin`). These require separate triage of the existing callers in the workspace dependency backlog. [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) · [RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387.html) · [RUSTSEC-2023-0071](https://rustsec.org/advisories/RUSTSEC-2023-0071.html) · [RUSTSEC-2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592.html)

A follow-up OSV query returned no advisories for the specific candidate versions `serde_json` `1.0.157`, Wrangler `4.172.1`, Miniflare `5.20261207.1` and `ws` `8.23.1`. Scan the complete resolved replacement trees after the version changes. [OSV batch API](https://google.github.io/osv.dev/post-v1-querybatch/)

### A08 rollback target integrity

`rollback` reads a published target header and switches the active pointer. `load` checks chunk order, length, SHA-256 and JSON parsing. A stored target with a valid header and damaged chunks can be selected successfully and then fail to load. Normal store writes preserve complete published rows. Validate the target through the load path before switching, preserve the existing generation and header checks, and add a corruption fixture that verifies the current release remains active and readable. [Rollback](../../../tools/knowledge-local/src/activation.rs#L62) · [Payload validation](../../../tools/knowledge-local/src/storage.rs#L213)

## Disposition

Route the [release contract](../SPEC-003a-p1-release-contract/failure-feedback.md) and [local D1](../SPEC-003a-p3-d1-local/failure-feedback.md) findings to planning. Re-run verification after remediation. Keep the spec and its plans available for that round.
