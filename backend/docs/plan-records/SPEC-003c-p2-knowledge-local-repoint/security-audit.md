# Security audit: SPEC-003c-p2-knowledge-local-repoint

- **Date**: 2026-12-13
- **Verdict**: PASS (no high or critical finding; SPEC-003c verified as a whole)
- **Full report**: [SPEC-003c verification report](../SPEC-003c/SPEC-003c-VERIFICATION-REPORT.md)

The OWASP section of the SPEC-003c verification covers all five plans together and is copied here.

## OWASP Top 10 (guardrail `security-owasp.md`)

No high or critical finding. No OWASP category fails.

| Category | Result | Findings |
| :--- | :---: | :--- |
| A01 Broken Access Control | PASS | Role extractor is the first argument of all twelve handlers, deny by default. Store ports carry no role check, so the route layer is the only gate (informational, matches the master-data pattern). Uniform `Reading not found.` 404 for unknown, expired, deleted and malformed IDs, with no audit row and an identical body (verified on the Worker). Trace reads cannot be attributed to a missing audit row: every read statement is anchored on the audit insert of the same batch. |
| A02 Cryptographic Failures | PASS | Cursor is HMAC-SHA256 over a 32-byte payload, key derived by HMAC from `KEY_ENCRYPTION_KEY` with a fixed label, tag compared in constant time (`verify_slice`) before the payload is used, version and filter flag checked, token length checked. No secret in source. Info: the cursor key reuses the KEK, so rotating it invalidates cursors (documented, P5-PS3). |
| A03 Injection | PASS | Every statement is a constant with bound parameters; no `format!` builds SQL text in the new code (grep checked; the only `format!` hits are in test code); release JSON and evidence travel as bound params through `json_each`; no `unwrap` or `expect` on request data outside tests. Low, informational: validator diagnostics return a schema path, and the shape check can include a submitted JSON key name in `record`. A probe with a 1.5 MB top-level key returned a 209-byte generic 400, so there is no amplification there. Nested paths were not probed and the response only reaches the authenticated uploader. |
| A04 Insecure Design | PASS with one Low | Guard statement plus `CHECK` makes revision, state, digest and active-pointer checks atomic with the change and the audit row; at most two attempts then a 409 busy; the re-read after a failed batch reports the specific rule error. **Low (L1)**: the security middleware buffers the whole body (up to 2 MiB on the upload route) before the auth extractor runs, so an unauthenticated caller gets a 413 or consumes buffering before a 401. Bounded by the cap and by Cloudflare's edge; see S2. |
| A05 Security Misconfiguration | PASS | `no-store`, `nosniff`, referrer policy on every response including 413 and 405; CORS allowlist unchanged; Origin check on state-changing methods; no new bindings, vars or dev credentials; `wrangler` pinned to 4.172.1 with `npm ci`. |
| A06 Vulnerable Components | PASS, not scanned | No new third-party crate in `admin`, `engine-a` or `knowledge-store` (only workspace path crates); `Cargo.lock` adds local crates, `subtle` and `tokio` (client, SPEC-003b) and a patch bump of `serde_json` 1.0.154 to 1.0.157. `cargo audit` and `cargo deny` are not installed, so no automated CVE scan ran (S9). |
| A07 Authentication Failures | PASS | No new auth path; routes reuse the JWT extractor with the DB-backed role and `is_active` check. Info: no per-user rate limit on the new routes (the existing limiter covers login). |
| A08 Software and Data Integrity | PASS | Whole-release validation before write; stored release verified by size and digest on read (`a_damaged_chunk_is_corrupt_and_never_served`); stage text verified by manifest bytes, part count and SHA-256 before decoding; typed decode of traces; signed cursor. |
| A09 Security Logging and Monitoring | PASS | One audit event per committed write with release ID and revision only (checked: no release content, no review reference, no `four_weights`); trace reads audited with reading ID only; error bodies are generic (`SERVICE_UNAVAILABLE`, `INTERNAL_ERROR` with `internal_detail` kept out of the body; a stored reading with inconsistent stage records returned a `code, message, request_id` envelope on the Worker). Accepted and documented: the trace audit row commits before decoding, so a corrupt reading is a 500 with an audit row. No audit retention job (out of scope). |
| A10 SSRF | PASS | The new code makes no outbound request (no fetch, no URL input). |

