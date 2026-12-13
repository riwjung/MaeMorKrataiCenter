# Knowledge admin store

The admin Worker's store over the knowledge release tables in D1. Plan: `SPEC-003c-p3-admin-release-store`. The routes (p4) and the owner trace work (p5) call the port described here. Architecture view: [knowledge-admin-store.md](../../architectures/knowledge-admin-store.md).

## 1. Overview

`admin/src/knowledge/` holds:

| File | Content |
| :--- | :--- |
| `store.rs` | Ports `KnowledgeAdminStore` and `ReadingAdminStore`. |
| `model.rs` | Value types and `KnowledgeError`. |
| `reading_model.rs` | Reading list and trace types. p5 fills them. |
| `rules.rs` | `actor(&WriteCtx)`, `confirmation(&WriteCtx, review_ref)` and `audit_event(&Audit)`: audit actor, confirmation provenance and the audit row of the memory adapter. |
| `sql.rs` | Batch port `KnowledgeSql`, `SqlFailure`, `classify_failure`, `safe_number`. |
| `sql_store/` | `SqlKnowledgeStore<P: KnowledgeSql>`: reads in `mod.rs`, upload, delete, submit, reopen and confirm in `write.rs`, publish and rollback in `activation.rs`. |
| `test_support.rs` | Host test helpers (`block_on`, `ctx`). |

Adapters in `admin/src/adapters/`: `d1_knowledge.rs` (`D1KnowledgeSql`), `memory_knowledge.rs` (`MemoryKnowledge`) and `readings_stub.rs` (`EmptyReadings`).

Production wiring, in `worker_env.rs`: `SqlKnowledgeStore::new(D1KnowledgeSql::new(db))` as `AppPorts.knowledge`. Host tests use `MemoryKnowledge` in `adapters/memory.rs`, which shares `MemoryStore.audit_events`. Release rules, statements and row decoders come from `backend-knowledge-store` ([knowledge-store.md](knowledge-store.md)); this module only reads, plans and runs batches. There is no migration (the tables come from migrations 0001 and 0003) and no HTTP mapping (p4).

## 2. Port

`KnowledgeAdminStore` is `#[async_trait]`, `Send + Sync`. Every method returns `Result<_, KnowledgeError>`. Write methods take `&WriteCtx` first; actor and time come from it.

| Method | Inputs | Success value | Typical `StoreError`s |
| :--- | :--- | :--- | :--- |
| `list_releases` | none | `ReleaseList { releases, active }`, releases ordered by ID | none |
| `read_release` | `&ReleaseId` | `ReleaseView { release_id, state, revision, readiness }` | `MissingRelease`, `Corrupt` |
| `read_content` | `&ReleaseId` | `ReleaseContent { release_id, state, revision, bytes }`, verified against header size and digest | `MissingRelease`, `Corrupt` |
| `upload` | id, `body: Vec<u8>`, `expected_revision: Option<u64>`, `source: Option<ReleaseId>` | `UploadOutcome { created, release: ReleaseRef }` | `InvalidKnowledge`, `ReleaseIdMismatch`, `StaleRevision { current }`, `MissingRelease`, `WrongState`, `MissingSource` |
| `delete_draft` | id, `revision` | `()` | `MissingRelease`, `StaleRevision`, `WrongState` |
| `submit` | id, `revision` | `ReleaseRef` (state `in_review`, revision + 1) | `MissingRelease`, `StaleRevision`, `WrongState` |
| `reopen` | id, `revision` | `ReleaseRef` (state `draft`, revision + 1) | `MissingRelease`, `StaleRevision`, `WrongState` |
| `confirm` | id, `revision`, `Vec<ConfirmSelection>`, `review_ref` | `ConfirmOutcome { release_id, revision, confirmed }` (revision unchanged) | `InvalidConfirmation`, `UnconfirmableField`, `StaleRevision`, `WrongState` |
| `publish` | id, `revision`, `expected: Active` | the new `Active` | `StaleActive`, `StaleRevision`, `WrongState`, `NotReady(report)` |
| `rollback` | id (the target), `expected: Active` | the new `Active` | `StaleActive`, `NeverPublished`, `MissingRelease` |

`ReadingAdminStore` (`list_readings`, `open_reading_trace`) returns `AppError`; its only implementation here is `EmptyReadings` (no readings, every trace is a 404, nothing audited). p5 replaces it.

Upload revision rules come from the shared planner. A new ID takes no revision (it creates revision 1). An existing ID with no revision is `StaleRevision { current }`. A revision on an absent ID is `MissingRelease`. The store adds only `MissingSource`, when the named source has no row.

`KnowledgeError { Store(StoreError), Infra(AppError) }`. The store never maps a `StoreError` to HTTP; the routes do (p4 owns `From<KnowledgeError> for AppError`). `Infra` carries three cases:

- 409 `busy()` after repeated guard rejection (section 3).
- 503 for a D1 failure; the cause text stays in the internal detail.
- 500 for a bind failure, a wrong number of result sets or a poisoned lock.

A new draft's validation failure is `InvalidKnowledge(Vec<Diagnostic>)`. Diagnostic records use input paths such as `input/base_rows/0/score` with the field name. Diagnostics carry paths, never content.

## 3. Write flow

1. Read what the planner needs. One batch returns the header and evidence (upload target), the header and the active pointer (delete, submit, reopen, rollback) or header, evidence, active pointer and the first chunk page (confirm, publish). An upload with a `source` also loads the source release.
2. Plan with the shared crate (`plan_upload`, `plan_delete`, `plan_transition`, `plan_confirm`, `plan_publish`, `plan_rollback`), passing `Some(&actor(ctx))`. A rule error ends the call.
3. Send the planned statements as one guarded batch. The shared crate orders it: guard insert, changes, guard clear, audit insert last. Every committed write inserts exactly one audit row. Its metadata is `{"release_id":"<id>","revision":<n>}`. A delete writes `"revision":null`, because a deleted draft has no resulting revision. Audit rows hold identifiers only, never release content.
4. On `SqlFailure::Rejected` (the `knowledge_guard_passed` CHECK or a `knowledge_` UNIQUE failure, meaning another writer changed the state or created the release first) nothing was written. The store reads again and plans again. A rule error from the second plan is the answer, so a lost race reports `StaleRevision`, `WrongState` or `StaleActive` with current values.
5. After `WRITE_ATTEMPTS = 2` rejected batches the call returns `KnowledgeError::busy()` (409).

Any other batch failure is 503, including a failed audit insert; the batch is atomic, so nothing of the write remains.

## 4. D1 binding

`D1KnowledgeSql` converts shared-crate `Param`s:

| `Param` | JS value |
| :--- | :--- |
| `Text` | string |
| `Int` | number, refused with `SqlFailure::Bind` above 2^53 - 1 (`safe_number`) |
| `Blob` | `js_sys::Uint8Array` |
| `Null` | null |

Results are read from the `row_json` column only. Failures go through `D1Error::cause()` and `classify_failure`.

Limits that shape the batches:

- 100 bound parameters per statement.
- 100,000 SQL bytes per statement. Every literal or bound statement of the shared planners stays under it; one chunk of at most `CHUNK_BYTES` (32 KiB) goes in each statement.
- 2,000,000 bytes per bound value.

Spike results (task 02, wrangler 4.172.1, local D1):

- 64 blobs of 32 KiB bound as `Uint8Array` in one batch store as BLOB (2,097,152 bytes).
- Plain JS arrays also bind as BLOB locally, but this is undocumented, so the code uses `Uint8Array`.
- 101 bound parameters are rejected.
- Local D1 does not enforce the bound-value limit (a 3 MB value was accepted), so no code relies on it.
- A failed guard returns `D1_ERROR: CHECK constraint failed: knowledge_guard_passed` and rolls the batch back.
- `json_object` prints integers bound as numbers as `3.0`, which is why the shared crate wraps integers in `CAST(?N AS INTEGER)`.

## 5. Reads

- `list`: release summaries and the active pointer in one batch, sorted by release ID.
- `view`: loads the verified release and evidence, then `publication_report(snapshot, evidence, active.generation == 0)`. The flag is the one `plan_publish` uses, so a read and a publish report the same items.
- `content`: the stored bytes, rebuilt from chunks and checked against the header size and digest (`decode_release`).

Header, evidence, active pointer and the first chunk page come in one batch. A release over one chunk page (64 chunks, 2 MiB) reads the rest in further batches through `ChunkReader`. If a concurrent replace lands between those batches, the read can return `Corrupt` (500); the next read succeeds. Uploads are capped, so only locally imported releases above 2 MiB hit this.

## 6. Memory adapter

`MemoryKnowledge::new(Arc<Mutex<Vec<AuditEventInput>>>)` checks every rule through the same planners (statements discarded, `None` audit) and `publication_report`, then applies the effect to maps. It shares `MemoryStore.audit_events`, so all admin audit rows land in one list. `fail_next_write` (an `AtomicBool`) makes the next write return 503 and change nothing. `evidence_of(&ReleaseId)` returns stored evidence. A parity test runs one script on both stores and compares the results.

## 7. Tests

- Host: `cargo test -p backend-admin --lib knowledge` and `cargo test -p backend-admin --lib memory_knowledge`.
- Real D1: `make test-d1-knowledge-admin` (`cargo test --locked -p backend-admin --test d1_knowledge -- --ignored --test-threads=1`). 39 tests: spike 3, reads 6, writes 16, activation 9, acceptance 4, parity 1.
- `LocalSql` renders each batch with `to_literal_sql` into one `batch.sql` and runs it with `d1-local`'s `exec_file`. Its `races` queue runs a SQL script before the next guarded batch, which simulates a concurrent writer between the read and the write and tests the re-read loop.
- Each test uses its own database name (`LocalSql::migrated("<name>")`).
- Acceptance covers a 1.5 MB release round trip, source carry of evidence for identical fields only, one content-free audit row per write and a forced audit failure that leaves no trace.

## 8. Linked decisions

[D53](../../decisions/D53.md) (upload, draft revisions, confirmation scope), [D54](../../decisions/D54.md) (upload cap, draft deletion), [D55](../../decisions/D55.md) (rollback targets, readiness, release reads), [D56](../../decisions/D56.md) (draft-only deletion, audit resolutions), [D58](../../decisions/D58.md) (plan cut, shared types). Battleground: [03_SQL_STORE_READS debate](../../battlegrounds/SPEC-003c-p3-admin-release-store/03_SQL_STORE_READS/debate.md).
