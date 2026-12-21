# SPEC-005 plan audit

Verdict ALIGNED. The orchestrator finished the review after the audit helper stopped. Check all commands from backend. Order identity 01, identity NN, history 01, history NN, gateway 01, gateway NN. The shared contract now covers the third integration slice.

- Identity owns migration 0007, session authentication, two host cookies and the Node 24 harness. Drop the trigger to comply with the seed-build DDL allowlist. current checks revoked_at. Use a transaction to clear sessions if revoking an identity.
- History follows 0007, inserts links in migration 0008, tests with the identity tables and uses sessionDigest to check mutation authority again within SQL. Read the immutable Rust record fixtures. No duplicate guest output.
- Gateway has a dedicated entrypoint and receives the original request URL and Origin. Body limit 1024 bytes. No data in request logs. Identity covers cases 1–3, history cases 4–6 and gateway enforces origin and limits. The frontend test-members and test-reading scripts cover the mobile flows and guest use in cases 7–8. Verify browser account changes, local D1 and Rust regression before marking complete.
- No code dependency on real credentials. All tests use synthetic records. Retain service binding opt-in and no cloud operations.

During execution Biome interpreted the explicit nested config as a second root. Run Biome from client/members to keep one config. Rechecked five identity tests. Documentation tasks can run concurrently with the next implementation after their own feature tests pass. They write separate files.

Local regression correction. The existing admin OpenAPI contract and live Rust router both define GET /v1/admin/ai-quota. The pre-existing SPEC-002b surface table omits that protected route. Include it in route, unauthorized and disallowed-method checks. Keep the 29 master-data operation count separate from quota reporting. No change to runtime permissions.
