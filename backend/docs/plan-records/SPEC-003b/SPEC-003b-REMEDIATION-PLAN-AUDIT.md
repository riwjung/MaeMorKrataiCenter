# SPEC-003b remediation plan audit

- **Audited** 2026-12-12
- **Plan** [p5 verification remediation](../SPEC-003b-p5-verification-remediation/00_OVERVIEW.md)
- **Verdict** `ALIGNED`
- **Inputs** [Approved specification](../../specs/SPEC-003b-customer-reading-api.md) · [Owner-confirmed cut and shared contract](SPEC-003b-REMEDIATION-ESTIMATE.md) · [Verification findings](SPEC-003b-VERIFICATION-REPORT.md) · [Original acceptance coverage](SPEC-003b-PLAN-AUDIT.md#3-acceptance-coverage)

The existing verification verdict on the current backend is `FAIL`. This audit covers the exact patches proposed for p5. Execute them in the current checkout before formal re-verification.

## 1. Findings and fixes

| # | Type | Where | Finding and fix |
| --- | --- | --- | --- |
| 1 | Match | 01, 02 | A combined cleanup result coupled progress and error handling across streams. Task 01 now returns each committed count from one bounded primary batch and bridges the existing scheduled adapter. Task 02 replaces that bridge, using independent stream caps and summaries. |
| 2 | Harness | 01, 05 | A batch model could not prove D1 transaction or Worker behavior. Task 01 adds indexed selection and cascades over an expired cohort of 500, including one heavy reading with more than 64 parts. Task 05 runs the actual scheduled Worker against recurring cohorts, a failed pass after one committed batch and two overlapping submissions. |
| 3 | Match | 02, 04 | The typed service assertion requires equality and debug formatting. The event type owns these derives in Task 02 before the Task 04 test uses them. |
| 4 | Coverage | 03, 04 | The route regression compares all three saved operations at the framework decoding boundary. Worker checks cover a valid but inaccessible ID, preserve error-envelope and CORS policy, and capture the saved denial and forced admission failure with server-generated IDs. |
| 5 | Harness | 04 | A synthetic redirect response did not exercise native redirect handling. The temporary smoke bundle now sends the approved request through native fetch to a loopback Siteverify server. The server returns one real 307 and observes zero target requests. A fixture-only invalid setting fails before dispatch. |
| 6 | Ownership and ordering | 01–06 | Shared edits apply consecutively to the scheduled adapter, reading routes and smoke script. The published Markdown contains ten complete patch blocks across 27 target paths. The documented commands replayed all blocks in the specified order with whitespace errors denied. The result matched the tested scratch tree byte for byte. |
| 7 | Standards and executor bar | 01–06 | Behavioral tasks contain red and green commands and exact edits. Task 05 extends evidence after the underlying behavior changes. Task 06 closes with runbook, feature, architecture and code standards edits. Rustfmt, host and wasm Clippy remain strict. Each task fits one executor assignment. |

The Planner stopped when workspace credits ran out. The coordinating agent recovered and completed its scratch patches. The independent Plan Auditor reviewed the contract, evidence and ordering. The coordinating agent applied the audit corrections to the plan and replayed the published patches.

## 2. Global execution order

The original 24 tasks are complete. Resume at position 25 in the [shared execution order](SPEC-003b-PLAN-AUDIT.md#2-global-execution-order).

| Position | Task |
| --- | --- |
| 25 | [01 Retention storage](../SPEC-003b-p5-verification-remediation/01_RETENTION_STORAGE.md) |
| 26 | [02 Retention scheduler](../SPEC-003b-p5-verification-remediation/02_RETENTION_SCHEDULER.md) |
| 27 | [03 Reading error contract](../SPEC-003b-p5-verification-remediation/03_READING_ERROR_CONTRACT.md) |
| 28 | [04 Turnstile and intake events](../SPEC-003b-p5-verification-remediation/04_TURNSTILE_AND_INTAKE_EVENTS.md) |
| 29 | [05 Re-verification evidence](../SPEC-003b-p5-verification-remediation/05_REVERIFICATION_EVIDENCE.md) |
| 30 | [06 Documentation](../SPEC-003b-p5-verification-remediation/06_DOCUMENTATION.md) |

## 3. Findings coverage

| Verification finding | Scope and evidence |
| --- | --- |
| V003B-01 and AC45 | Tasks 01, 02 and 05 cover expiry while rows remain present, indexed oldest-first cleanup, atomic cascade, live-row preservation, retry after one committed batch, independent clearance progress and an empty expired backlog. Includes AC43, AC44 and AC46 lifecycle regressions. |
| V003B-02 and AC47 | Task 03 reproduces Axum's 400 before the patch. All three saved routes then return the shared Thai 404 with a server request ID, no-store and applicable CORS. Task 04's loopback smoke checks authorized access, valid unknown ID and bad-bearer responses. The workspace suite covers AC58 and AC59, including existing cache and routing. |
| V003B-03 and OWASP A09 | Tasks 02–05 cover bounded outcomes for scheduled cleanup, saved denial, Turnstile refusal and unavailability, intake admission, IP limit, billing, budget and provider failure or timeout. Captured Worker output is checked against allowed shapes and synthetic privacy markers. |
| V003B-04 and OWASP A05/A10 | Task 04 checks exact Siteverify URL acceptance, rejects invalid configuration before dispatch, and uses a loopback 307 with no target request. The existing public refusal and unavailable outcomes remain available to callers. |

## 4. Planning evidence and launch prerequisites

- The exact patches in the isolated scratch checkout passed 440 workspace host tests. Rustfmt, host and wasm Clippy, and `make check` passed. `make test-d1-reading` passed all 18 cases (17 store and one admission). The six focused storage cases also passed separately, covering the 500-reading cohort, indexed selection, atomic cascade, rollback and continued progress by stream.
- The final local Worker smoke completed in 21.35 seconds of end-to-end wall time with a warm build cache. It exercised 12 synthetic five-minute ticks and 500 new expirations per stream. The fixture includes an initial backlog and tests a failed second reading pass after 25 committed deletions, independent clearance progress and eventual empty backlog. The overlapping requests then removed another 240 readings and 900 clearances with exact summed counts. The smoke also checked the Thai 404, redacted events and the native Siteverify redirect boundary.
- The planned cron runs every five minutes. At most eight batches per stream gives a total of 16 D1 batches and 32 SQL statements per tick. Elapsed time is checked between batches with a soft 10-second budget in each stream. D1 Free allows 50 queries per invocation, with a batch counted as one query. The representative expanded path at 500 readings per hour around the clock has at least 180,000 table-row mutations per day before indexes or shared traffic. D1 Free allows 100,000 written rows per account per day. Launch evidence must measure CPU, batch size and duration, daily D1 use and backlog age with representative data and concurrent traffic. [D1 limits](https://developers.cloudflare.com/d1/platform/limits/) · [D1 row accounting](https://developers.cloudflare.com/d1/platform/pricing/) · [Workers CPU limits](https://developers.cloudflare.com/workers/platform/limits/#cpu-time)
- D41, D48 and D50 remain the activation prerequisites. Local fixtures use synthetic data and provider responses. The customer API and earlier decisions retain their current scope. [D41](../../decisions/D41.md) · [D48](../../decisions/D48.md) · [D50](../../decisions/D50.md)

## 5. Open questions for the owner

None for executing the approved cut. A production volume guarantee would require measured evidence and a separate owner decision.
