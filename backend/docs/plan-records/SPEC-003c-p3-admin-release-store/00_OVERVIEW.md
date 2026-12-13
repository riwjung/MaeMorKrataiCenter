# Plan 00: Overview & Task Manifest

- **Spec**: [SPEC-003c Knowledge Admin API](../../specs/SPEC-003c-knowledge-admin-api.md)
- **Estimate / Shared Contract**: [SPEC-003c-ESTIMATE.md](../SPEC-003c-ESTIMATE.md)
- **Created**: 2026-12-12
- **Status**: READY (plan audit ALIGNED 2026-12-12; global positions 13 to 20 in [SPEC-003c-PLAN-AUDIT.md](../SPEC-003c-PLAN-AUDIT.md))

## 1. Objective & Architecture Impact
Give the admin Worker a `KnowledgeAdminStore` port over the knowledge release tables in D1, built on p1's pure planners (`backend-knowledge-store`): list, view (readiness), download, upload/replace (with source carry), delete draft, submit, reopen, confirm, publish and rollback. Every write is one guarded D1 batch with exactly one audit row, last. Adds a memory adapter for host route tests (p4), a reading-store stub that p5 replaces, the wiring in `Ports`, and a real-D1 suite (39 tests) that runs the production orchestration.

New code: `admin/src/knowledge/{mod, model, reading_model, rules, store, sql, test_support}.rs`, `admin/src/knowledge/sql_store/{mod, write, activation}.rs`, `admin/src/adapters/{d1_knowledge, memory_knowledge, readings_stub}.rs`, `admin/tests/d1_knowledge/*`, Makefile target `test-d1-knowledge-admin`. No migration (migrations 0001 and 0003 already hold `audit_events` and the release tables). No HTTP mapping (p4).

## 2. Battleground Summary
- **Debate Record**: [docs/battlegrounds/SPEC-003c-p3-admin-release-store/03_SQL_STORE_READS/debate.md](../../battlegrounds/SPEC-003c-p3-admin-release-store/03_SQL_STORE_READS/debate.md)
- **Winning Approach**: Option A. A batch port `KnowledgeSql` and one generic `SqlKnowledgeStore<P>`. Production uses `D1KnowledgeSql`; the d1 tests use `LocalSql` (literal SQL through `d1-local::exec_file`), so the real-D1 tests run production orchestration. The memory adapter reuses p1's planners for every rule check and is checked against the SQL store by a parity test. Rejected: an embedded `rusqlite` memory store (not in the offline cache, needs a C toolchain) and master-data-style direct functions (tests would cover a copy of the batches).

### Spike (task 02, run during planning with wrangler 4.172.1 local D1)
- 64 blobs of 32 KiB bound as `Uint8Array` in one batch: stored as BLOB, 2,097,152 bytes total.
- Plain JS arrays also bind as BLOB locally, but this is undocumented; the plan uses `Uint8Array` (documented).
- 101 bound parameters rejected; a 3 MB value accepted locally (local D1 does not enforce the 2,000,000-byte limit, so the plan never relies on it).
- Guard failure text: `D1_ERROR: CHECK constraint failed: knowledge_guard_passed: SQLITE_CONSTRAINT (...)`; the batch rolled back.
- Integers bound as numbers compare correctly against INTEGER columns; `json_object` prints them as `3.0`, which is why p1 wraps integers in `CAST(?N AS INTEGER)`. `unhex()` exists.

## 3. Interface Ledger
> Exact. The Plan Auditor aligns plans from this table.

| Task | Creates / modifies | Exports (name, signature) | Consumes (and where it comes from) |
| :--- | :--- | :--- | :--- |
| `01_PORTS_AND_MODEL` | `admin/Cargo.toml`, `admin/src/lib.rs` (`pub mod knowledge;`), `admin/src/knowledge/{mod,model,reading_model,store,rules,test_support}.rs` | `KnowledgeAdminStore` (R3, below); `ReadingAdminStore { list_readings(ReadingFilter, Option<Cursor>) -> Result<ReadingPage, AppError>; open_reading_trace(&WriteCtx, &ReadingId) -> Result<ReadingTrace, AppError> }`; `enum KnowledgeError { Store(StoreError), Infra(AppError) }` + `From<StoreError>`, `From<AppError>`, `KnowledgeError::busy()` (= `Infra(AppError::conflict(..))`, 409); value types (R2); `rules::{actor(&WriteCtx) -> AuditActor, confirmation(&WriteCtx, String) -> Confirmation, audit_event(&Audit) -> AuditEventInput}` | p1: `StoreError`, `Active`, `ReleaseState`, `ReleaseSummary`, `Audit`, `AuditActor`, `Confirmation`; engine-a: `ReleaseId`, `ConfirmSelection`, `PublicationReport`; repo: `WriteCtx`, `AppError`, `AuditEventInput` |
| `02_SQL_PORT_AND_D1_BINDING` | `admin/src/knowledge/sql.rs`, `admin/src/adapters/{mod,d1_knowledge}.rs`, `admin/tests/d1_knowledge/{main,support,spike}.rs`, `Makefile` | `trait KnowledgeSql: Send + Sync { async fn batch(&self, Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure> }`; `enum SqlFailure { Rejected, Unavailable(String), Bind(String) }`; `classify_failure(&str) -> SqlFailure`; `D1KnowledgeSql::new(D1Database)`; `make test-d1-knowledge-admin` | p1: `Stmt`, `Param`, `Stmt::to_literal_sql`; repo: `d1-local` (`exec_file`), `SendFuture`, `d1_cause`, `row_json` |
| `03_SQL_STORE_READS` | `admin/src/knowledge/sql_store/mod.rs`, `admin/tests/d1_knowledge/{fixtures,reads}.rs` | `SqlKnowledgeStore<P>::new(P)`; `Loaded { header, snapshot, bytes, evidence }`; `header_and_active`, `target`, `load`, `list`, `view`, `content`; `From<SqlFailure> for KnowledgeError` | p1: `header_stmt`, `evidence_stmt`, `active_stmt`, `chunks_stmt`, `list_stmt`, `parse_header`, `parse_evidence`, `parse_active`, `parse_list`, `ChunkReader`, `decode_release`, `assemble_payload`; engine-a: `publication_report` |
| `04_SQL_STORE_WRITES` | `admin/src/knowledge/sql_store/write.rs`, `admin/tests/d1_knowledge/writes.rs` | `commit` (re-read loop, `WRITE_ATTEMPTS = 2`), `upload`, `delete_draft`, `submit`, `reopen`, `confirm` | p1: `plan_upload`, `plan_delete`, `plan_transition`, `resolve_selection`, `plan_confirm` (all with `Some(&AuditActor)`) |
| `05_SQL_STORE_ACTIVATION` | `admin/src/knowledge/sql_store/activation.rs`, `admin/tests/d1_knowledge/activation.rs` | `publish`, `rollback`; `impl KnowledgeAdminStore for SqlKnowledgeStore<P>` | p1: `plan_publish`, `plan_rollback`, `switched_active` |
| `06_MEMORY_ADAPTERS_AND_WIRING` | `admin/src/adapters/{memory_knowledge,readings_stub}.rs`, `admin/src/ports.rs`, `admin/src/adapters/memory.rs`, `admin/src/adapters/worker_env.rs` | `MemoryKnowledge { pub fail_next_write: AtomicBool }`, `MemoryKnowledge::new(Arc<Mutex<Vec<AuditEventInput>>>)`, `evidence_of(&ReleaseId)`; `EmptyReadings`; `AppPorts.knowledge: Arc<dyn KnowledgeAdminStore>`, `AppPorts.readings: Arc<dyn ReadingAdminStore>` | p1 planners (rule checks only, `None` audit); p1 `audit::EVENT_*`, `Audit::new` |
| `07_D1_ACCEPTANCE_AND_PARITY` | `admin/tests/d1_knowledge/{acceptance,parity}.rs` | none (tests) | tasks 03 to 06 |
| `08_DOCUMENTATION` | `docs/knowledges/features/knowledge-admin-store.md`, `docs/architectures/{knowledge-admin-store,tech-stack}.md`, `docs/knowledges/code-standards.md` | none | all tasks |

### Answers to p4's requests (all ACCEPTED; task files 01 to 07 already use them)
- **R1, accepted.** `pub enum KnowledgeError { Store(StoreError), Infra(AppError) }` in `admin/src/knowledge/model.rs`, `#[derive(Debug, Clone)]`, with `From<StoreError>` and `From<AppError>`. p3 never maps a `StoreError` to `AppError`; p4 owns `From<KnowledgeError> for AppError`. p3's own `Infra` values: `busy()` 409 after repeated guard rejection, `service_unavailable` 503 for D1 failures (detail in `internal_detail`), `internal` 500 for bind failures and poisoned locks.
- **R2, accepted.** Public fields: `ReleaseSummary` (re-export of p1's `backend_knowledge_store::ReleaseSummary { release_id, state, revision, payload_bytes, digest }`), `ReleaseList { releases: Vec<ReleaseSummary>, active: Active }`, `ReleaseView { release_id, state, revision, readiness: PublicationReport }`, `ReleaseContent { release_id, state, revision, bytes: Vec<u8> }`, `ReleaseRef { release_id, state, revision }`, `UploadOutcome { created: bool, release: ReleaseRef }`, `ConfirmOutcome { release_id, revision, confirmed: u32 }`.
- **R3, accepted.** `#[async_trait] pub trait KnowledgeAdminStore: Send + Sync`: `list_releases(&self)`, `read_release(&self, &ReleaseId) -> ReleaseView`, `read_content(&self, &ReleaseId) -> ReleaseContent`, `upload(&self, &WriteCtx, &ReleaseId, body: Vec<u8>, expected_revision: Option<u64>, source: Option<ReleaseId>) -> UploadOutcome`, `delete_draft(&self, &WriteCtx, &ReleaseId, revision: u64) -> ()`, `submit`/`reopen(&self, &WriteCtx, &ReleaseId, revision: u64) -> ReleaseRef`, `confirm(&self, &WriteCtx, &ReleaseId, revision: u64, selections: Vec<ConfirmSelection>, review_ref: String) -> ConfirmOutcome`, `publish(&self, &WriteCtx, &ReleaseId, revision: u64, expected: Active) -> Active`, `rollback(&self, &WriteCtx, &ReleaseId, expected: Active) -> Active`; every result is `Result<_, KnowledgeError>`.
- **R4, accepted.** Upload revision rules come from p1's `plan_upload` (the store adds only `MissingSource` when the named source has no row): an existing release with no revision returns `StaleRevision { current }`; a revision on an absent ID returns `MissingRelease`; a stale revision returns `StaleRevision { current }`; a non-draft target returns `WrongState`; a source on an existing target is refused by p1. Tests in tasks 04 and 06 assert the first and third rules.

### Position on p2's shared row decoders (p2 R1)
p3 does not need them. p3 reads `row_json` strings and decodes them with p1's `parse_header`, `parse_evidence`, `parse_active`, `parse_list` and `ChunkReader`, which p1 already exports. If p1 adds map-based decoders for p2, p3 is unaffected; p3 makes no request for them.

## 3b. Cross-Plan Assumptions
- **A1 (p1).** The crate-root API listed in task 01 to 05 imports exists with those signatures: planners take `audit: Option<&AuditActor>` and build the audit row themselves; resulting audit revisions are upload = new revision, delete = none, submit/reopen = revision + 1, confirm/publish/rollback = header revision; `audit` module is public with `EVENT_*`; `Active::NONE`; `MAX_SAFE_INTEGER`.
- **A2 (p1).** `ChunkReader` accepts the first page fetched in the combined read batch (`chunks_stmt(id, 0)`) through `push_page`, then continues with `next_stmt`.
- **A3 (p1).** The guard covers state, revision and payload digest (plus the active pointer on switches), not `evidence_generation`. `Stmt::to_literal_sql` renders blobs as `X'..'` and each chunk statement stays under D1's 100,000-byte SQL limit in literal form for the `LocalSql` harness (one chunk of at most `CHUNK_BYTES` per statement).
- **A4 (p1).** Planner errors match the tests: rollback to a never-published release returns `NeverPublished`; revision is checked before state; R4 upload rules as above; empty selections return `InvalidConfirmation`.
- **A5 (p5).** p5 owns the `reading_model` types after this plan and replaces `EmptyReadings` with the real reading store; p3 only fixes the trait signatures p4 needs.
- **A6 (p4).** p4 adds its own `pub mod` lines to `admin/src/knowledge/mod.rs` and the router merge in `lib.rs`; p3 creates the module and leaves room.
- **A7 (estimate, settled by the Plan Audit).** The estimate's line "p2 adds both fields" was a typo for p3. p3 task 06 adds both `AppPorts` fields (`knowledge` and `readings`, the latter backed by `EmptyReadings`); p5 tasks 02 and 04 replace the reading wiring. No other plan edits `ports.rs`.
- **A8 (p2).** Both p2 and p3 change `Cargo.lock` (new path dependencies); run the lock refresh of one plan after the other, not in parallel.

## 3c. Proto-Spec Candidates
- **P3-PS1: bulk evidence inserts for large confirmations.** A full-release confirmation can plan about 3,000 evidence rows; p1 groups them with `json_each` (statements of at most 100,000 bytes when rendered as literal SQL and at most 1,000 rows, about 11 statements for a full release; p2 task 03b), so batches stay small. Why not now: current releases fit; measure on real D1 first.
- **P3-PS2: consistent reads of releases over one chunk page.** Reading more than 64 chunks spans several batches; a concurrent replace can make the read return `Corrupt` (500) once. Why not now: imports above 2 MiB are local-only today; a retry or a single-batch read can follow.
- **P3-PS3: retry reads on `Corrupt` during paging.** A smaller fix for PS2: one automatic re-read. Why not now: same reason.
- **P3-PS4: real-D1 smoke test of the bound path.** The `Uint8Array` binding is covered by the spike and local D1 through literal SQL only; a staging smoke test would cover the wasm bind path. Why not now: needs cloud access, which this plan may not use.

## 3d. Open Questions (settled by the Plan Audit)
- **Delete audit metadata.** The delete row keeps `{"release_id":"<id>","revision":null}` (p1's choice). The spec asks for the "resulting revision"; a deleted draft has none, so `null` is the faithful value. Task 07's audit test asserts it and the p4 and p5 documentation describe it.
- **Statement count per batch.** A full-release confirmation stays bounded by p1's `json_each` grouping (at most 1,000 rows and 100,000 rendered bytes per statement, p2 task 03b). The batch time limit is checked in the staging measurement of the upload gate (spec runbook requirement), which is outside SPEC-003c.
- **Workers CPU for a 2 MiB upload.** Not measured here by design. The runbook gate (p5 task 07) forbids real uploads before the measurement.

## 4. Task Manifest
> **Execution Policy**: Each task below MUST be executed by a dedicated, fresh **Executor / Coder** agent. Before execution, each agent must read this `00_OVERVIEW.md` file first. Strictly 1 agent per 1 task.
> Each line ends with the executor tier: `[model/effort]`. Tasks run in order; each is read together with this file. Tasks 01 to 07 need p1 tasks 03 to 07 merged first.
- [x] `01_PORTS_AND_MODEL.md`: admin deps, `knowledge` module, port traits, `KnowledgeError`, value types, audit/confirmation rules `[sonnet/medium]`
- [x] `02_SQL_PORT_AND_D1_BINDING.md`: `KnowledgeSql` port, failure classification, `D1KnowledgeSql` (Uint8Array blobs), `LocalSql` harness, spike tests, Makefile target `[sonnet/medium]`
- [x] `03_SQL_STORE_READS.md`: `SqlKnowledgeStore` reads: combined read batch, chunk paging, list/view/content `[sonnet/medium]`
- [x] `04_SQL_STORE_WRITES.md`: guarded commit with re-read loop; upload, delete, submit, reopen, confirm `[sonnet/medium]`
- [x] `05_SQL_STORE_ACTIVATION.md`: publish, rollback, `KnowledgeAdminStore` impl `[sonnet/medium]`
- [x] `06_MEMORY_ADAPTERS_AND_WIRING.md`: `MemoryKnowledge`, `EmptyReadings`, `AppPorts` fields, memory and Worker wiring `[sonnet/medium]`
- [x] `07_D1_ACCEPTANCE_AND_PARITY.md`: 1.5 MB size, source carry, one audit per write, forced audit failure, memory/SQL parity `[sonnet/medium]`
- [x] `08_DOCUMENTATION.md`: `docs/knowledges/features/knowledge-admin-store.md`, `docs/architectures/knowledge-admin-store.md`, tech stack and code-standards updates `[sonnet/medium]`
