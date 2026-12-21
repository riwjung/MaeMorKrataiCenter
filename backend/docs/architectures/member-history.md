# Member history storage

Apply migration 0008 after 0007. The member_readings primary key permits one owner per reading. Its secondary index orders each member's links by original start second and reading ID. The cursor encodes both values. The owner predicate comes from the verified session on each request.

The save handler decodes a canonical 32-byte bearer and derives the verifier against the stored intake ID as in client/src/readings/store/proof.rs. Save and delete recheck the digest, session deadline, member and revocation in the write. The insert rechecks the verifier, intake and D1 deadline. A conflict can update only the same owner's link. No mutation extends expiry. Reads and deletion require expires_at greater than unixepoch().

The [reading session store](reading-session-store.md) retains the only rendered result. A single owner-filtered query reads stage parts and manifests together. The handler checks part order, lengths, SHA-256 and record fields before projecting the guest response. Corrupt data returns 503. Keep client/members/history.mjs aligned with engine-a/src/reading_records.rs and client/src/routes/readings.rs when changing the format. Existing deletion and cleanup cascade to links.
