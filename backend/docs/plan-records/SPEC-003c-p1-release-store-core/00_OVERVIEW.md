# Plan 00: Overview & Task Manifest. SPEC-003c p1 release-store core

- **Spec**: [SPEC-003c Knowledge Release Admin API and Owner Trace Access](../../specs/SPEC-003c-knowledge-admin-api.md)
- **Estimate and Shared Contract**: [SPEC-003c-ESTIMATE.md](../SPEC-003c-ESTIMATE.md)
- **Decisions**: D23, D25, D28, D29, D34, D53, D54, D55, D56, D57, D58
- **Created**: 2026-12-12
- **Status**: READY (plan audit ALIGNED 2026-12-12; global positions 1 to 8 in [SPEC-003c-PLAN-AUDIT.md](../SPEC-003c-PLAN-AUDIT.md))

## 1. Objective & Architecture Impact

This plan builds the pure release-store core that the admin Worker (p3, p4) and `knowledge-local` (p2) share:

- **Engine A**: `PublicationReport` and `publication_report` (readiness counts, the one check that release reads and publication use, D55). `publication_issues` keeps its behavior. Confirmation groups `ConfirmGroup`, `ConfirmSelection` and `ReleaseSnapshot::fields_of` (D58).
- **New crate `backend-knowledge-store`** (`knowledge-store/`, host and wasm32, no `worker`, `axum` or `libc`): the statement model with literal rendering, read statements and `row_json` decoders with payload verification, the write guard, audit rows, and the planners for upload (create, replace, copy from a source), delete, submit, reopen, confirm, publish and rollback. Each planner checks the rules against rows the caller read and returns one guarded batch that the caller runs atomically.

No migration, route, port or adapter is in this plan. Execution starts with this plan. p2 and p3 depend on it.

### Executor environment

Run every command from `backend/` after:

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

The working tree holds uncommitted work of other plans. Never revert, stash, clean or reformat files a task does not list. Do not commit. Use one fresh Executor per task, in order.

### Verification done while planning

The code in tasks 01 to 07 was built in a scratch copy of `engine-a` plus the new crate (lean target dir under `/private/tmp`), not in the repo. I checked every task's end state separately, rebuilding each stage from the task files:

- Each stage passed `cargo fmt --check`, `clippy --all-targets -D warnings` (host) and `clippy --target wasm32-unknown-unknown -D warnings`.
- Test counts per binary: `readiness_report` 3, `confirm_groups` 6, `stmt` 5, `read` 8, `upload` 14, `review` 10, `publish` 7. All existing engine-a tests also passed.

In a further run, the rendered literal batches executed against real SQLite 3.43.2 with migrations 0001 and 0003. The batches covered:

- upload, a duplicate create, submit, a stale submit replay;
- a confirmation of more than 1,000 fields (every group plus records);
- publish, source copy, replace, delete and rollback.

Failed guards rolled back with `knowledge_guard_passed` and left no audit row. 8 audit rows remained for 8 commits, and every stored digest had type `blob`. The scratch test is not part of the plan. p3's real-D1 suite and p2's `make test-d1-knowledge` repeat these checks with the repo harnesses.

## 2. Battleground Summary

- **Debate Record**: [05_GUARD_AUDIT_UPLOAD/debate.md](../../battlegrounds/SPEC-003c-p1-release-store-core/05_GUARD_AUDIT_UPLOAD/debate.md)
- **Winning Approach**: Option B. Evidence goes in bulk: one `json_each` upsert per at most 1,000 rows, with the digests concatenated into one blob cut by `substr`. Guards are minimal: state, revision, payload digest as upper-case hex text and, for switches, the active pointer. There is no `evidence_generation` in any guard. Every write stays one atomic batch at any size. Option A (one statement per evidence row, knowledge-local's full guard) lost on atomicity, because large confirmations would need chunked batches. It also needs a stale-evidence error that the contract does not have.

No other task had competing approaches worth a debate. The statement model, the `row_json` read pattern and the chunk paging follow existing project patterns (client release reader, admin write engine).

## 3. Task Manifest

| Order | Task | Model / effort |
| :--- | :--- | :--- |
| 01 | [x] [Engine A publication report](01_PUBLICATION_REPORT.md) | sonnet / medium |
| 02 | [x] [Engine A confirmation groups](02_CONFIRMATION_GROUPS.md) | sonnet / medium |
| 03 | [x] [Crate scaffold: statement model, release types, errors](03_CRATE_SCAFFOLD.md) | sonnet / medium |
| 04 | [x] [Release reads and payload verification](04_RELEASE_READS.md) | sonnet / medium |
| 05 | [x] [Write guard, audit rows, upload planning](05_GUARD_AUDIT_UPLOAD.md) | sonnet / medium |
| 06 | [x] [Delete, submit, reopen, confirmation planning](06_REVIEW_PLANNERS.md) | sonnet / medium |
| 07 | [x] [Publish and rollback planning](07_PUBLISH_ROLLBACK.md) | sonnet / medium |
| 08 | [x] [Documentation](08_DOCUMENTATION.md) | sonnet / medium |

Order is strict. 01 and 02 can run in either order, but both must finish before 03. 08 runs last.

## 4. Interface Ledger

> Exact. All `knowledge-store` names are also re-exported at the crate root (`backend_knowledge_store::plan_upload` and `backend_knowledge_store::write::plan_upload` both work).

| Task | Creates / modifies | Exports (name, signature) | Consumes |
| :--- | :--- | :--- | :--- |
| 01 | `engine-a/src/knowledge/readiness.rs`, `engine-a/src/knowledge.rs`, new `engine-a/tests/readiness_report.rs` | `pub struct PublicationReport { pub complete: u32, pub missing: u32, pub unconfirmed: u32, pub issues: Vec<Diagnostic> }` (Clone, Debug, Default, Eq, PartialEq) with `pub fn is_ready(&self) -> bool`; `pub fn publication_report(snapshot: &ReleaseSnapshot, evidence: &[Evidence], first_publication: bool) -> PublicationReport`; `publication_issues` unchanged in signature and result | repo engine-a |
| 02 | `engine-a/src/knowledge/evidence.rs`, `engine-a/src/knowledge.rs`, new `engine-a/tests/confirm_groups.rs` | `pub enum ConfirmGroup { Category(Category), Rules }` (Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd), `ConfirmGroup::as_str(self) -> &'static str`, `impl FromStr for ConfirmGroup { type Err = UnknownSelection }` (`love`, `work`, `money`, `life`, `rules`); `pub enum ConfirmSelection { Record(String), Group(ConfirmGroup) }` (Clone, Debug, Eq, PartialEq); `pub struct UnknownSelection;` (Clone, Copy, Debug, Eq, PartialEq); `ReleaseSnapshot::fields_of(&self, &ConfirmSelection) -> Result<Vec<FieldKey>, UnknownSelection>` | repo engine-a |
| 03 | `Cargo.toml` (workspace member `knowledge-store`), `Cargo.lock` (path package only), new `knowledge-store/Cargo.toml`, `src/{lib,stmt,hex,release,error}.rs`, `tests/stmt.rs` | `pub mod stmt`: `enum Param { Text(String), Int(i64), Blob(Vec<u8>), Null }` with `to_sql_literal(&self) -> String`; `struct Stmt { pub sql: &'static str, pub params: Vec<Param> }` with `new`, `max_placeholder(&self) -> usize`, `to_literal_sql(&self) -> String` (one statement, no trailing `;`). `pub mod release`: `enum ReleaseState { Draft, InReview, Published }` (Clone, Copy, Debug, Eq, PartialEq) with `as_str`, `parse(&str) -> Option<Self>`; `struct Header { pub state, pub revision: u64, pub evidence_generation: u64, pub payload_bytes: usize, pub digest: [u8; 32] }` (Clone, Debug, Eq, PartialEq); `struct Active { pub release_id: Option<ReleaseId>, pub generation: u64 }` with `Active::NONE`; `struct ReleaseSummary { release_id, state, revision, payload_bytes, digest }`; consts `CHUNK_BYTES = 32768`, `MAX_RELEASE_BYTES = 16 MiB`, `CHUNK_PAGE_PARTS = 64`, `MAX_SAFE_INTEGER`. `pub mod error`: `enum StoreError` with exactly the contract's 12 variants. `StaleActive` has the shape `StaleActive { active: Active, current_revision: u64 }` (accepted p4 R5). Derives Clone, Debug, Eq, PartialEq; implements `Display` (fixed text, no content) and `std::error::Error` | tasks 01, 02 |
| 04 | `knowledge-store/src/{read,hex,lib}.rs`, new `tests/support/mod.rs`, `tests/read.rs` | `pub mod read`. SQL consts `HEADER_SQL`, `CHUNKS_SQL`, `EVIDENCE_SQL`, `LIST_SQL`, `ACTIVE_SQL`, each returning one `row_json` TEXT column. `header_stmt(&ReleaseId) -> Stmt`, `chunks_stmt(&ReleaseId, from_part: u32) -> Stmt` (parts `>= from_part`, ordered, at most 64), `evidence_stmt(&ReleaseId)`, `list_stmt()`, `active_stmt()`. Parsers: `parse_header(&[String]) -> Result<Header, StoreError>` (no row is `MissingRelease`), `parse_evidence(&[String]) -> Result<Vec<Evidence>, _>`, `parse_list(&[String]) -> Result<Vec<ReleaseSummary>, _>`, `parse_active(&[String]) -> Result<Active, _>` (no row is `Active::NONE`). `ChunkReader::new(&ReleaseId, &Header)`, `.next_stmt() -> Option<Stmt>`, `.push_page(&[String]) -> Result<(), _>`, `.parts() -> &[Vec<u8>]`. `assemble_payload(&Header, &[Vec<u8>]) -> Result<Vec<u8>, _>`; `decode_release(&ReleaseId, &Header, &[Vec<u8>]) -> Result<ReleaseSnapshot, _>` | tasks 01 to 03 |
| 05 | `knowledge-store/src/{audit,guard,write,lib}.rs`, `tests/upload.rs` | `pub mod audit`: `EVENT_UPLOAD`, `EVENT_DELETE`, `EVENT_SUBMIT`, `EVENT_REOPEN`, `EVENT_CONFIRM`, `EVENT_PUBLISH`, `EVENT_ROLLBACK`, `EVENT_TRACE_READ` (exact contract strings), `AUDIT_SQL`. `struct AuditActor { pub id, pub actor_user_id: String, pub created_at: u64 }`. `struct Audit { pub id, pub actor_user_id, pub event_type: &'static str, pub release_id: String, pub resulting_revision: Option<u64>, pub created_at: u64 }` with `Audit::new(&AuditActor, &'static str, &ReleaseId, Option<u64>)`, `metadata_json() -> String` (exactly `{"release_id":"<id>","revision":<n or null>}`) and `stmt() -> Stmt`. `EVENT_TRACE_READ` is a name only: there is no trace-read statement builder (removed by the Plan Audit, see section 5, p5). `pub mod guard`: `GUARD_ABSENT_SQL`, `GUARD_RELEASE_SQL`, `GUARD_SOURCE_SQL`, `GUARD_SWITCH_SQL`, `GUARD_FIRST_SWITCH_SQL`, `GUARD_CLEAR_SQL`; `check(&Header, revision: u64, ReleaseState) -> Result<(), StoreError>` (revision first, then state); `check_active(current: &Active, expected: &Active, current_revision: u64) -> Result<(), StoreError>`. `pub mod write`: `EVIDENCE_ROWS_PER_STMT = 1000`, the SQL consts, `evidence_inserts(&ReleaseId, &[Evidence]) -> Vec<Stmt>`, `validate_upload(&ReleaseId, &[u8]) -> Result<ReleaseSnapshot, StoreError>`, `plan_upload(target: &ReleaseId, body: &[u8], existing: Option<(&Header, &[Evidence])>, source: Option<(&Header, &ReleaseSnapshot, &[Evidence])>, expected_revision: Option<u64>, audit: Option<&AuditActor>) -> Result<Vec<Stmt>, StoreError>` | task 04 |
| 06 | `knowledge-store/src/{review,lib}.rs`, `tests/review.rs` | `pub mod review`: `RELEASE_DELETE_SQL`, `TRANSITION_SQL`, `EVIDENCE_BUMP_SQL`; `struct Confirmation { pub actor_id: String, pub confirmed_at_unix_ms: i64, pub review_ref: String }`; `valid_label(&str) -> bool`; `plan_delete(&ReleaseId, &Header, revision: u64, Option<&AuditActor>)`; `plan_transition(&ReleaseId, &Header, revision: u64, to: ReleaseState, Option<&AuditActor>)`; `resolve_selection(&ReleaseSnapshot, &[ConfirmSelection]) -> Result<Vec<FieldKey>, StoreError>`; `plan_confirm(&ReleaseId, &Header, &ReleaseSnapshot, revision: u64, fields: &[FieldKey], &Confirmation, Option<&AuditActor>)`. Each planner returns `Result<Vec<Stmt>, StoreError>` | tasks 02, 05 |
| 07 | `knowledge-store/src/{guard,publish,lib}.rs`, `tests/publish.rs` | `pub mod publish`: `PUBLISH_SQL`, `ACTIVATE_SQL`; `switched_active(&ReleaseId, current: &Active) -> Active`; `plan_publish(id: &ReleaseId, staged: (&Header, &ReleaseSnapshot, &[Evidence]), revision: u64, current: &Active, expected: &Active, audit: Option<&AuditActor>)`; `plan_rollback(target: &ReleaseId, header: &Header, current: &Active, expected: &Active, audit: Option<&AuditActor>)`. Both return `Result<Vec<Stmt>, StoreError>` | tasks 01, 05 |
| 08 | new `docs/knowledges/features/knowledge-store.md`; `docs/architectures/tech-stack.md`, `docs/architectures/engine-a-release-storage.md`, `docs/knowledges/code-standards.md` | documentation only | tasks 01 to 07 |

### Batch semantics (all planners)

- **Batch order.** Guard insert, changes, `DELETE FROM knowledge_write_guard WHERE singleton = 1`, then the audit insert last when an `AuditActor` is given. Each batch removes its own guard row. A failing predicate aborts the whole batch with `CHECK constraint failed: knowledge_guard_passed`. The same batch runs as one sequential SQLite script.
- **Results the caller derives** (planners return only statements):
  - upload: revision 1 when created, `expected + 1` when replaced;
  - submit and reopen: `revision + 1`;
  - confirm: revision unchanged, count `fields.len()`;
  - publish and rollback: the new pointer is `switched_active(id, current)`.
- **Failure explanation.** After a failed batch, the caller re-reads the same rows and runs the same planner again. A rule error it now returns is the answer. If it plans a batch again, the failure was the caller's own I/O failure.

### Answers to sibling requests

**p2 (`SPEC-003c-p2-knowledge-local-repoint`, section 3a)**

- **R0 module paths: accepted.** `pub mod stmt, release, error, read, write, audit` (plus `guard`, `review`, `publish`). Root re-exports also exist. Delete, transition and confirm live in `review`, not `write`. Publish and rollback live in `publish`. Import `plan_transition`, `plan_confirm`, `Confirmation` from `backend_knowledge_store::review` (or the root), and `plan_publish`, `plan_rollback` from `backend_knowledge_store::publish` (or the root).
- **R1 JSON map decoders: declined.** Alternative: every read statement returns one TEXT column `row_json` (the project's D1 read pattern, which the client reader and the admin master-data reads also use). The decoders take the column values:
  - `parse_header(&[String])`, `parse_evidence(&[String])`, `parse_active(&[String])` and `parse_list(&[String])`;
  - chunks through `ChunkReader::push_page(&[String])`.

  p2 maps each Wrangler `--json` row with `row["row_json"].as_str()`, which is one line in its bridge. Blobs arrive as upper-case hex inside `row_json`.
- **R2 literal rendering: accepted.** `to_literal_sql()` returns one statement without a trailing `;`. A statement without parameters renders as its `sql` unchanged. Text renders as `CAST(X'..' AS TEXT)` and blobs as `X'..'`, both data.
- **R3 batch shape: accepted, with one precision.** The batch removes its own guard row, and up to 16 MiB is accepted. A create with `existing: None` uses a plain `INSERT` for the header, but the first statement is the guard `NOT EXISTS (… release_id = ?1)`, so an existing ID fails the batch at the guard CHECK, before the `INSERT`. The batch still fails and changes nothing, which is what import replay needs.
- **R4 signatures: partly accepted.**
  - `chunks_stmt(&ReleaseId, from_part: u32)` is accepted as requested.
  - **Declined: the audit parameter.** It is `Option<&AuditActor>`, not `&Audit`. The planner builds the `Audit` itself, because only it knows the event type and the resulting revision. p2 passes `None`, or `Some(&actor)` when its local database has `audit_events`.
  - **Declined: `plan_publish` with eight separate parameters,** because clippy `too_many_arguments` fails and `#[allow]` is forbidden. The signature is `plan_publish(id, (header, snapshot, evidence), revision, current, expected, audit)`.
  - **Added: `current: &Active`** to `plan_publish` and `plan_rollback`, the pointer the caller read. The CLI passes the active pointer it read as `current` and the user's expected one as `expected`. Today's CLI reads them as the same value.
  - `plan_transition` and `plan_confirm` are as requested, with the `Option<&AuditActor>` audit parameter.
- **R5 planner semantics: accepted.** Replace drops changed evidence and bumps revision and evidence generation. A source copy carries evidence that is current in both releases and sets evidence generation to 1 when any is copied. Confirm rejects duplicates (`InvalidConfirmation`) and absent fields (`UnconfirmableField`) and keeps the revision. Publish uses `publication_report(.., current.generation == 0)`, where `current == expected` after the check, and returns the same issues `publication_issues` returns. The pointer moves to `generation + 1`.

  Two differences from today's CLI: rollback to an unpublished target is `NeverPublished`, not `WrongState`; and there is no `StaleEvidence` (see the battleground).
- **R6 derives and fields: accepted.** `Header`, `Active` and `StoreError` also derive `Eq, PartialEq`. `StoreError` has exactly the 12 contract variants. Note the accepted p4 R5 change: the arm is `StoreError::StaleActive { active, current_revision }`.
- **R7 audit metadata: accepted.** The metadata is exactly `{"release_id":"<id>","revision":<n>}`, with `"revision":null` for delete. The audit row columns are `actor_user_id` from the actor, `event_type`, `target_id` = release ID and `created_at` in seconds.

**p4 (`SPEC-003c-p4-admin-release-routes`)**

- **R4: accepted.** It was already the behavior in Task 05:
  - an existing release with no `revision` is `StaleRevision { current }`;
  - a `revision` on an absent ID is `MissingRelease`;
  - an existing release named together with a `source` is `StaleRevision { current }`.
- **R5: accepted.** `StoreError::StaleActive { active: Active, current_revision: u64 }`, where `current_revision` is the revision of the release being published or rolled back to (tasks 03, 05 and 07 are updated). This closes p4 open question O1.

## 5. Cross-Plan Assumptions

- **p3 (admin adapter).**
  - Executes each `Vec<Stmt>` as one D1 `batch()`. Binds `Param::Blob` as bytes; `Param::Int` may be bound as Real, because every integer use is `CAST(?N AS INTEGER)`. Reads each statement's `row_json` column.
  - Runs `ChunkReader` for downloads and decodes, `parse_active` for the current pointer, and re-reads and re-plans after a failed batch.
  - Returns `MissingSource` when the named source's header has no row.
  - Builds `AuditActor { id: <new audit id>, actor_user_id: ctx.actor_user_id, created_at: ctx.now_secs }` and `Confirmation { actor_id, confirmed_at_unix_ms: <Clock ms>, review_ref }`.
  - Its task 2 spike must confirm on local D1, through bound parameters, that `substr(?2, ..)` over a blob parameter stores a 32-byte blob and that the `INSERT ... SELECT ... WHERE true ON CONFLICT` upsert parses. If blob binding from wasm fails, the documented fallback is to bind hex text and change only `substr(?2, ..)` to `substr(unhex(?2), ..)` and the blob inserts to `unhex(?N)`. That would be a p1 change request, recorded for the auditor.
- **p4 (routes).**
  - Parses group names with `ConfirmGroup::from_str` and records as `ConfirmSelection::Record`, then calls `resolve_selection`. An empty selection is `InvalidConfirmation`; an unknown record or group is `UnconfirmableField`.
  - Rejects `revision` together with `source` before the store.
  - Maps `NotReady(PublicationReport)` to `RELEASE_NOT_READY` with `details.readiness`, and `StaleActive { active, current_revision }` to `details {"current_revision", "active"}`.
  - The upload validator diagnostic for an invalid score is `record = "input/base_rows/<i>/score"`, `field = "score"` (Task 05 test).
- **p2 (knowledge-local).** Consumes the interfaces above as answered. It never edits `knowledge-store/` and sends further needs as Interface Ledger requests.
- **p5.** It writes its own trace-read audit insert, guarded by the reading's existence in the same statement (p5 R2 answered by the Plan Audit). p1 therefore ships no `trace_read_stmt` (an unconditional insert would be a misuse trap). p5's tests assert that its `TRACE_READ_EVENT` equals `backend_knowledge_store::audit::EVENT_TRACE_READ`.
- **Shared files.** p1 edits `Cargo.toml` (workspace members) and `Cargo.lock` first. p3 and p5 touch `Cargo.lock` later in sequence. p1 does not touch the Makefile, `admin/` or `client/`.

### Shared Contract deviations (for the Plan Auditor)

1. The audit parameter is `Option<&AuditActor>`, not `&Audit`. `knowledge-local` has no `audit_events` table, and the event type and revision belong to the planner. `Audit` keeps the contract's fields.
2. Planners live in three modules: `write` (upload and shared statements), `review` (delete, transition, confirm, `Confirmation`) and `publish`. All are re-exported at the root.
3. `decode_release` takes `&Header`.
4. `plan_publish` takes `(id, (header, snapshot, evidence), revision, current, expected, audit)`; `plan_rollback` adds `current`.
5. `StaleActive` carries `current_revision` (p4 R5).
6. No guard compares `evidence_generation` (battleground).
7. Read parsers take `row_json` strings, and chunks are read 64 parts per page through `ChunkReader`.
8. No `trace_read_stmt`: the trace-read audit row is p5's guarded statement; p1 keeps only the `EVENT_TRACE_READ` name.
9. Rule check order: planners check the reviewed active pointer first (publish, rollback), then revision, then state; every revision-guarded write checks revision before state (`guard::check`).

## 6. Proto-Spec Candidates

- **PS-003c-p1-1 Blob type constraint on stored digests.** Add `typeof(...) = 'blob'` CHECKs for `knowledge_releases.payload_digest`, `knowledge_evidence.value_digest` and `knowledge_chunks.payload`. *Why Not Now?* It is a schema change outside SPEC-003c. Planner tests and p3's real-D1 tests check the type today.
- **PS-003c-p1-2 Paged evidence reads.** A full launch release has a few thousand evidence rows, read in one statement. A very large release could approach D1 result-size limits. *Why Not Now?* Real release size is about 0.5–1 MB and is unmeasured (spec runbook gate). Paging is premature until the measurement exists.
