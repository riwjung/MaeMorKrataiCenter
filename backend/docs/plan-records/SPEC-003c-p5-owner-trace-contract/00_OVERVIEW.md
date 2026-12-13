# Plan 00: Overview & Task Manifest

- **Plan**: `SPEC-003c-p5-owner-trace-contract` (estimate row 5)
- **Spec**: [SPEC-003c](../../specs/SPEC-003c-knowledge-admin-api.md) (APPROVED, `complex`), decisions D52 to D58
- **Estimate**: [SPEC-003c-ESTIMATE.md](../SPEC-003c-ESTIMATE.md) (Shared Contract section 3)
- **Created**: 2026-12-12
- **Status**: READY (plan audit ALIGNED 2026-12-12; global positions 27 to 33 in [SPEC-003c-PLAN-AUDIT.md](../SPEC-003c-PLAN-AUDIT.md))
- **Depends on (execution)**: Task 01 depends on nothing. Tasks 02 to 05 need p3 (ports, `reading_model.rs` shell, `EmptyReadings`, wiring). Task 04 needs p4's router merge line. Task 06 needs every p4 route. Task 07 runs last, after the p1 to p4 documentation tasks.

## 1. Objective & Architecture Impact
The owner reading list and trace view on the admin Worker, the merged admin contract and the operator documentation:

| Operation | Method and path | Role | Success |
| :--- | :--- | :--- | :--- |
| Reading list | `GET /v1/admin/readings?needs_owner=true&cursor=…` | owner | 200 `{readings:[≤50 × {reading_id, started_at, release_id, category, question_type, fourth_card_drawn, needs_owner}], next_cursor?}` |
| Trace view | `GET /v1/admin/readings/{reading_id}` | owner | 200 `{reading_id, release_id, selection, cards, stages:[{stage, result, advice_target?, trace}]}` and one `knowledge.reading.trace_read` audit event |

- `engine-a/src/reading_records.rs` (new): the stored reading records and the stage split, reassembly and digest checks move out of `client/src/readings/store.rs` (D58). The client re-exports them; stored JSON and client behavior do not change.
- `admin/src/knowledge/{reading_model, reading_sql, cursor, reading_routes}.rs`, `admin/src/adapters/{d1_readings, memory_readings}.rs`. `adapters/readings_stub.rs` (p3) is deleted.
- Trace batch: audit `INSERT … SELECT … WHERE EXISTS (unexpired session)` first, then the session, parts and trace reads, each anchored on the audit row. `intake_id` and `verifier` are never selected. Missing, expired, deleted and malformed IDs share one 404 and write no audit.
- List: keyset paging on the existing index `reading_sessions_expiry`, `needs_owner` as SQL `EXISTS` over part 0 with a `json_valid` guard, D1 clock (`unixepoch()`), no audit.
- Cursor: HMAC-SHA256 under a key derived from `KEY_ENCRYPTION_KEY` (no new secret or binding), bound to the filter, constant-time check, any failure 400.
- `../docs/api/admin/openapi.yaml` 0.3.0 to 0.4.0 (12 operations, `details`, `RELEASE_NOT_READY`), `admin/tests/spec_002b_integration/surface.rs` updated, `knowledge.openapi.yaml` marked superseded.
- New test binaries `admin/tests/spec_003c_readings.rs` (14 host tests) and `admin/tests/d1_readings.rs` (9 local-D1 tests, `make test-d1-readings-admin`). Unit tests: 7 in `engine-a/tests/reading_records.rs`, 7 in `reading_sql`, 7 in `cursor`.
- Docs: `docs/knowledges/features/owner-reading-trace.md` (new, with the SPEC-003c acceptance traceability table), `local-release-preview.md` (knowledge-local targets local D1 only), `docs/deployment.md` (2 MB upload measurement gate, Workers Paid decision), `reading-session-store.md` and `admin-master-data.md` architecture notes, code-standards learned rules.

No migration. No new crate, binding, secret or environment variable. One new Makefile target (`test-d1-readings-admin`), local only. No `[CLOUD]` target.

## 2. Battleground Summary
- **Debate Record**: [02_READING_ADMIN_SQL](../../battlegrounds/SPEC-003c-p5-owner-trace-contract/02_READING_ADMIN_SQL/debate.md).
- **Winning Approach**: Option A with B's guard. `needs_owner` is computed in SQL from part 0 of each stage with `CASE WHEN json_valid(p.text) THEN json_extract(p.text, '$.result.state') END = 'needs_owner'`; paging is `(s.expires_at, s.reading_id) < (?, ?)` ordered `expires_at DESC, reading_id DESC LIMIT 51` on the existing `reading_sessions_expiry` index. SQLite 3.53 `EXPLAIN QUERY PLAN` shows `SEARCH s USING INDEX reading_sessions_expiry` with no temp B-tree. Rejected: option B's migration 0006 with a `(started_at DESC, reading_id DESC)` index, a redundant B-tree every reading write maintains (the 0004 CHECK makes `expires_at` order equal start order; `READING_TTL_SECS` names that dependency); option C (decode and verify every record in Rust), which loads and hashes non-matching customer records, costs the most CPU on the Free plan and returns short pages.
- No other battleground: the cursor format, route shapes, audit event and 404 rule are fixed by the Shared Contract (3.3, 3.4) and D54 to D56; the records move is fixed by D58.

## 3. Interface Ledger
> Exact. Paths are under `backend/` unless they start with `../`. R* are requests to other plans (section 3c), A* are assumptions (section 3b).

| Task | Creates / modifies | Exports (name, signature) | Consumes (and where it comes from) |
| :--- | :--- | :--- | :--- |
| `01_READING_RECORDS_MOVE` | new `engine-a/src/reading_records.rs`, `engine-a/tests/reading_records.rs`; `engine-a/src/lib.rs` (+`pub mod reading_records;`); `client/src/readings/store.rs` (records replaced by `pub use backend_engine_a::reading_records::{…}`); `client/src/readings/store/saved.rs` (uses `split_stage`, `reassemble_stage`) | `STAGE_PART_BYTES: usize = 32768`; `Selection` (+`context_key`, `context`, `is_normalized`), `ReadingCard`, `StageText` (+`unavailable_message`), `BaselineRecord`, `ExpansionRecord`, `TraceWeights`, `TraceVerdict`, `TraceDiagnostic`, `TraceRecord`, `StageManifest { bytes, parts, digest }`, `RecordError`; `stage_digest(&str) -> String` (uppercase hex SHA-256); `split_stage(&str) -> (StageManifest, Vec<&str>)`; `reassemble_stage(manifest: &str, parts: &[String]) -> Result<String, RecordError>`; `valid_stage(&StageText, min, max) -> bool`, `valid_baseline(&BaselineRecord) -> bool`, `valid_expansion(&ExpansionRecord, &BaselineRecord) -> bool` | engine-a `Category`, `Intent`, `Position`, `ContextKey`, `ReadingContext`, `ReleaseId` (repo); `sha2` (engine-a dependency, repo) |
| `02_READING_MODEL_AND_SQL` | `admin/src/knowledge/reading_model.rs` (contents replaced); new `admin/src/knowledge/reading_sql.rs`, `admin/src/adapters/d1_readings.rs`; `admin/src/knowledge/mod.rs` (+`pub mod reading_sql;`); `admin/src/adapters/mod.rs` (+`pub mod d1_readings;`); `admin/src/adapters/worker_env.rs` (`EmptyReadings` import and value replaced by `D1Readings`); `admin/Cargo.toml` (+`backend-engine-a` only if p3 did not add it) | `ReadingId = String`; `READING_PAGE_SIZE = 50`; `valid_reading_id(&str) -> bool` (22 URL-safe base64 chars, 16 bytes); `ReadingFilter { needs_owner_only }`; `Cursor { started_at: u64, reading_id }`; `ReadingSummary { reading_id, started_at, release_id: ReleaseId, category: Category, question_type: Intent, fourth_card_drawn, needs_owner }`; `ReadingPage { readings, next: Option<Cursor> }`; `StageTrace { stage: u8, result: StageText, advice_target: Option<Position>, trace: TraceRecord }`; `ReadingTrace { reading_id, release_id, selection: Selection, cards: Vec<ReadingCard>, stages }`; `reading_sql::{READING_TTL_SECS, TRACE_READ_EVENT, READING_NOT_FOUND, LIST_*, TRACE_*, list_stmt(ReadingFilter, Option<&Cursor>, Option<u64>) -> SqlStmt, parse_list(&[String]) -> Result<ReadingPage, AppError>, page_from(Vec<ReadingSummary>) -> ReadingPage, trace_audit_metadata(&str) -> String, trace_audit_event(&WriteCtx, &str, &str) -> AuditEventInput, trace_stmts(&WriteCtx, &str, audit_id: &str) -> Vec<SqlStmt>, parse_trace(&[Vec<String>]) -> Result<Option<ReadingTrace>, AppError>, build_trace(..)}`; `D1Readings::new(D1Database)` implementing `ReadingAdminStore` | Task 01 records; p3 `ReadingAdminStore` trait, `knowledge/mod.rs`, `EmptyReadings` wiring (A1, A2); repo `SqlStmt`, `SqlParam`, `D1MasterData::query_rows`, `WriteCtx`, `new_audit_id`, `AuditEventInput`, `AppError` |
| `03_LIST_CURSOR` | new `admin/src/knowledge/cursor.rs`; `admin/src/knowledge/mod.rs` (+`pub mod cursor;`) | `CURSOR_CHARS = 86`; `encode_cursor(secret: &str, ReadingFilter, &Cursor) -> Result<String, AppError>`; `decode_cursor(secret: &str, ReadingFilter, token: &str) -> Result<Cursor, AppError>` | Task 02 model; repo `hmac`, `sha2`, `base64` |
| `04_OWNER_ROUTES` | new `admin/src/adapters/memory_readings.rs`, `admin/src/knowledge/reading_routes.rs`, `admin/tests/spec_003c_readings.rs`; `admin/src/adapters/mod.rs` (`readings_stub` → `memory_readings`); delete `admin/src/adapters/readings_stub.rs`; `admin/src/adapters/memory.rs` (import, field type, one `new()` line); `admin/src/knowledge/mod.rs` (+`pub mod reading_routes;`); `admin/src/lib.rs` (one merge line after p4's) | `MemoryReading { id, release_id, selection, started_at, baseline, baseline_trace, expansion }`; `MemoryReadings::{with_audit(Arc<Mutex<Vec<AuditEventInput>>>), insert, remove(&str), set_now(u64), set_audit_failure(bool)}` + `Default`; `MemoryStore.readings: Arc<MemoryReadings>`; `reading_routes::{routes() -> Router<AppPorts>, ListQuery, parse_list_query(Option<&str>) -> Result<ListQuery, AppError>, ReadingListBody}` | Tasks 02, 03; p3 `MemoryStore.readings`, `AppPorts.readings`; p4 merge line (A3); repo `RequireOwner`, `write_ctx`, `SecretStore::key_encryption_key` |
| `05_D1_READINGS_TESTS` | new `admin/tests/d1_readings.rs`; `Makefile` (`test-d1-readings-admin`, `test-d1: test-d1-readings-admin`) | none | Task 02 statements; `tools/d1-local` (`D1Local::migrated`, `exec`, `query`) |
| `06_ADMIN_OPENAPI_0_4_0` | `../docs/api/admin/openapi.yaml` (0.4.0), `admin/tests/spec_002b_integration/surface.rs`, `../docs/api/admin/knowledge.openapi.yaml` (superseded note) | contract 0.4.0: 12 operations, `ErrorEnvelope.details`, `RELEASE_NOT_READY`, responses `KnowledgeBadRequest`, `KnowledgeConflict`, `UploadTooLarge`, `OwnerOnly`, `ReadingNotFound`, parameter `ReleaseIdPath` | p4 routes and error mapping (A3, A4), Task 04 routes |
| `07_DOCUMENTATION` | new `docs/knowledges/features/owner-reading-trace.md`; `docs/knowledges/features/local-release-preview.md`, `docs/deployment.md`, `docs/architectures/reading-session-store.md`, `docs/architectures/admin-master-data.md`, `docs/knowledges/code-standards.md` | acceptance traceability table (scenarios 1 to 42) | p1 to p4 feature files (links), p4 module map rows |

### File edits shared with other plans
- `admin/src/knowledge/reading_model.rs`: p3 task 01 creates it, p5 task 02 replaces its contents (p3 A5).
- `admin/src/knowledge/mod.rs`: p3 creates it, p4 adds `http_error`, `dto`, `release_routes`; p5 adds `cursor`, `reading_sql`, `reading_routes`. One line each, no reordering.
- `admin/src/adapters/mod.rs`, `memory.rs`, `worker_env.rs`: p3 task 06 wires `EmptyReadings`; p5 tasks 02 and 04 replace only those lines.
- `admin/src/lib.rs`: p5 adds its merge line directly after p4's.
- `Makefile`: p5 adds its block after p3's `test-d1-knowledge-admin` block.
- `docs/knowledges/code-standards.md`, `docs/architectures/admin-master-data.md`: append only, after p1 to p4.

## 3b. Cross-Plan Assumptions
- **A1 (p3).** `admin/Cargo.toml` has `backend-engine-a` and `backend-knowledge-store`. Task 02 adds `backend-engine-a` only if it is missing.
- **A2 (p3).** p3 task 06 lands as written: `ReadingAdminStore { list_readings(&self, ReadingFilter, Option<Cursor>) -> Result<ReadingPage, AppError>; open_reading_trace(&self, &WriteCtx, &ReadingId) -> Result<ReadingTrace, AppError> }`, `AppPorts.readings: Arc<dyn ReadingAdminStore>`, `MemoryStore.readings: Arc<EmptyReadings>` (filled by `..Default::default()`), `worker_env` line `let readings: Arc<dyn ReadingAdminStore> = Arc::new(EmptyReadings);`. p3's test `memory_ports_share_one_audit_list_and_start_empty` keeps passing after Tasks 02 and 04. The list port has no clock parameter, so D1 uses `unixepoch()`, the trace uses `ctx.now_secs`, and `MemoryReadings` has its own clock.
- **A3 (p4).** p4 merges `crate::knowledge::release_routes::routes()` in `build_router` after the master-data routes; p5 adds its line after it. p4 owns `ErrorEnvelope.details` and `RELEASE_NOT_READY` in code; p5 documents them.
- **A4 (p4, answers p4 O2).** OpenAPI 0.4.0 documents `MissingSource` as 400 `VALIDATION_FAILED`, `NeverPublished` as 409 `CONFLICT`, `details.state` for a wrong-state conflict and `details.diagnostics` as `[{code, record, field}]` for an invalid release, as p4 implements them. If p4 O1 is resolved by adding `current_revision` to a stale-active conflict, the `KnowledgeConflict` description already names both keys and needs no change.
- **A5 (p1, R2 answered).** p1 no longer ships `trace_read_stmt` (Plan Audit: an unconditional insert would be a trap, and nothing uses it). p1 keeps only the name `audit::EVENT_TRACE_READ`, and p5's `TRACE_READ_EVENT` is pinned to it by the Task 02 test `the_trace_event_name_is_the_shared_crate_constant`. The trace audit is guarded by the session existence check in the same statement.
- **A6 (repo).** Migration 0004 keeps `expires_at = started_at + 2592000` (CHECK) and the index `reading_sessions_expiry (expires_at, reading_id)`. The keyset depends on both.

## 3c. Requests to other plans
- **R1 (p3).** Keep the `reading_model.rs` names and the two trait signatures above. p5 replaces the struct contents with typed fields; p3 code only names the types.
- **R2 (p1): answered by the Plan Audit.** `trace_read_stmt` is removed from p1; see A5.

## 3d. Deviations from the Shared Contract
- The list response field is `next_cursor` (omitted when there is no next page) and the model field is `ReadingPage.next`; the route encodes it.
- A malformed reading ID in the path returns the uniform 404, not 400, so the response never separates "malformed" from "missing".

## 3e. Proto-Spec Candidates
- **P5-PS1. Audit retention.** `knowledge.reading.trace_read` rows grow with every owner view. Why not now: retention is out of scope (spec section 6).
- **P5-PS2. Stored `needs_owner` flag.** A column or partial index written by the client would make the filter an index lookup. Why not now: the probe is bounded by the 30-day window and is a primary-key prefix lookup per row; a flag would need migration 0006 and a client write-path change.
- **P5-PS3. Separate cursor key.** A dedicated secret would let `KEY_ENCRYPTION_KEY` rotate without invalidating cursors. Why not now: a stale cursor only restarts the list from page one.
- **P5-PS4. Guarded audit planner in `backend-knowledge-store`.** One shared builder for the guarded trace-read insert. Why not now: only the admin Worker reads traces.

## 4. Preflight (every executor, before its task)
From `backend/`:

```bash
grep -n "pub trait ReadingAdminStore\|async fn list_readings\|async fn open_reading_trace" admin/src/knowledge/store.rs
grep -n "pub struct ReadingFilter\|pub struct Cursor\|pub struct ReadingPage\|pub struct ReadingTrace" admin/src/knowledge/reading_model.rs
grep -n "pub readings:" admin/src/ports.rs admin/src/adapters/memory.rs
grep -n "readings_stub\|EmptyReadings\|D1Readings\|MemoryReadings" admin/src/adapters/mod.rs admin/src/adapters/memory.rs admin/src/adapters/worker_env.rs
grep -n "backend-engine-a" admin/Cargo.toml
grep -n "release_routes::routes\|reading_routes::routes" admin/src/lib.rs
grep -n "reading_sessions_expiry\|expires_at = started_at + 2592000" migrations/0004_*.sql
```

Task 01 needs none of these. Tasks 02 and 03 need the first two greps and the p3 wiring lines. Task 04 also needs `release_routes::routes` (or follows its fallback note). Task 06 needs every p4 route (`grep -c "/v1/admin/knowledge/releases" admin/src/knowledge/release_routes.rs` is at least 1). If a line is missing or differs from A1 to A6, stop and report.

## 5. Task Manifest
> **Execution Policy**: Each task below MUST be executed by a dedicated, fresh **Executor / Coder** agent. Before execution, each agent must read this `00_OVERVIEW.md` file first. Strictly 1 agent per 1 task.
> Each line ends with the executor tier: `[model/effort]`. Order: 01 any time (before or in parallel with p1); 02 to 05 after p3 task 06; 04 after p4's router merge; 06 after all p4 route tasks; 07 last.

- [x] `01_READING_RECORDS_MOVE.md`: move the stored reading records and stage split, reassembly and digest checks into `engine-a`, re-exported by the client; SPEC-003b tests stay green. `[sonnet/medium]`
- [x] `02_READING_MODEL_AND_SQL.md`: typed reading model, list and trace statements with the guarded audit batch, row decoders, `D1Readings` and Worker wiring. `[sonnet/medium]`
- [x] `03_LIST_CURSOR.md`: signed opaque list cursor bound to the filter, constant-time check, unit tests. `[sonnet/medium]`
- [x] `04_OWNER_ROUTES.md`: `MemoryReadings`, the two owner routes, router merge, 14 host scenario tests; deletes `readings_stub.rs`. `[sonnet/medium]`
- [x] `05_D1_READINGS_TESTS.md`: 9 local-D1 tests of the reading SQL and the `test-d1-readings-admin` target. `[sonnet/medium]`
- [x] `06_ADMIN_OPENAPI_0_4_0.md`: merge the 12 operations, `details` and `RELEASE_NOT_READY` into the admin OpenAPI 0.4.0, update the surface test, mark the draft superseded. `[sonnet/medium]`
- [x] `07_DOCUMENTATION.md`: owner trace feature file with the acceptance traceability table, local-D1-only operator note, runbook measurement gate, architecture notes, learned rules. `[sonnet/medium]`

## 6. Open questions
- **O1.** A stored reading whose parts fail the length, count or digest check returns 500 after its trace-read audit row has committed (the batch cannot validate stage content in SQL). Accept, or audit only after decoding (which would need a second batch and lose the atomic read)?
- **O2.** The `EXPLAIN QUERY PLAN` assertion in Task 05 was checked on stock SQLite 3.53 only. If the pinned Wrangler rejects `EXPLAIN`, Task 05 ignores that one test and reports it.
- **O3.** `MemoryReadings` lists against its own clock (`set_now`) because the port has no clock parameter. If the Plan Auditor prefers a `now` parameter on `list_readings`, p3's trait and test change by one argument and Task 04's harness drops `set_now`.
