# Knowledge store

`backend-knowledge-store` (`knowledge-store/`) holds the release-store rules that the admin Worker and `knowledge-local` share. Plan: `SPEC-003c-p1-release-store-core`.

## 1. Overview

The crate is pure. It plans parameterised statement batches, decodes `row_json` rows and applies the release rules (state, revision, active pointer, readiness). It does no I/O and has no `worker`, `axum` or `libc` dependency. It builds for host and wasm32. It depends on `backend-engine-a`, Serde, serde_json and sha2.

A caller reads rows with the read statements, passes them to a planner and executes the returned batch atomically. All names are exported at the crate root and from their modules (`stmt`, `release`, `error`, `read`, `write`, `review`, `publish`, `audit`, `guard`).

## 2. Statement model

`Stmt { sql: &'static str, params: Vec<Param> }` with `Param::{Text, Int, Blob, Null}`.

- SQL texts are static with numbered `?N` markers. Values never become SQL text on the Worker path.
- Integers appear in SQL only inside `CAST(?N AS INTEGER)`, because the admin adapter binds integers as reals.
- `Stmt::to_literal_sql()` renders one statement without a trailing `;` for host harnesses. Text becomes `CAST(X'..' AS TEXT)` and blobs become `X'..'`, so quotes, semicolons and NUL bytes stay data. Production code binds parameters instead.
- `Stmt::max_placeholder()` returns the highest marker outside string literals. Tests assert it equals `params.len()` for every statement.

## 3. Reads

Every read statement returns one TEXT column `row_json` built with `json_object`. Blobs travel as upper-case hex.

| Statement | Parser | Result |
| :--- | :--- | :--- |
| `header_stmt(&ReleaseId)` | `parse_header(&[String])` | `Header { state, revision, evidence_generation, payload_bytes, digest }`. No row is `MissingRelease`. |
| `chunks_stmt(&ReleaseId, from_part)` | `ChunkReader::push_page` | Parts `>= from_part`, ordered, at most 64 per page (`CHUNK_PAGE_PARTS`). |
| `evidence_stmt(&ReleaseId)` | `parse_evidence(&[String])` | `Vec<Evidence>`. |
| `list_stmt()` | `parse_list(&[String])` | `Vec<ReleaseSummary>`. |
| `active_stmt()` | `parse_active(&[String])` | `Active { release_id, generation }`. No row is `Active::NONE` (generation 0). An active pointer to a missing or unpublished release is `Corrupt`. |

`ChunkReader` drives the paging so both adapters share it:

```rust
let header = parse_header(&run(header_stmt(&id))?)?;          // MissingRelease when no row
let mut reader = ChunkReader::new(&id, &header);
while let Some(stmt) = reader.next_stmt() {
    reader.push_page(&run(stmt)?)?;
}
let snapshot = decode_release(&id, &header, reader.parts())?; // or assemble_payload for download
```

`assemble_payload(&Header, parts)` joins the parts and checks part count, part sizes, total size and the SHA-256 digest. It returns the download bytes. `decode_release(&ReleaseId, &Header, parts)` also parses the payload and requires the parsed release ID to equal the requested one. Corrupt rows, sizes, digests, part sequences or IDs return `StoreError::Corrupt`.

Constants: `CHUNK_BYTES` 32768, `MAX_RELEASE_BYTES` 16 MiB, `CHUNK_PAGE_PARTS` 64, `MAX_SAFE_INTEGER` 9007199254740991.

## 4. Writes

Each planner returns `Result<Vec<Stmt>, StoreError>`. The caller reads the inputs first and passes them in. Rules are checked in the listed order, then the batch is built. `audit` is `Option<&AuditActor>`.

| Planner | Inputs read by the caller | Checks in order | Result | Audit event |
| :--- | :--- | :--- | :--- | :--- |
| `plan_upload(target, body, existing, source, expected_revision, audit)` | Target header and evidence (`existing`, `None` when no row). Source header, snapshot and evidence when a source is named. | Body over 16 MiB or invalid release JSON is `InvalidKnowledge`. Parsed ID differs from `target` is `ReleaseIdMismatch`. Existing target with no `expected_revision`, or with a `source`, is `StaleRevision`. Then the revision (`StaleRevision`) and the `draft` state (`WrongState`). A new target given a `revision` is `MissingRelease`. | Revision 1 when created, `expected + 1` when replaced. | `knowledge.release.upload` |
| `plan_delete(id, header, revision, audit)` | Header. | Revision, then `draft` state. | The release, its chunks and evidence are gone. | `knowledge.release.delete` |
| `plan_transition(id, header, revision, to, audit)` | Header. | Revision, then state: `draft` for submit (`to = InReview`), `in_review` for reopen (`to = Draft`). `to = Published` is `WrongState`. | `revision + 1`. | `knowledge.release.submit`, `knowledge.release.reopen` |
| `resolve_selection(snapshot, selections)` then `plan_confirm(id, header, snapshot, revision, fields, confirmation, audit)` | Header and decoded snapshot. | `resolve_selection`: empty request is `InvalidConfirmation`, a record or group with no field is `UnconfirmableField`; overlaps merge into sorted distinct fields. `plan_confirm`: empty fields or invalid provenance is `InvalidConfirmation` (labels 1 to 128 bytes, not blank, no control characters; time 1 to `MAX_SAFE_INTEGER`), then revision, then `in_review` state, then a snapshot ID that differs from `id` is `Corrupt`, a duplicate field is `InvalidConfirmation`, a field absent from the snapshot is `UnconfirmableField`. | Revision unchanged, evidence generation +1, one evidence row per field with the field's current digest. | `knowledge.release.confirm` |
| `plan_publish(id, (header, snapshot, evidence), revision, current, expected, audit)` | Header, decoded snapshot, evidence and the active pointer. | `current != expected` is `StaleActive`. Revision, then `in_review` state. Snapshot ID mismatch is `Corrupt`. Then `publication_report(.., current.generation == 0)`; issues are `NotReady(report)`. | State `published`, revision unchanged, pointer `switched_active(id, current)` (generation +1). | `knowledge.release.publish` |
| `plan_rollback(target, header, current, expected, audit)` | Target header and the active pointer. | `current != expected` is `StaleActive`. A target that is not `published` is `NeverPublished`. | Pointer `switched_active(target, current)`. | `knowledge.release.rollback` |

`StaleActive` carries `current_revision`, the revision of the release being published or rolled back to.

Results the caller derives, since planners return only statements: upload revision as above, submit and reopen `revision + 1`, confirm count `fields.len()`, publish and rollback pointer `switched_active(..)`.

## 5. Batch shape and atomicity

A batch is the guard insert, the changes, `DELETE FROM knowledge_write_guard WHERE singleton = 1`, then the audit insert last when an `AuditActor` is given.

The guard inserts the `knowledge_write_guard` singleton with `passed` set to its predicate. A false predicate fails the `knowledge_guard_passed` CHECK, and the whole batch rolls back, audit row included. Guard predicates:

- `GUARD_ABSENT_SQL`: no release with the target ID (create).
- `GUARD_RELEASE_SQL`: release exists with the reviewed state, revision and digest.
- `GUARD_SOURCE_SQL`: target absent and the source still matches its reviewed state, revision and digest.
- `GUARD_SWITCH_SQL`: the active pointer equals the reviewed release and generation, and the release matches.
- `GUARD_FIRST_SWITCH_SQL`: no active row, and the release matches.

The digest compares as `hex(payload_digest) = ?` with upper-case text, so guards do not depend on blob binding.

`evidence_generation` is in no guard. Evidence changes only by confirming an `in_review` release, which only adds evidence for current values, and every state change increments the revision. Any new evidence write outside `in_review` confirmation must add `evidence_generation` back to the guard predicates. Reasoning: [battleground record](../../battlegrounds/SPEC-003c-p1-release-store-core/05_GUARD_AUDIT_UPLOAD/debate.md).

## 6. Evidence statements

`evidence_inserts` emits `json_each` upserts (`EVIDENCE_INSERT_SQL`) in item order. A statement closes when the next row would make its `Stmt::to_literal_sql()` rendering exceed 100,000 bytes (`MAX_STATEMENT_BYTES`, D1's SQL statement length limit, which local D1 enforces on rendered scripts as `SQLITE_TOOBIG`), and at the latest after 1,000 rows (`EVIDENCE_ROWS_PER_STMT`). A full-release confirmation of about 2,650 fields is about 11 statements, all in the one batch. The 32-byte value digests of the chunk are concatenated into one blob parameter and cut with `substr(?2, key * 32 + 1, 32)`. The JSON array and the blob are built from the same slice. This keeps each bound value far below the D1 limit of 2,000,000 bytes and keeps any release size in one atomic batch.

- Replace deletes all evidence and reinserts the rows whose value digest still matches the new payload, with their original actor, time and review reference. Evidence generation increments.
- Create from a source copies evidence that matches both the source value and the new value, with original provenance. Evidence generation is 1 when any row is copied, 0 otherwise.

## 7. Failure handling for callers

After a failed batch, re-read the same rows and run the same planner again. A rule error it now returns is the answer. If it plans a batch again, the failure was the caller's own I/O error (503 in the admin Worker). The store has no database error variant.

`MissingSource` is returned by the caller when the named source has no row. No planner returns it.

## 8. Audit

`AuditActor { id, actor_user_id, created_at }` supplies the audit row ID, the verified staff user and the time in seconds. Event types:

- `knowledge.release.upload`, `.delete`, `.submit`, `.reopen`, `.confirm`, `.publish`, `.rollback`
- `knowledge.reading.trace_read`

Metadata is `{"release_id":"<id>","revision":<n or null>}` for release events (`null` for delete), and `{"reading_id":..}` for trace reads. Metadata never holds content. The row has `target_id` = release ID and `created_at` in seconds.

The planners take `Option<&AuditActor>`. `knowledge-local` passes `Some` with its constant local actor (SPEC-003c p2). The admin Worker passes `Some` with the verified staff actor. The in-memory test adapter passes `None` because it records its own audit list.

`EVENT_TRACE_READ` is the event name only. Its guarded insert lives in the admin Worker (p5), because an unconditional insert would record reads of readings that do not exist.

## 9. Engine A additions

- `PublicationReport { complete, missing, unconfirmed, issues }` with `is_ready()` (true when `issues` is empty), and `publication_report(snapshot, evidence, first_publication)`. `complete` counts required fields whose current value has valid evidence. `missing` and `unconfirmed` count the issues with those codes. `publication_issues` keeps its signature and now returns `publication_report(..).issues`. Release reads and publication use this one check (D55).
- `ConfirmGroup { Category(Category), Rules }` (names `love`, `work`, `money`, `life`, `rules`, parsed by `FromStr`), `ConfirmSelection { Record(String), Group(ConfirmGroup) }`, `UnknownSelection` and `ReleaseSnapshot::fields_of(&ConfirmSelection)`. It returns every present field of the selection in `FieldKey` order, or `UnknownSelection` when the selection covers no field.

| Record pattern | Group |
| :--- | :--- |
| `base_rows/<card>/<category>` and its `/texts/...` records | `<category>` |
| `overrides/<card>/<category>/<intent>` and its `/texts/...` records | `<category>` |
| `contexts/<category>/<intent>` | `<category>` |
| `verdicts/<category>/<intent>/<level>` | `<category>` |
| `rules` | `rules` |
| `cards/<card>`, `statuses/<status>`, `templates/<key>` | none, selectable only as a record |

## 10. Errors

| `StoreError` | Occurs when |
| :--- | :--- |
| `MissingRelease` | `parse_header` gets no row, or an upload names a revision for an absent target. |
| `ReleaseIdMismatch` | The uploaded release ID differs from the target. |
| `MissingSource` | Returned by the caller when the named source has no row. |
| `InvalidKnowledge(Vec<Diagnostic>)` | The body is over 16 MiB or fails the release validator. |
| `StaleRevision { current }` | The revision is not current, or an existing target is uploaded without a revision or with a source. |
| `StaleActive { active, current_revision }` | The active pointer differs from the one the owner reviewed. |
| `WrongState(ReleaseState)` | The state does not allow the change. |
| `InvalidConfirmation` | Empty selection or fields, invalid provenance, or duplicate field. |
| `UnconfirmableField` | A selected record or group has no field in the release. |
| `NotReady(PublicationReport)` | Publication readiness has issues. |
| `NeverPublished` | Rollback target is not `published`. |
| `Corrupt` | Stored rows, sizes, digests, part sequences or IDs fail verification. |

`Display` text is fixed and holds no content. HTTP status mapping belongs to the admin routes (p4).

## 11. Tests

- `cargo test -p backend-knowledge-store` (binaries `stmt`, `read`, `upload`, `review`, `publish`)
- `cargo test -p backend-engine-a --test readiness_report --test confirm_groups`

Real-D1 coverage of the same statements lives in the admin suite (p3) and `make test-d1-knowledge` (p2).

## 12. Linked decisions

D23, D25, D28, D29, D34, D53, D54, D55, D56, D58.
