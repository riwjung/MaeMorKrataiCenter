# SPEC-003b remediation estimate

| Item | Estimate |
| --- | --- |
| Spec gate | `APPROVED`, `spectre_audit: PASSED`, `complexity: complex` |
| Created | 2026-12-11 |
| Recommended planner tier | Opus, medium effort |
| Owner checkpoint | Confirmed one remediation plan on 2026-12-11 |

[Approved SPEC-003b](../../specs/SPEC-003b-customer-reading-api.md) · [Verification report](SPEC-003b-VERIFICATION-REPORT.md) · [Retention feedback](../SPEC-003b-p1-release-session-store/failure-feedback.md) · [Worker and HTTP feedback](../SPEC-003b-p4-client-api-verification/failure-feedback.md)

## 1. Sizing

The remediation covers the D1 retention pass and scheduled Worker, the three saved-reading handlers, bounded application events, and the outbound Turnstile boundary. It reuses the client router, Rust standards, isolated D1 and loopback Worker suites. The six customer operations and their OpenAPI response contract already exist. The estimate includes local test fixtures and operational documentation. A schema migration is unnecessary for the proposed cut.

| Planner work | Estimated tokens |
| --- | ---: |
| Read decisions, original manifests, relevant code and harness | 20–30k |
| Assess competing cleanup and Worker test approaches, write full code and regressions | 38–54k |
| Cross-check local evidence, coverage, sequencing and documentation | 7–11k |
| Total | 65–95k |

The estimate includes reading context and authoring complete code, tests and plan files at roughly four characters per token. The configured target is 200k per session and the stop threshold is 300k. [Backend configuration](../../../.gb-sdlc/config.yaml) · [Code standards](../../knowledges/code-standards.md) · [Original estimate](SPEC-003b-ESTIMATE.md)

## 2. Plan cut

| # | Plan name | Scope | Planner tokens | Tasks | Execution dependencies |
| --- | --- | --- | ---: | ---: | --- |
| 1 | `SPEC-003b-p5-verification-remediation` | Close V003B-01 through V003B-04 and produce local re-verification evidence. Keeps one planner responsible for the store-to-scheduler contract, the shared event shape and the Worker smoke fixture. | 65–95k | About 6 | Existing SPEC-003b implementation and local test harness. Run the Plan Auditor before execution. |

| Task estimate | Deliverable |
| --- | --- |
| 1. Bounded D1 retention pass | Prove indexed expiry selection, independent progress by expired-record type, atomic reading/part/trace removal, backlog detection and safe retry using real isolated D1. |
| 2. Scheduled retention and event schema | Own capacity and stop rules in the existing scheduled Worker. Introduce the typed, allowlisted event shape and publish cleanup backlog, progress and failure through it. |
| 3. Saved-reading rejection and authority events | Normalize path capture failures at the saved-reading boundary. Emit the bounded authorization event and extend host router contract tests. |
| 4. Turnstile egress and intake events | Guard the deployed endpoint before transport, refuse redirects and use explicit loopback test wiring. Distinguish Turnstile, admission and model outcomes using bounded events. |
| 5. Local integration evidence | Extend the existing Worker smoke to exercise the scheduled entry point, sustained and interrupted cleanup, HTTP responses, egress isolation, telemetry and privacy markers. |
| 6. Documentation | Update the existing customer API, persistence and intake feature and architecture pages. Record the proven capacity envelope and link the local evidence for re-verification. |

The scheduler task consumes the D1 pass contract. The route and Turnstile tasks consume the event schema and may both touch `routes/readings.rs`, so write exact patches against the audited task order. The integration task consumes all four implementation tasks.

## 3. Shared contract

One plan owns the changes. The table defines the interfaces shared across its tasks and with the original plans.

| Boundary | Paths | Required definition | Owner and consumers |
| --- | --- | --- | --- |
| Bounded purge pass | `client/src/readings/store.rs`, `client/src/readings/store/cleanup.rs`, `client/src/readings/lifecycle.rs` | The store returns committed removal counts for expired clearances and expired readings. The Worker can determine which stream still has expired work, using a bounded probe or conservative saturation detection. Selection uses the D1 clock and oldest-first expiry ordering with a deterministic tie-breaker. D1 expiry predicates continue to close access immediately. A reading delete and its dependent parts and trace commit atomically. Preserve retryability and existing delete/expansion and replay behavior. Final Rust signatures belong in the planner's Interface Ledger. | Task 1 owns the pass. Tasks 2 and 5 consume it. |
| Scheduled drain | `client/src/adapters/reading_services.rs`, `client/src/lib.rs`, `client/wrangler.toml` | Use the existing D1 binding and scheduled Worker. Budget each tick across query count, batch size and request resources. A successful partial drain commits progress. Expired database rows represent outstanding work across ticks, restarts and failures. Preserve independent progress when a failed pass for one stream would otherwise starve the other. Detect remaining work when a tick stops at its cap, and resume automatically. A false positive from exact batch exhaustion is acceptable only for a conservative saturation signal. | Task 2 owns scheduling. Tasks 1, 5 and 6 use the count, retry and backlog contract. |
| Saved-reading response | `client/src/routes/readings.rs`, `client/src/middleware/security.rs`, `client/tests/spec_003b_http.rs` | The three matched saved-reading operations use the same `404 NOT_FOUND` and Thai copy `ไม่พบคำอ่านนี้` for invalid captures and other inaccessible cases. Use the shared JSON error envelope and server request ID, and retain `Cache-Control: no-store` and existing CORS. Known path with an unsupported method still uses D12 `405` and `Allow`. Unknown paths use the established router behavior. | Task 3 owns response translation. Tasks 2 and 5 use common event/HTTP evidence. |
| Event payload | Client reading HTTP, intake and scheduled Worker boundaries | Use a closed code set for session authority rejection/inaccessible, Turnstile refusal, Turnstile error, IP admission limit, Clef budget exhaustion, admission failure, Clef unavailable/timeout/error and cleanup saturation/failure. Distinguish outcomes that share a public HTTP status. The allowed fields are a fixed operation code, a handling-stage or outcome code, the server-generated request ID on HTTP events, and bounded numeric cleanup fields such as committed counts or backlog age when available. A scheduled event has no HTTP request ID. Record each outcome at its owning boundary once, with a fixed upper bound on events per request or tick. Pass typed outcomes from intake branches that share a public response. Emit bounded scheduler summaries. Free-form values, raw errors, questions, raw paths, IPs, provider payloads, proofs, bearers, identifiers and secrets stay outside the event payload. | Task 2 owns the schema. Tasks 3 and 4 emit against it. Task 5 tests emitted output. |
| Turnstile verification | `client/src/adapters/worker_env.rs`, `client/src/security/turnstile.rs`, `client/src/adapters/reading_services.rs`, `scripts/smoke-reading-local.py` | Validate a configured production transport destination against `https://challenges.cloudflare.com/turnstile/v0/siteverify` before network dispatch. Refuse redirects before forwarding the form data. Invalid destination and transport failures use the existing unavailable outcome and a bounded event. A provider rejection uses the existing refusal outcome. Loopback injection belongs in explicit isolated test wiring. An env value alone cannot enable it. Keep the existing `TurnstileTransport::siteverify` seam where it fits. | Task 4 owns the policy and transport. Tasks 2 and 5 consume the event schema and fixture seam. |
| Local evidence | `client/tests/d1_readings_store.rs`, `client/tests/d1_readings_store/`, `client/tests/spec_003b_http.rs`, `scripts/smoke-reading-local.py` | Use production SQL and the actual Rust scheduled Worker path over isolated D1. Stub only the external provider boundary and support test-only fault injection without a deployed request or environment bypass. Capture application events with synthetic markers. Reuse `make test-d1-reading` and `make smoke-reading-local` for the evidence. | Tasks 1, 3 and 4 own regressions at their boundaries. Task 5 owns end-to-end evidence. |

## 4. Capacity evidence

The verification failure was 500 expirations each hour against four 100-reading passes. The count model left 100, 200 and 300 expired readings after the first three hours. Each test reading had one stage part and one trace. D41 bounds intake per IP and Clef usage. Approved predefined fallback can admit readings without Clef, so these decisions supply no global reading-expiry ceiling. Model both expired clearances and saved readings independently. [Retention feedback](../SPEC-003b-p1-release-session-store/failure-feedback.md) · [D38](../../decisions/D38.md) · [D41](../../decisions/D41.md)

Use the existing cron with bounded, repeated passes as the first planning candidate. Compare more work per tick with a shorter cadence or a combination. Require capacity above 500 per hour at the representative workload and enough margin to clear a failed tick during continuing expirations. This is an evidence floor taken from the failing reproduction. Derive a documented envelope for the chosen schedule and batch sizes from measured drain, aggregate D1 charges and practical Worker limits. D1 Free allows 100,000 rows written per account per day and counts deletions as writes. Model shared daily headroom for creating, expanding and deleting a reading, its parts and trace, plus indexes, clearance and admission writes, and other workloads on the account. Show the daily row budget separately from the per-invocation query limit. Show how subsequent ticks recover missed or failed work and how operators see sustained saturation. Keep approved intake behavior and retention deadlines in force. [D39](../../decisions/D39.md) · [D45](../../decisions/D45.md) · [D1 limits](https://developers.cloudflare.com/d1/platform/limits/) · [D1 pricing and row charges](https://developers.cloudflare.com/d1/platform/pricing/) · [Workers limits](https://developers.cloudflare.com/workers/platform/limits/)

- **Count evidence.** Show that the selected schedule and tick budget drain the failing 500-per-hour workload over successive cohorts. Include a multi-batch initial backlog, new expirations during recovery, a failed tick or pass with partial completed work, and catch-up to no expired backlog. Verify the 50-query D1 Free limit per invocation by counting each D1 batch or standalone query once. Track statements within a batch separately for resource estimates. Twelve calls to a combined pass with two deletes and two count statements use 12 invocation queries and execute 48 SQL statements, before standalone probes or other work. [D1 batch accounting](https://developers.cloudflare.com/d1/platform/limits/#limits)
- **D1 evidence.** Exercise real cleanup statements and cascading deletes with a synthetic 500-reading cohort and representative persisted baseline and expansion parts. Include a heavy valid record shape or batch to test cascade costs. Check rows selected and written, including cascades and index charges where available, query plans, database time and batch behavior under concurrent invokes. Check exact-deadline access, non-expired data, successful atomic deletion, failure/retry and replay suppression. Use a seeded clock or aged fixtures to span scheduled hours without waiting for wall time.
- **Worker evidence.** Dispatch repeated scheduled events through local Wrangler with both a backlog and continuing expirations. Verify bounded invocation work, structured saturation and failure signals, and subsequent recovery. Use local measurements for regression evidence. A local wall-clock run and SQL statement count leave production CPU and shared daily headroom unverified. Document which production-equivalent resource and volume measurements remain necessary under the existing activation gates. Finite cleanup capacity cannot guarantee drainage at arbitrary sustained traffic.

## 5. Additional verification

| Finding | Evidence for re-verification |
| --- | --- |
| V003B-02 | Compare ordinary inaccessible and malformed decoded-capture cases for retrieval, expansion and deletion. Assert status, code, Thai copy, envelope/request-ID consistency, no-store and applicable CORS. Exercise a valid authorized request and D12 routing regressions. |
| V003B-03 | Assert representative event codes and allowed fields for bearer rejection, Turnstile refusal/error, IP limit, budget exhaustion, admission failure, provider failure and scheduled saturation/failure. Prove that different intake outcomes sharing HTTP 200 remain distinguishable. Check actual captured logs for the absence of synthetic markers for customer text, credentials, IDs, IP, raw paths and provider or configuration values. Confirm a caller-supplied request-ID marker cannot enter reading events. |
| V003B-04 | Assert exact official endpoint acceptance. Assert rejection before outbound dispatch for insecure schemes, alternate hosts, paths, ports, credentials, query and fragment configurations. Prove redirect refusal with an instrumented local transport target and zero credential-bearing requests at its destination. Exercise the deployed composition with the invalid setting and isolate loopback as fixture wiring. Preserve valid verification, fail-closed behavior before admission, model or draw, and the existing behavior of endpoints that do not use Turnstile. |
| Regression suites | Run workspace host tests, the reading D1 and Worker smoke suites, Rustfmt, host and wasm Clippy, and `make check`. Verify public master-data cache behavior and ordinary HTTP/authorization contracts. |

[D12](../../decisions/D12.md) · [D40](../../decisions/D40.md) · [D48](../../decisions/D48.md) · [D49](../../decisions/D49.md) · [OWASP guardrail](../../../.gb-sdlc/guardrails/security-owasp.md) · [Cloudflare Siteverify](https://developers.cloudflare.com/turnstile/get-started/server-side-validation/)

## 6. Owner checkpoint and planning choices

The owner confirmed the one-plan cut on 2026-12-11. Batch sizes, cadence, time budget, bounded backlog signal and the loopback adapter seam are technical choices for the planner. Use the current Worker and D1. Keep the evidence local, with synthetic data and providers.

The approved spec provides no all-traffic support target. If the owner wants a formal sustained-volume guarantee or a maximum physical cleanup lag beyond the demonstrated envelope, the owner must choose that target before promising it. An operational envelope for the existing platform can be stated with its measured capacity and saturation behavior. An enforced global product limit or more platform capacity requires a separate decision. The estimate assumes the operational envelope and keeps this remediation within the approved D39/D45 behavior.
