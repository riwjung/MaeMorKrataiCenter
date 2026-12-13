# Release storage and activation

Migration 0003 owns `knowledge_releases`, `knowledge_chunks`, `knowledge_evidence`, `knowledge_active` and the write guard table. Release bytes are valid v1 JSON, stored in ordered 32 KiB chunks, and read back through the same validator. Stored length and digest are checked on every release read. Import compares canonical typed bytes for same-ID replay. Names and relationship statuses live inside each release.

The local adapter invokes the pinned Wrangler binary with a temporary private config, private SQL file and local state. An advisory lock serializes invocations against the same state directory. A batch writes one release header followed by every chunk. Text and blobs use typed hex literals and numeric values are emitted from checked integers. Failures return fixed messages and safe field diagnostics.

Release edits and review transitions compare the expected revision. Evidence identifies a confirmed field by its canonical digest and retains only exact matching fields after edits or copies. Publish checks readiness and atomically verifies the reviewed content, evidence generation and expected active generation. Rollback decodes the previously published target and verifies its chunks, digest and release ID before switching. The switch uses the verified header and expected active generation. Every switch increments the active generation, including returning to the same release ID after an intervening switch.

SPEC-003b will supply session pinning and the public intake path. SPEC-003c will supply actor authorization and network transport for revision and activation operations. Both use the release invariants above.

## Shared store crate (SPEC-003c)

The release rules above now live in `backend-knowledge-store` ([knowledge store](../knowledges/features/knowledge-store.md)). The admin Worker executes its statement batches through D1 `batch()`, and `knowledge-local` renders the same statements to literals. Guards compare state, revision, payload digest and, for switches, the active pointer; evidence generation is no longer part of a guard because evidence changes only by confirming an `in_review` release. Every admin write appends one audit row as the last statement of its batch.

## Local CLI on the shared store (SPEC-003c p2)

`tools/knowledge-local` no longer builds release SQL. It calls the `backend-knowledge-store` planners and decoders and renders each batch to literal SQL for one atomic Wrangler script. Local D1 now also applies `0001_init_auth.sql`, so every local write leaves one `audit_events` row with actor `knowledge-local`. See [knowledge-local on the shared release store](../knowledges/features/knowledge-local-shared-store.md).
