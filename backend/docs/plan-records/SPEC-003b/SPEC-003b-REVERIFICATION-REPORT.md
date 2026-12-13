# SPEC-003b re-verification

- **Date** 2026-12-12 (Asia/Bangkok)
- **Verdict** PASS. All four initial findings are closed for local verification.
- **Scope** All 30 tasks across the five executed plans, including the four findings from the first verification. [Approved customer API specification](../../specs/SPEC-003b-customer-reading-api.md) · [Initial verification](SPEC-003b-VERIFICATION-REPORT.md) · [Acceptance and execution audit](SPEC-003b-PLAN-AUDIT.md) · [Remediation plan audit](SPEC-003b-REMEDIATION-PLAN-AUDIT.md) · [p5 execution evidence](../SPEC-003b-p5-verification-remediation/execution-evidence.md)

## Verification results

| Local check | Result |
| --- | --- |
| `make test` and `cargo test --workspace --locked` | 440 passed in both runs, zero failures, 108 ignored by the host suite. |
| `make test-d1-reading` | 18 passed in the final executable build, including 17 store cases and one admission case. Re-verification reused this execution evidence because Task 06 changed documentation only. |
| Local policy CLI installation test | One separate isolated D1 installation and reopen case passed. |
| `make smoke-reading-local` and independent loopback verification | Both passed with a synthetic release and providers. Independent curl verified the three malformed-capture responses on the local Worker. |
| Rustfmt, host Clippy, wasm32 Clippy and `make check` | All passed with warnings denied. Wasm uses the same host-only crate exclusions as the backend Makefile. |
| OpenAPI contract and acceptance evidence | Version 0.3.0, all six SPEC-003b operations and valid internal references. All 59 acceptance rows and 60 source test or harness references resolve. |

## Initial findings and evidence

| Finding | Result and evidence |
| --- | --- |
| V003B-01, AC45 retention | Independent indexed batches remove committed counts while failed work remains eligible. The Worker test supplies 500 new expirations per stream across twelve synthetic five-minute ticks with a seeded backlog. One failed pass preserves 25 already committed reading deletes, clearance work proceeds, and subsequent ticks empty the backlog. Two overlapping scheduled requests remove 240 readings and 900 clearances in total while preserving live rows and their dependent data. The separate D1 test drains a 500-reading cohort including a heavy valid saved reading. |
| V003B-02, AC47 uniform denial | Axum's malformed capture regression changed from a framework 400 to the shared Thai `404 NOT_FOUND` for retrieval, expansion and deletion. Live local HTTP checks cover the envelope, server-owned request ID, no-store and CORS. Existing authorized responses and D12 method behavior remain covered. |
| V003B-03, A09 event visibility | Actual local Worker output includes fixed outcomes for saved denial, Turnstile refusal and unavailability, IP limit, budget, admission, provider outcomes and scheduled saturation/failure. HTTP events carry server-generated request IDs. Scheduler events carry bounded counts. Synthetic private markers stay out of application logs, customer results and applicable stored payloads. |
| V003B-04, A05/A10 Siteverify egress | The exact official Siteverify URL is validated before request construction. A wrong setting returns the existing unavailable response before provider or admission work. The local Siteverify returned one real 307 and the redirect target received zero requests. |

## Acceptance, decisions and launch prerequisites

The [59-scenario coverage map](SPEC-003b-PLAN-AUDIT.md#3-acceptance-coverage) records the original tests. The table above updates the affected evidence. D39 and D45 govern immediate expiry, durable deletion and retry. D12, D40 and D49 govern matched reading routes, guest authority and the localized response. D41, D48 and D50 still control activation and provider billing evidence. The four p5 runtime changes fit the approved behavior in D51. [D39](../../decisions/D39.md) · [D45](../../decisions/D45.md) · [D49](../../decisions/D49.md) · [D51](../../decisions/D51.md)

The local runs use isolated D1, a synthetic release and policy, and synthetic providers. The launch gate retains representative Worker CPU, D1 batch duration and size, daily account headroom and backlog age measurements. The [deployment runbook](../../deployment.md) records the tested workload and Free-tier limits. Live inference, staging deployment and customer activation require their existing approvals. The owner trace API remains SPEC-003c.

## Security disposition

[OWASP review and dependency notes](../SPEC-003b-p5-verification-remediation/security-audit.md).
