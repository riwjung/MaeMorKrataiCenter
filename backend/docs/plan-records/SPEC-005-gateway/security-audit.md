# SPEC-005 local verification · 2026-12-21

PASS for the approved local scope under D61. Identity, history and gateway were reviewed together. No live sign-in, deployment or payment operation. Before onboarding a real provider verify callback registration, platform log handling, actual provider consent and cross-device behavior on the selected HTTPS host.

## Evidence

- Cases 1–3. Node 24, `npm --prefix client run test:members`. Five identity tests use isolated SQLite and simulated provider responses including fresh signed Google fixtures. They cover disabled providers, cancellation, provider separation, issuer and nonce, replay, wrong claims, expired sessions, revocation and rotation.
- Cases 4–6. Six history tests cover stale account, proof validity, concurrent ownership, revocation at mutation time, stable tied pages, subsequent expansion, Thai multipart reconstruction, expiry and deletion. A gateway test covers wrong origins, paths, body limits, throttling and redacted responses. All 12 passed. Biome completed with informational style suggestions.
- Local D1. Applied migrations through 0008 to isolated Wrangler storage. Used synthetic members, reading records from Engine A fixtures and a local frontend binding to the client Members entrypoint. curl confirmed guest 401 for history, foreign Origin 403, explicit save 204, list and detail 200, second account read and delete 404, owner deletion 204, subsequent detail 404, logout 204 and invalidated session 401.
- Cases 7–8. Chrome at 360 px verified sign-in form, saved results, account switch, failed session refresh, retry, cancellation and confirmation of delete, and logout. The reading regression at 390 px checked guest progress, a separate sign-in tab link, explicit save, bearer header and member-only body. At 375 px the HTTPS local Worker run exercised the Google redirect and cancelled callback, a seeded test session, real D1 save, detail, deletion and cookie expiry. The local test shim restored the exact loopback HTTPS Origin rewritten by Wrangler to HTTP. No application origin exception. No external provider traffic.
- Frontend typecheck, flagged Next build, 8 data tests, 8 Worker tests, 4 insight tests and members-local dry run passed. Rust workspace tests passed with 651 successes and 171 ignored by default. Rustfmt, host Clippy, make check and worker-target WASM Clippy passed. The generic verifier command also targeted local Unix utilities and failed on unsupported WASM APIs. Used the repository CI exclusions for create-user, seed-build, d1-local and knowledge-local. No change to the check policy or tooling. The admin route test now matches the existing protected quota endpoint.

## OWASP review

| Area | Control verified |
|---|---|
| A01 Access | The public Rust router remains separate. Both gateways limit routes. History queries require a live member and owner scoping. Save also requires the current reading proof. |
| A02 Cryptography | Web Crypto randomness and digests, Secure host-only cookies, HTTPS providers, no retained provider tokens. |
| A03 Injection | D1 parameters, constrained path formats, no HTML rendering of user data. |
| A04 Design | One-time state, unique ownership, guarded atomic mutations, unchanged reading expiry and guest deletion cascade. |
| A05 Configuration | No production defaults for providers. Strict origin, no cross-origin credential support, bounded input, private no-store, nosniff and referrer controls. |
| A06 Components | No new runtime package. Existing Wrangler and Node tooling. Biome version pinned for checks. |
| A07 Authentication | PKCE, browser-bound state, nonce, provider verification, short-lived login, rotation, revocation and throttling. |
| A08 Integrity | Verified Google signature and provider claims, official LINE verification, canonical proof, stage manifests and strict result projection. |
| A09 Logging | Member errors include request ID, code and generic message. Application logs contain only request ID, method, status and a failed-login marker. Platform logging requires a separate redaction check before activation. |
| A10 SSRF | Fixed provider token, verification and key endpoints with redirects rejected. Service destination comes from the private binding. |

The gateway follows D04 error and access controls. D61 defines the customer identity boundary. The existing guest proof, results, staff roles and quota policy remain unchanged. See [API contract](../../../../docs/api/client/membership.md).
