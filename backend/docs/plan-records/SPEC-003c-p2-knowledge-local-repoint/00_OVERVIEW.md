# Plan 00: Overview & Task Manifest

- **Spec**: [SPEC-003c Knowledge Release Admin API and Owner Trace Access](../../specs/SPEC-003c-knowledge-admin-api.md)
- **Estimate**: [SPEC-003c-ESTIMATE.md](../SPEC-003c-ESTIMATE.md), plan 2 (`SPEC-003c-p2-knowledge-local-repoint`)
- **Created**: 2026-12-12
- **Status**: READY (plan audit ALIGNED 2026-12-12; global positions 9 to 12 in [SPEC-003c-PLAN-AUDIT.md](../SPEC-003c-PLAN-AUDIT.md))
- **Depends on (execution)**: p1 `SPEC-003c-p1-release-store-core` fully executed. Task 01 of this plan does not need p1 and can run any time before task 02. Nothing depends on this plan. It touches only `tools/knowledge-local/`, `Cargo.lock` (the `knowledge-local` entry) and three documentation files.

## 1. Objective & architecture impact

`tools/knowledge-local` builds release SQL by hand (`storage.rs`, `review.rs`, `activation.rs`, about 760 lines) and runs it through Wrangler. This plan moves every read and write onto the `backend-knowledge-store` planners and decoders from p1, so the guard, evidence carry, readiness and publication rules exist once for the admin Worker and the CLI (D58 item 1). The CLI's verbs, messages, public Rust API and `make test-d1-knowledge` stay unchanged (acceptance ownership 3.4: p2 is regression only). The CLI stays local only (D55).

Mechanism:
- `d1::script(&[Stmt])` renders a shared batch with p1's `Stmt::to_literal_sql()` and `Db::run_batch` runs it as one Wrangler script. Wrangler runs a script atomically (proven today by `upgrade_preserves_populated_0002_and_batch_failure_rolls_back`), which gives the same all-or-nothing behavior as D1 `batch()`.
- `bridge.rs` reads header, chunk pages, evidence and the active pointer with p1's statements, passes the `row_json` column of each Wrangler row to p1's `parse_*` decoders and `ChunkReader`, builds the local `AuditActor` (the planners build the audit row from it), and maps the shared `StoreError` to the CLI `StoreError`.
- Local pre-checks (input size, ID, revision and state, provenance, active pointer) stay in the CLI, in today's order, so every error the tests match on comes out the same. After a failed batch the CLI re-reads and diagnoses as today.
- `Db::migrate` applies `0001_init_auth.sql` before `0003_reading_knowledge.sql`, so the shared batch's `audit_events` insert succeeds. Every local write leaves one audit row with actor `knowledge-local`.
- `StaleEvidence` stays a CLI-only check: p1's guards do not compare the evidence generation, so `Publication::commit` re-reads the pointer and header before it runs the batch (task 03).
- `ReleaseState`, `Active` and `Confirmation` become re-exports of the shared types (same names and fields). `sha2`, the literal helpers `hex`/`unhex`/`blob`/`text` and all hand-written release SQL are removed from the CLI.
- `Publication` carries its planned batch; `commit` runs it.

## 2. Battleground summary

- **Debate record**: [docs/battlegrounds/SPEC-003c-p2-knowledge-local-repoint/01_BRIDGE_AND_STORAGE/debate.md](../../battlegrounds/SPEC-003c-p2-knowledge-local-repoint/01_BRIDGE_AND_STORAGE/debate.md)
- **Question**: the shared write planners always append an `audit_events` insert; local D1 has no such table.
- **Winner**: Option A. Local D1 applies `0001_init_auth.sql` and the CLI passes `Some(&AuditActor)` (actor `knowledge-local`). Note: p1's final planners take `Option<&AuditActor>` (the contract's `&Audit` was changed by p1, see p1 answer R4); the CLI always passes `Some`, so every local write is audited. Rejected: B, a feature-gated unaudited mode in the shared crate (adds a skip path to the API the cloud uses); C, filtering the audit statement out of the batch (couples the CLI to statement text and order).
- No other task has several real approaches. The order of local pre-checks is fixed by the existing tests, and the bridge follows the Shared Contract.

## 3. Interface Ledger

| Task | Creates / modifies | Exports (name, signature) | Consumes (and where it comes from) |
| :--- | :--- | :--- | :--- |
| `01_CLI_PARITY` | creates `tools/knowledge-local/tests/d1/cli.rs`; modifies `tools/knowledge-local/tests/d1/main.rs` (`mod cli;`) | none (tests `import_and_preview_messages_are_unchanged`, `state_directory_inside_the_checkout_is_refused`) | `State`, `minimal` (repo, `tests/d1/main.rs`); binary `knowledge-local` |
| `02_BRIDGE` | modifies `tools/knowledge-local/Cargo.toml` (+ `backend-knowledge-store = { path = "../../knowledge-store" }`), `Cargo.lock` (`knowledge-local` entry only), `src/lib.rs` (`mod bridge;`), `src/d1.rs`, `src/storage.rs` (type re-exports); creates `src/bridge.rs`, `src/bridge/tests.rs` | crate-private: `d1::script(batch: &[Stmt]) -> String`; `Db::run_batch(&self, batch: &[Stmt]) -> Result<Vec<Vec<Row>>, DbError>`; `pub(crate) struct d1::Scratch(pub(crate) PathBuf)` with `pub(crate) fn new() -> Result<Self, DbError>`; `bridge::LOCAL_ACTOR: &str = "knowledge-local"`; `bridge::local_actor() -> Result<AuditActor, StoreError>`; `impl From<backend_knowledge_store::error::StoreError> for crate::StoreError`; `bridge::read_header(&Db, &ReleaseId) -> Result<Header, StoreError>`; `bridge::read_release(&Db, &ReleaseId) -> Result<(Header, ReleaseSnapshot), StoreError>`; `bridge::read_review(&Db, &ReleaseId) -> Result<(Header, ReleaseSnapshot, Vec<Evidence>), StoreError>`; `bridge::read_active(&Db) -> Result<Active, StoreError>`. Public: `knowledge_local::{ReleaseState, Active}` are now `pub use backend_knowledge_store::release::{ReleaseState, Active}` | p1: `stmt::{Stmt, Param}`, `Stmt::to_literal_sql`, `release::{Header, Active, ReleaseState}`, `read::{header_stmt, chunks_stmt, evidence_stmt, active_stmt, parse_header, parse_evidence, parse_active, ChunkReader, decode_release}` (all taking `row_json` strings, `decode_release(&ReleaseId, &Header, &[Vec<u8>])`), `error::StoreError`, `audit::AuditActor`; engine-a `PublicationReport` (p1) |
| `03_REPOINT_STORE` | replaces `src/storage.rs`, `src/review.rs`, `src/activation.rs`, `src/lib.rs`; modifies `src/d1.rs` (migrations, removes `hex`/`unhex`/`blob`/`text`, `sql_values_are_data`, extends the failed-import test), `Cargo.toml` (removes `sha2`), `Cargo.lock`; creates `src/local_audit_tests.rs` | Public API unchanged in names: `Store::{open, initialize, import, load, submit, reopen, edit, confirm, copy_draft, evidence, active, load_published, load_active, prepare_publication, rollback}`, `Publication::commit`, `StoreError` (same 14 variants), `ImportOutcome`, `StoredRelease`, `MAX_INPUT_BYTES` (now `= backend_knowledge_store::release::MAX_RELEASE_BYTES`, 16 MiB). `knowledge_local::Confirmation` is now `pub use backend_knowledge_store::review::Confirmation`. `Publication` gains private field `batch: Vec<Stmt>` | p1: `write::plan_upload`, `review::{plan_transition, plan_confirm, Confirmation}`, `publish::{plan_publish, plan_rollback, switched_active}`, `release::MAX_RELEASE_BYTES`; task 02 bridge; migration `0001_init_auth.sql` (repo) |
| `04_DOCUMENTATION` | creates `docs/knowledges/features/knowledge-local-shared-store.md`; appends to `docs/architectures/engine-a-release-storage.md` and `docs/knowledges/code-standards.md` | none | tasks 01 to 03 |

## 3a. Interface Ledger requests to p1 (resolved)

p2 was written before p1 finished. p1's answers (p1 `00_OVERVIEW.md`, "Answers to sibling requests") and the Plan Audit settle every request. Tasks 02 and 03 are written against the final forms:

- **R0 module paths: accepted.** `write` (upload), `review` (delete, transition, confirm, `Confirmation`), `publish` (publish, rollback, `switched_active`), plus `stmt`, `release`, `error`, `read`, `audit`.
- **R1 JSON map decoders: declined by p1.** Every read statement returns one TEXT column `row_json`; the decoders take those strings (`parse_header(&[String])`, `parse_evidence`, `parse_active`, `parse_list`, `ChunkReader::push_page(&[String])`). The bridge maps each Wrangler row with `row["row_json"].as_str()`.
- **R2 literal rendering: accepted.** `Stmt::to_literal_sql()` renders one statement without a trailing `;`; a statement without parameters renders as its `sql`.
- **R3 batch shape: accepted.** Guard first, audit last, the batch removes its own guard row; a create over an existing ID fails at the guard, before the `INSERT`; up to 16 MiB.
- **R4 signatures: partly changed by p1.** Audit is `Option<&AuditActor>`, not `&Audit`; `plan_publish(id, (header, snapshot, evidence), revision, current, expected, audit)`; `plan_rollback(target, header, current, expected, audit)`; `chunks_stmt(&ReleaseId, from_part: u32)` as requested.
- **R5 planner semantics: accepted.** Rollback to an unpublished target is `NeverPublished` (the CLI checks the state first, so it stays unreached); there is no `StaleEvidence` in the shared crate, so the CLI keeps its own check (section 1).
- **R6 derives: accepted.** `StoreError::StaleActive { active, current_revision }` (the CLI keeps `StaleActive(Active)` and drops the revision).
- **R7 audit metadata: accepted.** `{"release_id":"<id>","revision":<n>}`, `actor_user_id` from the actor.

## 3b. Cross-Plan Assumptions

- p1 is executed before tasks 02 and 03 (global order in `docs/plan-records/SPEC-003c/SPEC-003c-PLAN-AUDIT.md`), the crate path is `knowledge-store/`, package `backend-knowledge-store`, already a workspace member and in `Cargo.lock` (p1 owns those edits).
- `Cargo.lock`: p2 changes only the dependency list inside the `knowledge-local` package entry (task 02 adds `backend-knowledge-store`, task 03 removes `sha2`). p3 edits the `backend-admin` entry. If p2 and p3 execute at the same time in one working tree, run the two lock refreshes one after the other (Plan Auditor: serialize p2 task 02/03 lock steps against p3's).
- p2 edits no Makefile line. `make test-d1-knowledge` keeps running `cargo test --locked -p knowledge-local -- --ignored --test-threads=1`, which now also runs the in-crate ignored tests added here. `make check`'s wasm32 exclusion of `knowledge-local` stays as is.
- p5 owns the update of `docs/knowledges/features/local-release-preview.md`, including the "local D1 only" statement (spec acceptance). p2 writes a separate feature file and appends one section each to `docs/architectures/engine-a-release-storage.md` and `docs/knowledges/code-standards.md`; if p1's documentation task also appends to `engine-a-release-storage.md`, both are append-only sections and the auditor orders them.
- Event type strings `knowledge.release.upload|submit|reopen|confirm|publish|rollback` exactly as Shared Contract 3.1. Import, edit and copy all use `knowledge.release.upload`.
- `migrations/0001_init_auth.sql` stays `IF NOT EXISTS` only and `audit_events` keeps no foreign key on `actor_user_id`.

## 3c. Proto-Spec Candidates

- **P2-PS1 Local CLI verbs for review and publication.** `Store` has submit, reopen, edit, confirm, copy, publish and rollback, but the binary exposes only `import` and `preview`; operators use the admin API for the rest. Why not now: the spec keeps the CLI a local preview tool (D55) and p2 is regression only.
- **P2-PS2 Single-script multi-page reads.** Releases above one chunk page need one Wrangler process per extra page (about 0.5 s each). A `read::page_count`/page-size export from p1 would let the CLI read all pages in one script. Why not now: only affects local preview of releases over the page size; correctness is covered by the digest check.

## 4. Task manifest

> **Execution Policy**: Each task below MUST be executed by a dedicated, fresh **Executor / Coder** agent. Before execution, each agent must read this `00_OVERVIEW.md` file first. Strictly 1 agent per 1 task.
> Each line ends with the executor tier: `[model/effort]`. Tasks run in order; each is read together with this file.

- [x] `01_CLI_PARITY.md`: characterization tests that pin every CLI message, exit status and stream on today's code (runs before p1 is needed) `[sonnet/medium]`
- [x] `02_BRIDGE.md`: shared crate dependency, `d1::script` and `Db::run_batch`, `bridge.rs` (paged reads through p1 `row_json` decoders and `ChunkReader`, local `AuditActor`, error mapping), `ReleaseState`/`Active` re-exports; red/green with host and local-D1 tests `[sonnet/medium]`
- [x] `03_REPOINT_STORE.md`: replace `storage.rs`, `review.rs`, `activation.rs` with planner calls, migrate 0001 + 0003, remove literal helpers and `sha2`, audit-row tests, full `make test-d1-knowledge` regression with `tests/d1` unchanged `[sonnet/medium]`
- [x] `03b_EVIDENCE_STATEMENT_SIZE.md`: deviation fix (2026-12-13) in p1's crate: `evidence_inserts` keeps each literal-rendered statement within D1's 100,000-byte statement limit (`MAX_STATEMENT_BYTES`); local D1 rejected task 03's confirm script with `SQLITE_TOOBIG`. Then re-run task 03 section 7 and mark 03 and 03b `[sonnet/medium]`
- [x] `04_DOCUMENTATION.md`: feature doc `docs/knowledges/features/knowledge-local-shared-store.md`, architecture and code-standards appendices `[sonnet/medium]`

## 5. Acceptance evidence (regression only, Shared Contract 3.4)

| Evidence | Where |
| :--- | :--- |
| `make test-d1-knowledge` passes with `tests/d1/import.rs`, `preview.rs`, `workflow.rs` unedited | task 03 section 7 |
| CLI output parity | task 01 `tests/d1/cli.rs`, still green after task 03 |
| One audit row per local write, none for rejected or failed writes, guard table empty after failure | task 03 `local_audit_tests.rs`, `activation_failure_rolls_back_pointer_and_writes_no_audit`, `valid_import_rolls_back_after_second_chunk_write_fails` |
| p1 read statements and decoders work on Wrangler output across chunk pages | task 02 `shared_read_statements_decode_releases_written_by_the_cli`, `a_missing_chunk_page_is_corrupt` |

One existing in-crate test changes: `activation_failure_rolls_back_publication_state_and_pointer` built `Publication` by hand and becomes `activation_failure_rolls_back_pointer_and_writes_no_audit` (forced failure on the shared pointer switch through rollback). Failed-publish atomicity is covered by p1's planner tests and p3's real-D1 forced-failure tests.

## 6. Open questions

None. The two questions of the first draft were settled by the Plan Audit: R1 was declined by p1 and the bridge decodes `row_json` strings; `plan_publish` takes `(header, snapshot, evidence)` as one tuple in both p2 and p3.
