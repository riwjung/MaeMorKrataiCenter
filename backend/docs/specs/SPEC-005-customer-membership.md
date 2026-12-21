---
id: SPEC-005
status: COMPLETED
verified_scope: local-only
spectre_audit: PASSED
complexity: complex
---

# Customer membership and saved readings

## 1. Scope

TODO-005. Customers can sign in with LINE or Google, see their provider and profile name, sign out, save a reading by choice, and read or delete their saved results from another device. Guests keep the current flow. No credit ledger, checkout, account merging, admin login changes, new engine, reminders or paid services. Existing anonymous sessions are never scanned for matches.

## 2. Research & Spikes (Linked)

[Login and session review](../researches/2026-12-20-member-login.md). Migration 0004 keeps each reading for 30 days from its start. The existing capability authorizes the guest result. It does not authorize access to a member profile. See the [client contract](../../../docs/api/client/membership.md).

## 3. Requirements

- When the customer chooses a configured provider, the client service shall initiate a server-side authorization code flow. Use a single-use browser-bound state with five-minute expiry, PKCE S256, nonce, exact callback and issuer, signature, audience, expiry and subject checks. Reject cancelled, mismatched, expired and replayed responses. Use only the provider and stable subject for identity. Give the customer a separate D1 identity isolated from staff, with a display name and no password, email or retained provider tokens.
- When authentication succeeds, the service shall replace any prior session with an opaque random cookie lasting at most seven days. Store only the session digest. The same-origin gateway shall forward only allowed routes to the configured client service. Enforce Secure, HttpOnly, host-only, SameSite=Lax cookies, exact Origin for mutations, no-store, bounded requests and rate limits. Login callback uses the state binding. On logout revoke server-side and expire the cookie. Do not log codes, cookies, bearer values, raw questions or provider credentials.
- While a valid member and a live reading proof are both present, an explicit save shall link the authenticated member to the reading in D1, using an atomic unique reading association. Match the account shown at confirmation. Reject a stale account or invalid proof. Repeating a save by the same owner is harmless. Another account cannot claim an existing link.
- When a member requests history, the service shall return only their live linked readings, newest first, paged by a stable cursor with at most 20 entries. Detail returns the stored server output and any subsequent fourth card without drawing again. Never persist raw questions, tab-only topic notes or extra result copies. Reuse expiry from the original session without renewal.
- When an owner confirms deletion, the service shall delete that reading and dependent records atomically. Original guest deletion and expiry also remove links. A foreign, deleted or expired reading returns the same 404. Invalidate displayed private data on logout, loss of session, browser restoration or a changed account.
- When login is unavailable, the app shall show a Thai explanation and allow guest use. The client must work on narrow mobile screens. A guest with a live draw can sign in separately and explicitly save after returning without putting a reading proof in a URL.

## 4. Acceptance and audit cases

1. Given guest access, when login is unavailable or cancelled, then no identity or link appears and the original reading remains usable.
2. Given two providers reporting the same name, when each signs in, then their accounts and histories remain separate. A repeated subject uses the same account.
3. Given a forged or replayed callback, wrong origin, expired cookie or revoked member, when a private action arrives, then no link or new session is issued.
4. Given two concurrent saves, when they complete, then there is one owner and one history row. Missing or wrong proof cannot create a link.
5. Given another device using the same provider account, when opening a result, then the stored cards, text, release and expiry match. A different member cannot view or delete it.
6. Given two pages with tied timestamps, when paging, then there are no duplicate or missing entries. Deleted or expired items are inaccessible immediately.
7. Given a user who logs out or changes accounts, when navigating back, then no old result is exposed by the member UI. A failed load offers retry. No analytics, local storage or API envelope exposes the question or a reading secret.
8. Given a 360 px viewport, when signing in, saving, revisiting or confirming deletion, then controls stay visible and the guest route remains available.

## 5. Spectre review

| Criterion | Result |
|---|---|
| Assumptions | The proposed providers, distinct identities, private opt-in and 30-day expiry received owner approval. The design does not presume credentials are available. |
| Edge cases | Cases 1–7 cover cancellation, credential replay, races, account changes, expiry, paging and deletion. |
| EARS | Each requirement states a trigger or condition and an observable response. |
| Acceptance | Given, when and then scenarios include privacy failures and mobile use. |
| Boundaries | No historical linking by guesswork, staff access, commerce, retention extension or deployment. |
| OWASP design | Identity binding, session invalidation, same-origin mutation checks, object authorization, minimal data and no-store are required. Verify the implementation separately before rollout. |

Design review passed. Owner approved SPEC-005 on 2026-12-20. See D61. No authorization for cloud changes.

[Local verification and security review](../plan-records/SPEC-005-gateway/security-audit.md), 2026-12-21. Live OAuth onboarding and deployment remain separate.
