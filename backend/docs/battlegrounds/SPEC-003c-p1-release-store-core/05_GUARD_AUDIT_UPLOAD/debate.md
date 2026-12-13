# Battleground Debate Record

- **Plan**: `SPEC-003c-p1-release-store-core`
- **Task**: `05_GUARD_AUDIT_UPLOAD` (also governs tasks 06 and 07, which reuse the same guard and evidence statements)
- **Date**: 2026-12-12
- **Status**: RESOLVED

## 1. The Conflict / Decision Point

Two linked choices for the shared write planners:

1. **Evidence writes.** A category group confirmation covers about 2,400 fields of a launch release; a source copy or a draft replace can keep several thousand evidence rows. `knowledge-local` writes one statement per evidence row.
2. **Guard scope.** `knowledge-local` guards every write with `release_matches` (state, revision, `evidence_generation`, payload digest compared as a blob). The planners could keep that or guard only what the review state machine needs.

D1 limits that apply inside one `batch()`: 100 bound parameters per statement, 100 KB of SQL per statement, 2,000,000 bytes per string or blob value. One batch counts as one query (D58).

## 2. Competing Options

### Option A: knowledge-local parity
- **Advocate**: Contender Agent A (sonnet / medium)
- **Proposal**: one upsert per evidence row with the digest as a blob parameter; replace deletes each changed field with its own `DELETE`; every guard uses the full `release_matches` including `evidence_generation`.
- **Security (#1)**: Every statement is a small static text. The guard also rejects a write after any evidence change. Blob comparison of the digest has no encoding step.
- **Technical Debt (#2)**: Same statement shapes as the current CLI, so p2's re-point is a direct swap.
- **Speed (#3)**: Simple per statement, but a group confirmation becomes about 2,400 statements in one batch. The advocate conceded that the per-batch statement ceiling is unverified. If a batch must be chunked, atomicity across chunks is lost, which is the option's most serious weakness. A concurrent confirmation of another group also fails unrelated writes with a stale-evidence conflict that the Shared Contract's `StoreError` has no variant for.

### Option B: bulk `json_each` evidence and minimal guards
- **Advocate**: Contender Agent B (sonnet / medium)
- **Proposal**: one `INSERT ... SELECT ... FROM json_each(?3) WHERE true ON CONFLICT ... DO UPDATE` per up to 1,000 rows. The row data is a JSON array of `{record, field, actor_id, confirmed_at_unix_ms, review_ref}`. The 32-byte digests are concatenated into one blob parameter and read with `substr(?2, CAST(key AS INTEGER) * 32 + 1, 32)`. Replace deletes all evidence of the release and reinserts the kept rows with their original actor, time and reference. Guards compare state, revision, digest as `hex(payload_digest) = ?` text and, for switches, the active pointer.
- **Security (#1)**: All values are bound; the SQL text is static. One batch stays atomic at any field count, so no partial evidence can commit. A short or misaligned digest slice fails the `length(value_digest) = 32` CHECK and aborts the batch. The guard is sufficient because evidence changes only by confirming an `in_review` release, a confirmation only adds evidence for current values, and every state change increments the revision. A text hex comparison avoids depending on blob binding from wasm for the guard (estimate note 3).
- **Technical Debt (#2)**: O(1) statements per operation, which follows the project rule "child rows through `json_each`, never one statement per key" (code-standards, SPEC-002b). Weaknesses: the SQL differs from today's CLI; the minimal guard rests on a state-machine invariant that must be documented and tested.
- **Speed (#3)**: Three SQL constants for evidence. Planner tests check the JSON and blob pairing.

## 3. Outcome & Winning Rationale
- **Winner**: Option B, with two safeguards from A's critique.
- **Justification**:
  - **Security**: B keeps every write in one atomic batch at any size; A's only scalable path, chunking, breaks atomicity, and the spec requires that a failed write leaves nothing partial. A's extra `evidence_generation` guard protects no reachable state: draft evidence only changes by upload, which bumps the revision, and `in_review` evidence only grows by valid confirmations. A concurrent confirmation therefore never makes a publish unsafe. A's concern about wrong-row digests is addressed by building the JSON and the blob from the same slice in one function, with a test that checks `blob.len() == 32 * items`.
  - **Technical Debt**: B follows the existing `json_each` rule and needs no stale-evidence error variant outside the Shared Contract.
  - **Safeguards adopted**: (1) each evidence statement holds at most `EVIDENCE_ROWS_PER_STMT = 1000` rows, so every bound value stays below about 600 KB, far under 2,000,000 bytes, while all statements stay in the one batch; (2) the guard module documents the invariant, and tasks 05 to 07 test it with a real SQLite run during planning (below) and in p3's real-D1 suite.
- **Verified during planning** (sqlite 3.43.2, scratch copy, not in the repo): the rendered literal batches of upload, submit, a stale submit replay, a confirmation of every group plus card, status and template records (more than 1,000 rows, so two evidence statements), publish, source copy, replace, delete and rollback ran against migrations 0001 and 0003. Failed guards rolled back with `CHECK constraint failed: knowledge_guard_passed` and left no audit row. Exactly 8 audit rows remained for 8 committed writes. Every `value_digest` had `typeof` `blob`. p3 must repeat the `substr` blob and upsert check on local D1 through bound parameters (its task 2 spike).
