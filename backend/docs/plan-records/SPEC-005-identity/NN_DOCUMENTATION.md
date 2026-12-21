---
model: haiku
effort: low
reason: Exact documentation provided
---

# Identity documentation

Read 00_OVERVIEW.md first. Execute only this task. No behavior change. Check file contents and rerun the module suite.

```sh
set -eu
mkdir -p docs/knowledges/features docs/architectures
cat >docs/knowledges/features/member-identity.md <<'FEATURE'
# Customer sign-in

[Decision D61](../../decisions/D61.md) and [SPEC-005](../../specs/SPEC-005-customer-membership.md) cover local implementation. See the [client contract](../../../../docs/api/client/membership.md).

GET /v1/member/session returns providers and the current member or null. Submit a same-origin POST form to /v1/member/login/line or /v1/member/login/google. The provider returns to the corresponding /v1/member/callback/line or /v1/member/callback/google URL on MEMBER_ORIGIN. After verification the browser returns to /account/. A rejected callback uses /account/?login=failed. Guests can keep using an existing reading. Signing in never saves it automatically.

POST /v1/member/logout revokes this browser session and clears both cookies. A new login replaces the session presented on the callback. Other devices have independent sessions. Treat display_name as untrusted text and use only the verified session for authorization. Never log callback queries, cookies or any provider credentials.

Run node --test client/members/identity.test.mjs from backend using Node 24. The in-memory SQLite tests mock the network, sign fresh Google fixtures and check the LINE verification request. Live provider registration requires separate approval. Use synthetic sessions for local browser tests.
FEATURE
cat >docs/architectures/member-identity.md <<'ARCH'
# Member identity in the client Worker

Migration 0007 adds members keyed by a UUID with unique provider and subject, member_flows for five-minute state and member_sessions for seven-day sessions. Both access checks use D1 time. Starting a login prunes up to 32 expired records per temporary table. A non-null members.revoked_at blocks existing sessions at read and mutation time and prevents new issuance. The login transaction updates the display name, issues a session and deletes the previous digest. No staff records or reading proofs enter the transaction.

Set MEMBER_ORIGIN to the canonical frontend HTTPS origin without a trailing slash. Use paired GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET or LINE_CHANNEL_ID and LINE_CHANNEL_SECRET bindings. Register the exact callback URL for each provider. Missing pairs disable that provider. Keep credentials outside source control.

The browser carries random __Host-mmk-flow and __Host-mmk-session cookies. Both require Secure, HttpOnly, SameSite=Lax and Path=/ with no Domain. A matching provider, browser digest and state digest consume the nonce exactly once. The Worker derives the PKCE verifier from the browser secret and sends the S256 challenge. It checks [Google OpenID Connect](https://developers.google.com/identity/openid-connect/openid-connect) signatures using Web Crypto with fixed Google JWKS and calls [LINE verification](https://developers.line.biz/en/reference/line-login/#verify-id-token) over HTTPS. Both paths require the configured issuer, audience, nonce, valid timestamps and a subject. Only the display name and provider identity enter the member record. The Worker discards provider tokens.
ARCH
grep -q '/v1/member/logout' docs/knowledges/features/member-identity.md
grep -q 'member_sessions' docs/architectures/member-identity.md
cat >> docs/knowledges/code-standards.md <<'STANDARDS'

## Customer membership JavaScript

Use Node 24 and in-memory SQLite. Run npm --prefix client run test:members and npm --prefix client run check:members from backend. The latter checks the Worker modules and tests with Biome 2.4.8. Use synthetic providers and no live credentials.
STANDARDS
cat >> docs/architectures/tech-stack.md <<'STACK'

## Membership checks

Node 24 runs the client Worker membership suite with npm --prefix client run test:members. Run npm --prefix client run check:members for Biome 2.4.8.
STACK
npm --prefix client run check:members
node --check client/members/identity.mjs
node --test client/members/identity.test.mjs
```
