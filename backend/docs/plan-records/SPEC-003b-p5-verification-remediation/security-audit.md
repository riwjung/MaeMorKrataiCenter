# SPEC-003b security re-verification

- **Date** 2026-12-12 (Asia/Bangkok)
- **Result** PASS for the SPEC-003b changes. V003B-01 through V003B-04 are closed.
- **Scope** Customer reading API and p5 changes. [Verification evidence](../SPEC-003b/SPEC-003b-REVERIFICATION-REPORT.md) · [Prior findings](../SPEC-003b/SPEC-003b-VERIFICATION-REPORT.md)

| OWASP category | Disposition |
| --- | --- |
| A01 Broken access control | Saved-reading proof and D1 deadlines govern all three operations. The uniform response gives no session existence signal. Host and loopback verification exercised valid authority, invalid authority, malformed path captures and inaccessible sessions. |
| A02 Cryptographic failures | System entropy and the stored verifier remain in the existing authority path. Worker test keys and proofs are synthetic. Production secrets remain environment bindings. |
| A03 Injection | SQL keeps fixed statements and bound values. Route handlers use typed payloads and customer text stays within JSON. Structured events serialize fixed variants and server-owned fields. |
| A04 Insecure design | Scheduled cleanup commits bounded independent batches and can recover partial progress. Actual D1 and Worker tests cover concurrent requests, cascades, missing or expired access, failure and recovery. Capacity evidence covers the tested workload. |
| A05 Security misconfiguration | An invalid configured Siteverify destination fails closed before a secret-bearing request. The fixture-only path exists in the temporary test bundle. Saved-reading no-store and CORS were checked on localhost. |
| A06 Vulnerable components | Both dependency locks match the previous verification byte for byte, and the remediation introduces no dependency. Existing Rust advisories remain tracked in TODO-006. |
| A07 Identification and authentication failures | The guest path preserves Turnstile refusal and error semantics before admission. Authorized access and replay still depend on the scoped proof and applicable deadlines. |
| A08 Software and data integrity | D1 batches retain atomic update and cascade semantics. Release and policy identity still use reviewed digest and generation checks. Worker and policy tests use isolated state. |
| A09 Security logging and monitoring failures | Captured Worker events use a closed outcome vocabulary, server-generated IDs for HTTP and aggregate counters for cron. Tests detect leakage of synthetic private values and failure text. |
| A10 Server-side request forgery | The production transport dispatches only to the official Siteverify URL. Manual redirect handling was confirmed using a real local 307 and an untouched target. |

## Inherited findings

The 2026-12-11 lock review and npm result still apply to the identical versions. The reading transport avoids the affected URL-origin path. The ongoing maintenance and admin crypto findings are recorded in [TODO-006](../../../TODO.md#todo-006-hardening-clippyrustfmt-https-url-guard-audit-logs-timing-parity-cargo-audit). [chrono advisory](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) · [crypto-bigint advisory](https://rustsec.org/advisories/RUSTSEC-2026-0387.html) · [rsa advisory](https://rustsec.org/advisories/RUSTSEC-2023-0071.html) · [url advisory](https://rustsec.org/advisories/RUSTSEC-2026-0592.html)
