# Plan Estimate: SPEC-003c

- **Spec**: [SPEC-003c Knowledge Release Admin API and Owner Trace Access](../../specs/SPEC-003c-knowledge-admin-api.md)
- **Created**: 2026-12-12
- **Gate**: `Status: APPROVED`, `spectre_audit: PASSED`, `complexity: complex` ([D56](../../decisions/D56.md), [D57](../../decisions/D57.md)). Decisions D52 to D57 read.
- **Recommended planner tier**: opus/medium per plan (D56, `complex`). The human may lower p3 to sonnet/high (HTTP wiring over a settled port).
- **Revision**: 2026-12-12, five plans per [D58](../../decisions/D58.md) and the amended spec (42 scenarios, confirmation groups). The owner approved the shared crate, the engine-a record move, query parameters, `details` and `RELEASE_NOT_READY`.

## 1. Sizing

Deliverables found in the spec: 12 admin operations (10 release operations, 2 owner reading operations), confirmation by record, category group or `rules` group (D58), a route-specific 2 MiB upload cap, whole-release validation before any write, revision and active-release guards, atomic release switches, 7 audited writes plus 1 audited trace read, a cursor-paged reading list, a merged OpenAPI minor version, operator documentation and a runbook gate. No new table is required by the spec. A supporting index migration for the reading list is likely (section 4, note 6).

Existing code that the cut builds on (Scout-style findings):

- `tools/knowledge-local/src/` (host only, about 800 lines): `storage.rs` (import, chunk write and read, digest check), `review.rs` (submit, reopen, edit, confirm, copy_draft, evidence, the `guarded()` predicate that aborts the whole script through the `knowledge_write_guard` CHECK), `activation.rs` (active pointer, `prepare_publication`, `rollback`, atomic `switch`), `d1.rs` (runs SQL text through the `wrangler` CLI, with `blob()`/`text()` literal rendering). The logic is welded to that string-literal runner, so it cannot be called from the wasm32 Worker as it stands.
- `engine-a/`: `parse_release_json` (the validator), `publication_issues` (returns only the diagnostics list, no counts), `ReleaseSnapshot::field_digest`, `Evidence`, `FieldKey`. It is already wasm-safe and used by the client Worker.
- `client/src/readings/store/release.rs` already reads releases from D1 in wasm (hex chunks, 64 parts per page, digest check). It is a read-only precedent, not reusable for writes.
- `client/src/readings/store.rs` (lines 107-254) holds the saved-reading record types (`Selection`, `ReadingCard`, `StageText`, `BaselineRecord`, `ExpansionRecord`, `TraceWeights`, `TraceVerdict`, `TraceDiagnostic`, `TraceRecord`). `saved.rs` holds the stage manifest (`bytes`, `parts`, `digest`) and 32 KiB part encoding. These depend only on engine-a types and serde.
- Admin Worker: `RequireAdmin` and `RequireOwner` extractors, the anchored-batch write pattern with `audit_events` (`master_data/write.rs`, `adapters/d1_master_data/stmt.rs`), `middleware/security.rs` (one global `config.max_body_bytes` cap, 65,536 in the memory config), `ErrorEnvelope { request_id, code, message }` with no detail field, the d1-local harness (`admin/tests/d1_write/`) and the host-router suites.
- Contract: `../docs/api/admin/openapi.yaml` is 1,537 lines at 0.3.0 and is pinned by `admin/tests/spec_002b_integration/surface.rs`. `../docs/api/admin/knowledge.openapi.yaml` is a per-row draft kept as reference only (D52).

### Key cut question 1: where the release-store logic moves

Options:

| Option | Verdict |
| --- | --- |
| A. Duplicate the logic inside `admin/` | Rejected. Two copies of the guard, evidence-carry and publish rules drift, and D55 requires that readiness and publication share one check. |
| B. Make `knowledge-local` wasm-capable in place | Rejected. It owns a CLI, `libc` file locks and `wrangler` process spawning. |
| C. New shared crate `backend-knowledge-store` (`knowledge-store/`): pure and I/O-free. It builds parameterised statement batches, decodes and verifies rows, and applies the state checks. The admin Worker executes the batches through D1 `batch()`. `knowledge-local` renders the same statements to literals and runs them through its existing runner. | Recommended. Mirrors the project's `backend-master-data` precedent (SPEC-002b D16). One source of truth, and the existing `make test-d1-knowledge` suite becomes the regression check for the re-point. |

The crate must not depend on `worker`, `axum` or `libc`, so `cargo check --target wasm32-unknown-unknown` includes it and the host tests run natively.

### Key cut question 2: sharing the client's reading store types for the trace view

The client crate is a Worker (`#[event(fetch)]` cdylib), so the admin Worker cannot depend on it (two `fetch` entry points in one wasm binary). The record types and the stage-manifest reassembly are pure serde over engine-a types. Recommendation: move them into a new `engine-a/src/reading_records.rs` and have `client/src/readings/store.rs` `pub use` them, so client code and wire format stay byte-identical. The admin reading adapter then reads `reading_sessions`, `reading_stage_parts` and `reading_traces` with the same decoder. The client's encode side and SQL stay in the client. The alternative, a lenient `serde_json::Value` pass-through in admin, needs no client change but loses the type check and duplicates the manifest format.

### Token estimate

Planner sessions are sized as context reading plus full code and tests at about 4 characters per token, plus Battleground and review allowance. Target 200k, stop at 300k. Task counts include each plan's documentation task. The five plans total about 640k planner tokens; each stays under about 200k.

## 2. Plans

| # | Plan name | Scope (what it owns) | Est. planner tokens | Est. tasks | Depends on (execution) |
| :--- | :--- | :--- | ---: | ---: | :--- |
| 1 | `SPEC-003c-p1-release-store-core` | New crate `knowledge-store/`: parameterised statement model, pure decode and verify of release rows, guarded write planners (upload create and replace, copy-from-source evidence carry, draft delete, submit, reopen, confirm), publish and rollback planners with the active-release guard, anchored audit row builder. Engine-a `PublicationReport` (counts), `publication_issues` derived from it, and the confirmation group enumeration (D58). | ~165k | 6 | none |
| 2 | `SPEC-003c-p2-knowledge-local-repoint` | Re-point `tools/knowledge-local` (`storage.rs`, `review.rs`, `activation.rs`) onto the shared planners through a literal renderer over its wrangler runner. CLI behavior, output and `make test-d1-knowledge` unchanged. | ~65k | 3 | p1 |
| 3 | `SPEC-003c-p3-admin-release-store` | Admin port traits (`KnowledgeAdminStore`, `ReadingAdminStore`) and `AppPorts` fields, the D1 adapter for the 10 release operations (batch execution, blob binding, applied probe, error mapping), the in-memory adapter for host tests, real-D1 atomicity, concurrency and audit tests. | ~165k | 7 | p1 |
| 4 | `SPEC-003c-p4-admin-release-routes` | Route-specific 2 MiB upload cap in the security middleware (64 KiB kept elsewhere), error envelope `details`, `RELEASE_NOT_READY`, the 10 release routes with the admin and owner role split, request validation, host scenario tests, local smoke extension. | ~115k | 5 | p1, p3 |
| 5 | `SPEC-003c-p5-owner-trace-contract` | Engine-a reading records move and client re-export, the reading list and trace D1 adapter (index migration, signed cursor, `needs_owner` filter, uniform 404, privacy), the 2 owner routes with the trace-read audit, merged OpenAPI 0.4.0 and surface test, operator documentation (including that `knowledge-local` is local only), deployment runbook gate, acceptance traceability. | ~160k | 7 | p3, p4 |

Total: 5 plans, 28 tasks, about 670k planner tokens.

Planning is parallel for all five plans against section 3. Execution order and parallelism:

1. p1 first (nothing else can start).
2. After p1: p2 and p3 are independent and can execute in parallel. p2 touches only `tools/knowledge-local/`; p3 touches only `admin/` and the Makefile. They share no file.
3. p4 after p3 (it needs the port, `AppPorts` and the adapters).
4. p5 after p4 for its router, cap and envelope work. p5 tasks 1 to 3 (records move, reading adapter, cursor) need only p3 and can run in parallel with p4. p5 tasks 4 to 7 need p4.
5. p2 can finish at any point before the final verification; nothing depends on it.

### Proposed task boundaries (execution order inside each plan)

| Plan | Tasks |
| --- | --- |
| p1 | 1. Crate scaffold, `Stmt`/`Param` model (bound text, integer, blob, null), workspace and `make check` wiring, host literal renderer. 2. Engine-a `PublicationReport` and the confirmation group enumeration (`love`/`work`/`money`/`life` groups, `rules` group, single records), with `publication_issues` unchanged in behavior. 3. Pure read side: header and chunk statements, digest and size verification, `decode_release`, release list rows, evidence rows. 4. Guarded write planners: create and replace upload with revision check and evidence carry or drop, copy from a named source, draft delete, submit and reopen, confirm over a resolved selection, each with the audit row anchored to the guard. 5. Publish and rollback planners, active pointer switch, first publication. 6. Crate documentation. |
| p2 | 1. Literal renderer bridge and re-point `storage.rs` import and load onto the shared read and write planners. 2. Re-point `review.rs` (submit, reopen, edit, confirm, copy_draft) and `activation.rs` (prepare_publication, commit, rollback). 3. Regression: `make test-d1-knowledge`, CLI output parity, local documentation touch-up limited to code comments. |
| p3 | 1. Port traits, outcome and error types, `AppPorts` fields, in-memory adapter for both ports. 2. D1 batch executor: bound statements, blob binding, applied probe, error map, bound-parameter and statement-size spike (section 4, note 2). 3. D1 reads: list releases with active and generation, one release with readiness, content download. 4. D1 writes: upload (create, replace, source copy), delete, submit, reopen, confirm. 5. D1 publish and rollback with active guard. 6. Real-D1 tests: atomicity, failed switch, two stale tabs, evidence carry, group confirmation, one audit event per write, nothing partial on failure, `make test-d1-knowledge-admin`. 7. Adapter documentation. |
| p4 | 1. Route-specific upload cap in `security.rs` and `AppConfig`, `ErrorEnvelope` `details`, `RELEASE_NOT_READY`, error mapping for stale revision, stale active, not ready, wrong state. 2. Request and response DTOs, query and body validation, path release ID parsing, role guards. 3. The 10 release handlers and router merge in `lib.rs`. 4. Host scenario tests for the Access, Upload, Review (including the group scenarios) and Readiness acceptance groups, plus 405, CORS and `no-store`. 5. Local smoke extension and route documentation. |
| p5 | 1. Engine-a `reading_records.rs` move and client `pub use` with client regression. 2. Migration `0006` list index (if the Battleground confirms it) and the D1 reading adapter: list, `needs_owner` filter, single reading and trace read. 3. Signed opaque cursor. 4. Owner routes, `RequireOwner`, uniform `404`, trace-read audit in the same batch. 5. Privacy and D1 tests (marker never appears, 120-reading paging, tampered cursor, expired and deleted readings). 6. Merged `openapi.yaml` 0.4.0, `surface.rs` update, stale knowledge draft pointer. 7. Operator docs, runbook measurement gate, `local-release-preview.md` update, acceptance traceability table. |

## 3. Shared Contract

Planners treat these as law. The spec and decisions control behavior. Names are proposals that the Plan Auditor checks. Where a row says "Battleground", the planner of the owner plan picks the mechanism and records it, without changing the interface shown.

### 3.1 Crates, modules and files

| Item | Path | Name / signature / shape | Owner plan | Used by |
| :--- | :--- | :--- | :--- | :--- |
| Shared release-store crate | `knowledge-store/Cargo.toml`, workspace `members` in `Cargo.toml` | package `backend-knowledge-store`, lib `backend_knowledge_store`; deps `backend-engine-a`, `sha2`, `serde`, `serde_json`; no `worker`, `axum`, `libc`; wasm32 and host | p1 | p3, `knowledge-local` |
| Statement model | `knowledge-store/src/stmt.rs` | `pub enum Param { Text(String), Int(i64), Blob(Vec<u8>), Null }`; `pub struct Stmt { pub sql: &'static str, pub params: Vec<Param> }`; `Stmt::to_literal_sql()` for host harnesses | p1 | p3, `knowledge-local` |
| Release rows | `knowledge-store/src/release.rs` | `ReleaseState { Draft, InReview, Published }`; `Header { state, revision: u64, evidence_generation: u64, payload_bytes: usize, digest: [u8; 32] }`; `Active { release_id: Option<ReleaseId>, generation: u64 }`; `CHUNK_BYTES = 32 * 1024`; `MAX_RELEASE_BYTES = 16 * 1024 * 1024` | p1 | p3 |
| Store error | `knowledge-store/src/error.rs` | `StoreError { MissingRelease, ReleaseIdMismatch, MissingSource, InvalidKnowledge(Vec<Diagnostic>), StaleRevision { current: u64 }, StaleActive(Active), WrongState(ReleaseState), InvalidConfirmation, UnconfirmableField, NotReady(PublicationReport), NeverPublished, Corrupt }` (no database variant; the adapters map their own I/O failure) | p1 | p3, p4 |
| Read planners | `knowledge-store/src/read.rs` | `header_stmt(&ReleaseId) -> Stmt`, `chunks_stmt(&ReleaseId, from_part: u32) -> Stmt`, `evidence_stmt(&ReleaseId) -> Stmt`, `list_stmt() -> Stmt`, `active_stmt() -> Stmt`; `decode_release(&ReleaseId, Header, &[Vec<u8>]) -> Result<ReleaseSnapshot, StoreError>` (verifies size, digest, parse, id) | p1 | p3 |
| Write planners | `knowledge-store/src/write.rs` | each returns `Result<Vec<Stmt>, StoreError>` as one atomic batch: `plan_upload(target: &ReleaseId, body: &[u8], existing: Option<(&Header, &[Evidence])>, source: Option<(&Header, &ReleaseSnapshot, &[Evidence])>, expected_revision: Option<u64>, audit: &Audit) `, `plan_delete(...)`, `plan_transition(id, header, revision, to: ReleaseState, audit)`, `plan_confirm(id, header, snapshot, revision, fields: &[FieldKey] /* resolved from a ConfirmSelection */, confirmation: &Confirmation, audit)`, `plan_publish(id, header, evidence_snapshot, revision, expected: &Active, audit)`, `plan_rollback(target, header, expected: &Active, audit)` | p1 | p3 |
| Guard and audit anchoring | `knowledge-store/src/guard.rs` | batch order is fixed: guard statement first (`INSERT INTO knowledge_write_guard`, fails the batch when the predicate on state, revision, evidence generation, digest and active pointer is false), the change statements, the audit insert last. A batch that fails commits nothing (D1 `batch()` rollback). Reuses table `knowledge_write_guard` from migration 0003 | p1 | p3 |
| Audit row | `knowledge-store/src/audit.rs` | `Audit { id: String, actor_user_id: String, event_type: &'static str, release_id: String, resulting_revision: Option<u64>, created_at: u64 }`; table `audit_events` (migration 0001); `metadata_json` is `{"release_id":..,"revision":..}` and never holds release content; event types `knowledge.release.upload`, `.delete`, `.submit`, `.reopen`, `.confirm`, `.publish`, `.rollback` and `knowledge.reading.trace_read` (`{"reading_id":..}` only) | p1 (release), p5 (trace read) | p3, p5 |
| Confirmation | `knowledge-store/src/write.rs` | `Confirmation { actor_id: String, confirmed_at_unix_ms: i64, review_ref: String }`; review ref 1 to 128 bytes, no control characters; actor and time come from the verified token and the `Clock` port, never from the body | p1 | p3, p4 |
| Readiness report | `engine-a/src/knowledge/readiness.rs`, re-exported from `knowledge.rs` | `pub struct PublicationReport { pub complete: u32, pub missing: u32, pub unconfirmed: u32, pub issues: Vec<Diagnostic> }`; `pub fn publication_report(&ReleaseSnapshot, &[Evidence], first_publication: bool) -> PublicationReport`; `publication_issues` stays and returns `publication_report(..).issues` | p1 | p3, p4 |
| Confirmation groups (D58) | `engine-a/src/knowledge/evidence.rs` | `pub enum ConfirmGroup { Category(Category), Rules }`; `pub enum ConfirmSelection { Record(String), Group(ConfirmGroup) }`; `ReleaseSnapshot::fields_of(&self, &ConfirmSelection) -> Result<Vec<FieldKey>, UnknownSelection>`. Category group = every record of that category: base rows with their texts (including relationship-status texts), overrides, contexts, verdict texts. `Rules` = `rules/four_weights`, `rules/turn_weights`, `rules/bounds`. Card display names (`cards/*`), status labels (`statuses/*`) and templates (`templates/*`) belong to no group and are selected as `Record`. An unknown record or group is an error and records no evidence. The request body names groups as `"love"`, `"work"`, `"money"`, `"life"`, `"rules"` | p1 | p4, p5 |
| Reading records (moved) | `engine-a/src/reading_records.rs`, `engine-a/src/lib.rs` | moved verbatim from `client/src/readings/store.rs`: `Selection`, `ReadingCard`, `StageText`, `BaselineRecord`, `ExpansionRecord`, `TraceWeights`, `TraceVerdict`, `TraceDiagnostic`, `TraceRecord`, plus the pure stage manifest `StageManifest { bytes, parts, digest }` and `reassemble_stage(manifest: &str, parts: &[String]) -> Result<String, RecordError>`; client keeps `pub use` so its API and stored JSON do not change | p5 | client, admin |
| Port traits | `admin/src/knowledge/store.rs` | `#[async_trait] pub trait KnowledgeAdminStore: Send + Sync` with `list_releases`, `read_release` (state, revision, readiness, `PublicationReport`), `read_content` (bytes, revision, state), `upload`, `delete_draft`, `submit`, `reopen`, `confirm`, `publish`, `rollback`; every write takes `&WriteCtx` (reuse `admin/src/master_data/write.rs`); `#[async_trait] pub trait ReadingAdminStore` with `list_readings(filter: ReadingFilter, cursor: Option<Cursor>) -> ReadingPage` and `open_reading_trace(&WriteCtx, &ReadingId) -> Result<ReadingTrace, AppError>` (writes the audit event atomically; `Ok` only if the audit row committed) | p3 | p4, p5 |
| `AppPorts` fields | `admin/src/ports.rs` | `pub knowledge: Arc<dyn KnowledgeAdminStore>`, `pub readings: Arc<dyn ReadingAdminStore>`; wired in `adapters/worker_env.rs` and `adapters/memory.rs`. p3 adds both fields (readings with an empty stub that p5 replaces); no other plan edits `ports.rs` or `AppPorts` (Plan Audit correction: the first draft said p2 and p4). Router merge lines in `lib.rs` belong to p4, then p5 | p3 | p4, p5 |
| Upload cap | `admin/src/config.rs`, `admin/src/middleware/security.rs` | `AppConfig::max_upload_bytes: usize = 2_097_152`; `fn body_cap(&Method, &str path) -> usize` returns it only for `PUT /v1/admin/knowledge/releases/{id}` (exactly one path segment after `releases/`), else `max_body_bytes` (65,536); over the cap returns `413 PAYLOAD_TOO_LARGE` before parsing, with the same CORS and security headers | p4 | p5 (OpenAPI), tests |
| Error envelope details | `admin/src/error.rs` | `ErrorEnvelope` gains `#[serde(skip_serializing_if = "Option::is_none")] details: Option<serde_json::Value>`; typed details only: `{"current_revision":n}`, `{"current_revision":n,"active":{"release_id":..,"generation":g}}`, `{"readiness":{complete,missing,unconfirmed,issues}}`; never release content or customer data | p4 | p5 |
| Codes | `admin/src/error.rs` | reuse `VALIDATION_FAILED` 400 (invalid release, with `record` and `field` in `details.diagnostics`), `NOT_FOUND` 404, `CONFLICT` 409 (stale revision, stale active, wrong state, unconfirmable) and `PAYLOAD_TOO_LARGE` 413; `RELEASE_NOT_READY` 409 (approved, D58) for a failed readiness check, with `details.readiness` | p4 | p3 |

### 3.2 Routes (admin Worker, all `Cache-Control: no-store`)

| Operation | Method and path | Role | Request | Success |
| :--- | :--- | :--- | :--- | :--- |
| List releases | `GET /v1/admin/knowledge/releases` | admin, owner | none | 200 `{ releases: [{release_id, state, revision, payload_bytes, digest}], active: {release_id \| null, generation} }` |
| Read release | `GET /v1/admin/knowledge/releases/{id}` | admin, owner | none | 200 `{release_id, state, revision, readiness: {complete, missing, unconfirmed, issues}}` |
| Download | `GET /v1/admin/knowledge/releases/{id}/content` | admin, owner | none | 200 `{release_id, state, revision, release: <stored JSON>}` |
| Upload | `PUT /v1/admin/knowledge/releases/{id}?revision=n&source=S` | admin, owner | raw release JSON body (at most 2,097,152 bytes); `revision` required for an existing draft and forbidden for a new ID; `source` allowed only when creating | 201 new draft at revision 1, 200 replaced draft; body `{release_id, state, revision}` |
| Delete draft | `DELETE /v1/admin/knowledge/releases/{id}?revision=n` | admin, owner | none | 204 |
| Submit | `POST /v1/admin/knowledge/releases/{id}/submit` | admin, owner | `{revision}` | 200 `{release_id, state, revision}` |
| Reopen | `POST /v1/admin/knowledge/releases/{id}/reopen` | admin, owner | `{revision}` | 200 same shape |
| Confirm | `POST /v1/admin/knowledge/releases/{id}/confirmations` | admin, owner | `{revision, review_ref, records?: [string], groups?: ["love"\|"work"\|"money"\|"life"\|"rules"]}` (at least one item) | 200 `{release_id, revision, confirmed: n}` |
| Publish | `POST /v1/admin/knowledge/releases/{id}/publish` | owner | `{revision, active: {release_id \| null, generation}}` | 200 `{active: {release_id, generation}}` |
| Roll back | `POST /v1/admin/knowledge/releases/{id}/rollback` | owner | `{active: {release_id \| null, generation}}` (the path ID is the target) | 200 `{active: {release_id, generation}}` |
| List readings | `GET /v1/admin/readings?needs_owner=true&cursor=..` | owner | optional filter and cursor | 200 `{readings: [{reading_id, started_at, release_id, category, question_type, fourth_card_drawn, needs_owner}], next_cursor?}` (at most 50) |
| Reading trace | `GET /v1/admin/readings/{id}` | owner | none | 200 `{reading_id, release_id, selection, cards, stages: [{stage, result, trace}]}` |

The route table is a proposal for planners and the OpenAPI author. The two request-shape choices that the spec leaves open (query parameters for upload revision and source, category matching) are listed in section 4.

### 3.3 Data and config

| Item | Path | Shape | Owner plan | Used by |
| :--- | :--- | :--- | :--- | :--- |
| Release tables | `migrations/0003_reading_knowledge.sql` | unchanged: `knowledge_releases`, `knowledge_chunks` (32 KiB parts, `part` 0 to 511), `knowledge_evidence`, `knowledge_active`, `knowledge_write_guard` | existing | p1, p3 |
| Reading tables | `migrations/0004_customer_readings.sql` | unchanged: `reading_sessions`, `reading_stage_parts`, `reading_traces`; admin reads only `reading_id`, `release_id`, `selection_json`, `baseline_json`, `expansion_json`, `started_at`, `expires_at`, stage parts and traces, never `intake_id` or `verifier` | existing | p5 |
| Reading list index | `migrations/0006_reading_admin_list.sql` | proposed `CREATE INDEX IF NOT EXISTS reading_sessions_recent ON reading_sessions (started_at DESC, reading_id DESC)`; created only if the Battleground shows the existing `(expires_at, reading_id)` index cannot serve an ordered keyset page. No column is added | p5 | p5 |
| Cursor | `admin/src/knowledge/cursor.rs` | opaque base64url of `(started_at, reading_id, filter flag)` plus an HMAC-SHA256 tag keyed by a key derived from the existing `SecretStore` key (domain-separated, no new binding); decode failure of any kind returns `400 VALIDATION_FAILED`; a cursor reveals nothing beyond list fields | p5 | p5 |
| Makefile targets | `Makefile` | `test-d1-knowledge-admin` (p3) added as a prerequisite of `test-d1` through a recipe-less line, then `test-d1-readings-admin` (p5) in the same way; no `[CLOUD]` target is added or changed | p3 | p4, p5 |
| Event type names | `knowledge-store/src/audit.rs` | exact strings listed in 3.1 | p1 | p3, p5 |

### 3.4 Acceptance ownership

Numbers follow the 42 scenarios in the amended SPEC-003c section 5 in order (Access 1-3, Upload 4-13, Review and confirmation 14-21 including the new `rules` group scenario, Readiness 22-29, Reading 30-37, Audit and contract 38-42). The planners must map numbers against the spec text, because the new `rules` scenario sits inside the Review group. One primary owner each. Supporting plans test their local invariants.

| Primary owner | Scenarios | Required evidence |
| :--- | :--- | :--- |
| p4 | 1-3 (release routes), upload cap scenarios (2,097,153 bytes, 70 KB on another route) | `401`, `403` for `admin` and `user` roles, both `413` cases, `no-store`. p5 repeats the role checks for the two reading routes |
| p3 | Remaining Upload, all Review and confirmation (including category and `rules` group), all Readiness and publication, deletion | Real-D1 and memory-store behavior: 1.5 MB upload, invalid record, ID mismatch, evidence keep and drop, stale revision, source carry, unknown source, state rejection, submit and reopen, group confirmation scope and staleness, delete, readiness, publish, first publication, two-tab race, rollback, failed switch, immutability. p1 proves the pure planners and group resolution. p4 proves the HTTP status and body of each |
| p3 | Audit scenarios for the seven writes and the failed-write scenario | Exactly one audit event per write, no partial state on a failed batch |
| p5 | Reading list and trace scenarios (8) | Paging 50, 50, 20, `needs_owner` filter, seven-field entry, tampered cursor, both stage traces plus one audit event, marker privacy, uniform `404`, no audit on list |
| p5 | Merged contract, operator documentation, runbook prerequisite | 12 operations under 0.4.0, documentation statements |
| p2 | none (regression only) | `make test-d1-knowledge` and CLI parity prove the re-point changes nothing |

## 4. Notes

1. **Cut rationale.** p1 and p3 hold the correctness-critical, concurrency-heavy logic and are separate sessions. p2 is the owner-requested separate re-point of `knowledge-local`. p4 is HTTP surface over a settled port and is the smallest of the large plans. p5 carries the owner-only read side (different data, cursor, privacy surface) and the contract and documentation close-out.
2. **D1 limits (spike in p3 task 2).** Fact checked by the owner (D58): Cloudflare counts one `db.batch()` as a single query against the per-invocation limit, so the 64-chunk upload batch is not limited by the Free-plan query count. The planner still checks the per-statement limits that apply inside a batch (SQL length, bound-parameter count, blob size per bind) and chooses how many 32 KiB parts go in one `INSERT`. Local D1 may not enforce these limits, so the spike records what is documented versus tested. If a limit forces a smaller batch the atomic switch is unaffected, only the statement grouping.
3. **Blob binding from wasm (p3 task 2).** The admin adapter binds integers as `D1Type::Real` (known trap in `stmt.rs`). The release tables store `payload` and `payload_digest` as BLOB and the guard compares the digest blob, so the spike must prove blob parameters work through `worker::D1` and that integer columns used by the guard (`revision`, `generation`) compare correctly. Fall back to hex comparison, like the client reader, if not.
4. **Confirmation groups are decided (D58).** p1 implements `fields_of(ConfirmSelection)` exactly as in section 3.1. Remaining planner work is to map the real record names in `engine-a` (`base/...`, `overrides`, `contexts`, `verdicts/...`, status text records) onto the category group and to prove with a test that the groups plus individual records cover every field the readiness check requires, with `cards/*`, `statuses/*` and `templates/*` reachable only as records.
5. **Atomicity pattern.** knowledge-local aborts a script through a failing CHECK on `knowledge_write_guard`. D1 `batch()` rolls back on any failing statement, so the same guard works. p1 combines it with the admin audit anchoring (audit last, so a rolled-back batch leaves no audit event). p3's real-D1 suite exercises a forced failure for every write, as SPEC-002b did.
6. **Reading list performance and filter (p5).** `reading_sessions` is indexed by `(expires_at, reading_id)` only. Newest-first keyset paging needs an index on `started_at` (proposed migration `0006`). The `needs_owner` result lives in the first `reading_stage_parts` text of a stage (a `StageText::NeedsOwner` record is small, so it sits in part 0). A SQL filter must use `json_valid` before `json_extract` or one bad row aborts the query. The Battleground may prefer the baseline and expansion manifests. The expiry predicate also protects the single-reading read, so expired and deleted readings return the identical `404`.
7. **Error envelope (p4).** Approved by D58: optional `details` object and the new `RELEASE_NOT_READY` 409 code. p5 documents both in OpenAPI 0.4.0.
8. **CPU on the Free plan.** Validation of a 2 MB body (serde parse, `parse_release_json`, SHA-256 of the body and of fields, chunk binding) is the dominant cost and may exceed 10 ms. The spec forbids loading real data before the measurement and puts the run out of scope. Plans write the local synthetic fixture and the runbook gate only. No cloud measurement, `[CLOUD]` target or deployment is planned.
9. **knowledge-local re-point (p2).** It keeps the local-only CLI contract and its existing tests (`tools/knowledge-local/tests/d1`, `make test-d1-knowledge`). The shared crate and the admin path do not depend on it. Risk: the existing CLI renders SQL literals and runs a script, while the shared planners emit bound statements. p2's renderer must produce equivalent literals (blob as hex, text escaped), and p1 ships that renderer (task 1) so p2 only wires it.
10. **Edits to shared files.** `Cargo.toml` (workspace members), `Cargo.lock`, `Makefile`, `admin/Cargo.toml`, `admin/src/ports.rs`, `admin/src/lib.rs`, `admin/src/error.rs` and `admin/src/middleware/security.rs` each have one owner in section 3. `Makefile` and `Cargo.lock` can be touched by p1, p3 and p5 in sequence. p2 and p3 run in parallel and must not both edit them: p2 edits no Makefile line, p3 adds its target in its own plan. The Plan Auditor checks this.
11. **Reused, not rebuilt.** `RequireAdmin` and `RequireOwner`, `WriteCtx` and `Clock`, the d1-local harness, the `respond` helper pattern and the existing admin CORS methods (`PUT`, `DELETE` already allowed by D16). No frontend, no deployment, no live inference, no real reader data.
12. **Process.** This estimate does not update `HANDOFF.md` or `TODO.md`. The orchestrator does that after the human confirms the cut.

### Open items

All seven owner questions of the first estimate are answered (D58). Still open for planners or the orchestrator:

1. p1 and p2 both touch statement rendering. If the planner of p2 finds the shared literal renderer insufficient, it records an Interface Ledger request to p1 rather than editing the crate.
2. Whether the `needs_owner` filter is a SQL `json_extract` or a manifest read is a p5 Battleground choice, with the index migration conditional on it.
3. The new `rules` group scenario shifts scenario numbers after it. The final Plan Audit should confirm the numbering against the spec.
