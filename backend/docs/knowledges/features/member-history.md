# Member history

A customer can save a live reading after signing in. POST /v1/member/history/{id} takes the current reading bearer in Authorization and the displayed member_id in an application/json object. The verified session chooses the owner. A changed account returns 403. A repeat by the owner still requires a valid proof. Successful saves return 204.

GET /v1/member/history lists up to 20 live readings newest first. Pass next_cursor as the cursor query parameter until the server returns null. An invalid cursor returns 400. GET /v1/member/history/{id} returns the [guest result](customer-reading-api.md) including any later expansion. Neither request needs a reading bearer.

After confirmation, DELETE /v1/member/history/{id} removes the reading, its traces, stage parts and history link. Success returns 204. Missing, expired or foreign readings return 404. All operations require the current member session. A lost session returns 401. Discard private data when identity changes.

Run `node --test client/members/history.test.mjs` from backend with Node 24. See [SPEC-005](../../specs/SPEC-005-customer-membership.md) and [storage](../../architectures/member-history.md).
