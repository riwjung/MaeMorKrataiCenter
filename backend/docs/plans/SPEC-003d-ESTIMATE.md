# Plan estimate for SPEC-003d

- **Spec** [Bounded knowledge release uploads](../specs/SPEC-003d-bounded-knowledge-upload.md)
- **Created** 2026-12-14
- **Decision** [D60](../decisions/D60.md)
- **Complexity** Complex due to persistent validation state, transactional promotion and evidence concurrency.

## Plans

| Plan | Scope | Estimated tasks |
|---|---|---:|
| 1. Resumable upload and draft commit | Versioned hashing and lexer checkpoints, parity with Engine A, upload job schema and guarded operations, raw-part and control routes, additive OpenAPI contract, synthetic local and staging tests. | 8 |
| 2. Review and publication on Free | Digest-keyed readiness and evidence lookup, legacy projection backfill, paged diagnostics and download if required, evidence confirmation and atomic publication, admin UI resume, staging measurements and D59 rollout evidence. | 8 |

Plan 2 can design against the shared contract while Plan 1 runs. Execution of the UI integration and publication gate depends on Plan 1. The first Admin Worker benchmark measures authenticated no-op, progress, transfer, validation and commit paths before the full browser integration. If the authenticated baseline itself misses 10 ms, profile that path first and retain every current authorization and revocation check.

## Shared contract

| Item | Producer | Consumer | Requirements |
|---|---|---|---|
| Upload job identity and receipt | Plan 1 | Plan 2 browser | Server-generated opaque job ID bound to the authenticated actor. Idempotency key identifies the same create intent. Receipt contains release ID, state and resulting revision. |
| Status and progress | Plan 1 | Plan 2 browser | Explicit upload, validation, commit and terminal states. No checkpoint internals or stored payload. Expected checkpoint on advance. Read status after an interrupted write. |
| Raw payload and SHA-256 | Plan 1 | Existing consumers and Plan 2 | Input bytes, full-file SHA-256 and ordered 32 KiB stored BLOBs retain the current format. The admin OpenAPI defines the raw request type and transfer cap. |
| Engine A validation projection | Plan 1 | Plan 2 | Versioned immutable projection keyed by release ID and verified digest. Includes all confirmable field digests, group membership, deduplicated required field keys and static issues with first-publication applicability. The legacy verifier supplies parity tests for its readiness and evidence semantics. |
| Readiness and confirmation version | Plan 2 | Plan 2 browser and publish guard | Bind release revision, digest, evidence generation and relevant active generation on paged readiness. Count a separate ready/issue indicator so a static invalid-value issue blocks publish even when missing and unconfirmed counts are zero. |
| Activation | Plan 2 | Existing customer Worker | Keep the current active pointer, generation and immutable published payload contract. The transaction checks readiness, version of the projection, expected release/evidence state and expected active pointer before updating active and writing audit. |
| Error and audit envelope | Existing admin API | Both plans | Preserve 401/403 rules, uniform 404 for foreign or expired job IDs, guarded conflict details, schema-only diagnostics and one audit event per committed release write. |

## Execution order and checks

1. Reproduce SHA-256 after splitting and restoring the checkpoint at byte and hash-block boundaries. Pin the serialized state format independently of the existing field-evidence hash dependency. The scratch native and Wasm compile checks passed.
2. Build an incremental JSON input reader. Retain bounded token and structure state across boundaries. Reuse wire structs, shape, grammar and semantic constraints from Engine A. Split typed and keyed semantic work into separate checkpoints so cross-references and duplicate diagnostics follow a deterministic order. Prove whole-file parity on legacy fixtures, malformed syntax, escaped Unicode and dense 2 MiB input.
3. Add an additive D1 job schema, atomic admission, ordered part acceptance, seal, monotonic advance, cancellation and bounded expiry cleanup. Test both interrupted response and concurrent requests. Prepare compatibility chunks inside D1, then perform one guarded promotion without rebinding the payload. Test audit rollback and exact bytes in the real D1 adapter.
4. Define the public admin OpenAPI and route wiring before exposing job behavior. Confirm request caps before expensive decoding, role enforcement, repeatable receipts and the D53 replacement/source semantics.
5. Build server-side indexed readiness, bounded confirmation and atomic activation. Keep projection-backed reads pinned and return explicit index-pending status for legacy rows that need preparation. Avoid a legacy whole-payload decode on the new paths. Use existing evidence labels and provenance.
6. Connect the browser to the additive API. Exercise single-file upload, pause/resume, already-accepted parts, stale revision, auth expiry, diagnostics, and success. Test readiness, evidence, download integrity and owner publication with synthetic inputs through the normal stages.
7. On staging measure Worker CPU for every relied-on operation and measure final D1 write duration. Pass the 10 ms gate on cold and warm requests, with retries and representative and dense maximum-size fixtures, before transferring real Gemini data. Retain approval for each cloud action under the existing handoff.


## Plan 1 validation details

The complete-file Rust validator currently runs typed deserialization with field paths, then a separate shape pass and normalized semantic checking. The new path must retain those semantics when a field spans more than one request. Thai UTF-8, escape sequences and valid whitespace can split at any byte. A complete row can be larger than a part.

Use server-owned checkpoints for the input byte offset, JSON lexical and nesting state, and semantic phase. Separate numerical byte and operation budgets. Decode scalar tokens against the existing wire constraints. Persist bounded facts for references, duplicate detection and evidence preparation so the next request can use indexed lookups. Resolve rules and forward references in the same deterministic order as the whole-file verifier. Keep the lexical buffers, facts and candidate evidence inside the job storage. Verify identical SHA-256 and compare parser output, accepted inputs and diagnostic locations with the existing Engine A test corpus.

The initial store changes were implemented locally. The SHA-256 checkpoint uses the pinned RustCrypto SHA-256 state encoding with a version, declared size and offset. Use the matching D1 job checkpoint as the authority for restore and write the progress with the facts emitted by that step. Part append checks the current actor role and expiry in the same D1 transaction that inserts bytes and advances the expected part. The API will admit a part only after the caller passes existing admin authorization and the job is located in the actor's scope.
