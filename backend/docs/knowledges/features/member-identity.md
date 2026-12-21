# Customer sign-in

[Decision D61](../../decisions/D61.md) and [SPEC-005](../../specs/SPEC-005-customer-membership.md) cover local implementation. See the [client contract](../../../../docs/api/client/membership.md).

GET /v1/member/session returns providers and the current member or null. Submit a same-origin POST form to /v1/member/login/line or /v1/member/login/google. The provider returns to the corresponding /v1/member/callback/line or /v1/member/callback/google URL on MEMBER_ORIGIN. After verification the browser returns to /account/. A rejected callback uses /account/?login=failed. Guests can keep using an existing reading. Signing in never saves it automatically.

POST /v1/member/logout revokes this browser session and clears both cookies. A new login replaces the session presented on the callback. Other devices have independent sessions. Treat display_name as untrusted text and use only the verified session for authorization. Never log callback queries, cookies or any provider credentials.

Run node --test client/members/identity.test.mjs from backend using Node 24. The in-memory SQLite tests mock the network, sign fresh Google fixtures and check the LINE verification request. Live provider registration requires separate approval. Use synthetic sessions for local browser tests.
