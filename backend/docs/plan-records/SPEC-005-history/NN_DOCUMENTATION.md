---
model: haiku
effort: low
reason: Write the verified endpoint and storage references.
---

# Document member history

Read 00_OVERVIEW.md. Run the following after 01_HISTORY. Expect six tests to pass and two nonempty files.

```sh
set -eu
node --test client/members/history.test.mjs
mkdir -p docs/knowledges/features docs/architectures
cat > docs/knowledges/features/member-history.md <<'DOC'
# Member history

A customer can save a live reading after signing in. POST /v1/member/history/{id} takes the current reading bearer in Authorization and the displayed member_id in an application/json object. The verified session chooses the owner. A changed account returns 403. A repeat by the owner still requires a valid proof. Successful saves return 204.

GET /v1/member/history lists up to 20 live readings newest first. Pass next_cursor as the cursor query parameter until the server returns null. An invalid cursor returns 400. GET /v1/member/history/{id} returns the [guest result](customer-reading-api.md) including any later expansion. Neither request needs a reading bearer.

After confirmation, DELETE /v1/member/history/{id} removes the reading, its traces, stage parts and history link. Success returns 204. Missing, expired or foreign readings return 404. All operations require the current member session. A lost session returns 401. Discard private data when identity changes.

Run `node --test client/members/history.test.mjs` from backend with Node 24. See [SPEC-005](../../specs/SPEC-005-customer-membership.md) and [storage](../../architectures/member-history.md).
DOC
cat > docs/architectures/member-history.md <<'DOC'
# Member history storage

Apply migration 0008 after 0007. The member_readings primary key permits one owner per reading. Its secondary index orders each member's links by original start second and reading ID. The cursor encodes both values. The owner predicate comes from the verified session on each request.

The save handler decodes a canonical 32-byte bearer and derives the verifier against the stored intake ID as in client/src/readings/store/proof.rs. Save and delete recheck the digest, session deadline, member and revocation in the write. The insert rechecks the verifier, intake and D1 deadline. A conflict can update only the same owner's link. No mutation extends expiry. Reads and deletion require expires_at greater than unixepoch().

The [reading session store](reading-session-store.md) retains the only rendered result. A single owner-filtered query reads stage parts and manifests together. The handler checks part order, lengths, SHA-256 and record fields before projecting the guest response. Corrupt data returns 503. Keep client/members/history.mjs aligned with engine-a/src/reading_records.rs and client/src/routes/readings.rs when changing the format. Existing deletion and cleanup cascade to links.
DOC
test -s docs/knowledges/features/member-history.md
test -s docs/architectures/member-history.md
npm --prefix client run check:members
```
