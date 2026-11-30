# Plan 00: Overview & Task Manifest

- **Spec**: [SPEC-002b](../../specs/SPEC-002b-master-data-admin-write.md) (plan p2 of five, `SPEC-002b-p2-taxonomy-writes`)
- **Estimate**: [SPEC-002b-ESTIMATE.md](../SPEC-002b/SPEC-002b-ESTIMATE.md) (scope: section 2 row 2; Shared Contract: section 3; owner decisions: section 5)
- **Created**: 2026-11-26
- **Status**: COMPLETED (verified 2026-11-30, see `security-audit.md`)

## 1. Objective & Architecture Impact
Fill the taxonomy slice of the admin write API that plan p1 prepares: **12 operations** (create, replace, delete for categories, situations, suggestions and positions) with validation, database-enforced references, one audit row per change, the D10 category delete (one audit row per moved situation and suggestion), server-generated UUIDv4 suggestion ids, D1 SQL, the memory adapter, routes and tests. Scenarios owned: 15 (create path), 16, 18, 21, 22, plus the taxonomy slice of 14 (situation with an unknown category), 26 (read, PUT back unchanged) and 8, 9, 10, 13 (auth and size, repeated for the 12 routes).

Architecture impact: no migration, no new crate, no new dependency (`uuid` with `v4` and `js` is already in `admin`). New files are limited to what the Shared Contract gives p2, plus test files below `taxonomy/` directories that p2 owns. p2 adds no module line to p1's `master_data/mod.rs`: changed-field lists come from p1's `write::{all_fields, changed_fields}` (Plan Audit 2026-11-27).

Pattern used by every write (p1's anchored batch, run with `db.run_guarded`):
- Create and update batch: the data statement (main, index 0), then p1's `audit_stmt(ctx, &spec, audit_id)` (`WHERE changes() = 1`). Delete batch: the `DELETE` (main), then `audit_stmt`. `run_guarded` appends the applied probe. `Ok(false)` is 404.
- A duplicate key fails the primary key (409), a missing category fails the foreign key (400 `INVALID_REFERENCE`); p1's error map classifies, the whole batch rolls back.
- An update reads the stored record first (`read::admin_reading_config(db)`) to compute `changed_fields` with p1's `changed_fields(&stored, &body, &[])` (alphabetical order), shared by both adapters.
- The category delete is six statements plus the probe and does not grow with the data (audit rows for moved items first, they are no-ops for a missing category; then the two `UPDATE`s; then the `DELETE` as main; then `audit_stmt`).

Statement budget (Workers Free, 50 queries, auth 2): create 2 + probe, update one read batch (p1: at most 5) plus 2 + probe, delete 2 + probe, category delete 6 + probe. Worst case per request: 2 + 5 + 3 = 10, category delete 2 + 7 = 9.

## 2. Battleground Summary
- [02-update-delete-write-shape](../../battlegrounds/SPEC-002b-p2-taxonomy-writes/02-update-delete-write-shape/debate.md): read-first with Rust diff (A) beat SQL-computed changed fields (B); the guarded `WHERE EXISTS` audit insert of the record is superseded by p1's anchored batch (`WHERE changes() = 1`, Plan Audit 2026-11-27). Reasons: one `AuditSpec` definition (Shared Contract), no SQL diff to keep in step with the memory adapter, no comparison on the REAL-binding path. Accepted residual risk: a stale field list if another admin edits between the read and the batch (D06, estimate note 5).
- [06-category-delete-batch](../../battlegrounds/SPEC-002b-p2-taxonomy-writes/06-category-delete-batch/debate.md): set-based six-statement batch (A) beat per-item statements (B). B breaks the 50-query budget or needs a 409 that D10 forbids, and it races with concurrent attaches.
- [00-store-wiring](../../battlegrounds/SPEC-002b-p2-taxonomy-writes/00-store-wiring/debate.md): inherent methods per entity file, delegated by p1's single trait impl (A) beat splitting the trait (B). Written by the planner without contenders.
- Contenders ran on sonnet/medium; their reports are summarised in the first two records.

## 3. Interface Ledger
> Exact, aligned by the Plan Auditor (2026-11-27) to p1's final design. Paths are under `backend/admin/`. p1 names used here: `WriteCtx`, `AuditSpec`, `Entity`, `Action`, `new_audit_id`, `audit_stmt(&WriteCtx, &AuditSpec, &str)`, `all_fields`, `changed_fields` (`write.rs`); `SqlStmt::new`, `SqlParam::opt_text` (`stmt.rs`); `WriteKind` (`error_map.rs`); `D1MasterData::run_guarded(&self, WriteKind, &str, Vec<SqlStmt>) -> Result<bool, AppError>`; `read::admin_reading_config(&D1MasterData)`; `MemoryMasterData::apply_write`; `MasterState` with `BTreeMap<String, CategoryRow | SituationRow | SuggestionRow | PositionRow>`; `routes::{write_ctx, respond, respond_no_content}`.

| Task | Creates / modifies | Exports (name, signature) | Consumes |
| :--- | :--- | :--- | :--- |
| `01_SHARED_VALIDATION_AND_DIFF` | `src/master_data/validate/taxonomy.rs` (append) | `impl Validate` for `CategoryWrite`, `SituationWrite`, `SuggestionCreate`, `SuggestionRecord`, `PositionWrite` | p1 `model.rs`; `Validate`, `Violation`, `text::{key, short_text, sort_order, SUGGESTION_ID_MAX}` |
| `02_CATEGORIES_CREATE_UPDATE` | `src/adapters/d1_master_data/categories.rs`; `src/adapters/memory_master_data/categories.rs`; `src/master_data/routes/categories.rs`; `tests/spec_002b/taxonomy.rs`, `taxonomy/categories.rs`; `tests/d1_write/taxonomy.rs`, `taxonomy/categories.rs` | `pub fn create_category_stmts(&WriteCtx, &CategoryWrite, audit_id: &str) -> Vec<SqlStmt>`; `pub fn update_category_stmts(&WriteCtx, &CategoryWrite, Vec<String>, &str) -> Vec<SqlStmt>`; D1 free functions `pub async fn create_category(&D1MasterData, &WriteCtx, CategoryWrite)`, `update_category(.., &str, CategoryWrite)` replacing p1's stubs of the same names; memory free functions `pub fn create_category(&MemoryMasterData, &WriteCtx, CategoryWrite)`, `update_category(..)`; `routes::categories::routes() -> Router<AppPorts>` | p1 items above |
| `03_SITUATIONS` | same pattern for `situations` | `create_situation_stmts`, `update_situation_stmts`, `delete_situation_stmts(&WriteCtx, &str, &str)`; free functions `create_situation`, `update_situation`, `delete_situation` in both adapters; `routes::situations::routes()` | task 02 pattern |
| `04_SUGGESTIONS` | same pattern for `suggestions` | `create_suggestion_stmts(&WriteCtx, &SuggestionRecord, &str)`, `update_suggestion_stmts`, `delete_suggestion_stmts`; `create_suggestion(.., SuggestionCreate) -> SuggestionRecord` (UUIDv4 id assigned in the adapter), `update_suggestion`, `delete_suggestion`; `routes::suggestions::routes()` | task 02 pattern; `uuid::Uuid` |
| `05_POSITIONS` | same pattern for `positions` | `create_position_stmts`, `update_position_stmts`, `delete_position_stmts`; free functions in both adapters; `routes::positions::routes()` | task 02 pattern |
| `06_CATEGORY_DELETE_D10` | edits `d1_master_data/categories.rs`, `memory_master_data/categories.rs`, `routes/categories.rs`; appends to both `taxonomy/categories.rs` test files | `pub fn delete_category_stmts(&WriteCtx, &str, &str) -> Vec<SqlStmt>` (6 statements, `DELETE` main at index 4); `delete_category` in both adapters | tasks 02 to 05 |
| `07_CROSS_CUTTING_TESTS` | edits `tests/spec_002b/taxonomy.rs` and `tests/d1_write/taxonomy.rs` (module lines only); creates `taxonomy/cross_cutting.rs` in both test trees | none (tests only) | `MemoryMasterData::{fail_audit, db_down}` |
| `08_DOCUMENTATION` | `docs/knowledges/features/master-data-admin-taxonomy-writes.md` (create); `docs/knowledges/code-standards.md` (append). p2 does not create `docs/architectures/admin-master-data.md` (owned by p5); its architecture text lives in the feature page | none | all tasks |

## 3b. Cross-Plan Assumptions (verified against p1 by the Plan Auditor)
- **A1. Store wiring.** p1's trait impls delegate to free functions named exactly like the trait methods (`create_category(db, ctx, body)` in `d1_master_data/categories.rs`, `create_category(store, ctx, body)` in `memory_master_data/categories.rs`); p1 creates them as stubs, p2 replaces them with the same signatures. No inherent `_d1` / `_mem` methods.
- **A2. D1 engine.** `D1MasterData::run_guarded`, `query_rows`, `run_write(kind, stmts)`; `WriteKind::{Upsert, Delete}`; `audit_stmt`; `applied_probe_stmt` (all p1 task 04 and 05). p2 sends only `Upsert` batches for create and update and `Delete` batches for delete.
- **A3. No new module.** p2 adds no `pub mod` line to `master_data/mod.rs`.
- **A4. Model types** (p1 `model.rs`): `CategoryWrite`, `SituationWrite`, `SuggestionCreate`, `SuggestionRecord`, `PositionWrite`, `AdminReadingConfig` with `pub` fields, `Serialize`.
- **A5. Validation toolkit** (p1 `validate/`): `Validate`, `Violation`, `text::{key, short_text, sort_order, SUGGESTION_ID_MAX}`. `validate/taxonomy.rs` is shared with p3; p2 appends first (module `core_taxonomy_tests`), p3 second.
- **A6. Memory adapter** (p1 task 05): `MemoryMasterData::apply_write(&self, &WriteCtx, FnOnce(&mut MasterState) -> Result<(T, Vec<AuditSpec>), AppError>) -> Result<T, AppError>`; `MasterState.{categories, situations, suggestions, positions}` are `BTreeMap<String, <Row>>` with the shared-crate row types (same fields as the write types); `MemoryMasterData.{fail_audit, db_down}`; `MemoryStore.master_data: Arc<MemoryMasterData>`.
- **A7. Route infrastructure** (p1 task 05 and 06): `MasterJson<T>`, `RequireAdmin(caller)`, `routes::write_ctx(&AppPorts, &AuthenticatedCaller, &RequestId)`, `RequestId`; handlers keep their inline path-key check.
- **A8. Test support** (p1 task 07 and 08): `common::{app() -> TestApp, TestApp::{store, admin_token(), user_token(), inactive_admin_token(), send(Method, &str, Option<&str>, Option<String>) -> (StatusCode, HeaderMap, Value)}, block_on, assert_no_store}`; `support::{seeded_db, run_stmts -> Result<Vec<Vec<Row>>, String>, force_audit_failure, audit_rows, MASTER_TABLES}`. p2's `Harness` in `tests/spec_002b/taxonomy.rs` wraps `TestApp` (async style; memory fault hooks via `h.store.master_data`).
- **A9. Audit** (p1 task 04): `AuditSpec.changed_fields: Vec<String>`, alphabetical for updates (`changed_fields`), all fields alphabetical for creates (`all_fields`).

### Preflight (every executor runs these from `backend/` before its task; a miss is reported, not fixed)
```bash
grep -n "pub async fn run_guarded\|pub async fn query_rows" admin/src/adapters/d1_master_data/mod.rs
grep -n "pub fn audit_stmt\|pub fn all_fields\|pub fn changed_fields\|pub fn new_audit_id" admin/src/master_data/write.rs
grep -n "pub fn apply_write\|pub struct MasterState\|pub fail_audit\|pub db_down" admin/src/adapters/memory_master_data/mod.rs
grep -n "pub async fn create_category\|pub fn create_category" admin/src/adapters/d1_master_data/categories.rs admin/src/adapters/memory_master_data/categories.rs
grep -n "pub fn key\|pub fn short_text\|pub fn sort_order\|SUGGESTION_ID_MAX" admin/src/master_data/validate/text.rs
grep -n "pub fn write_ctx\|pub fn respond" admin/src/master_data/routes/mod.rs
grep -n "pub fn force_audit_failure\|pub fn run_stmts\|pub fn seeded_db\|pub fn audit_rows\|MASTER_TABLES" admin/tests/d1_write/support.rs
grep -n "pub fn block_on\|pub fn app\|pub struct TestApp\|pub fn send" admin/tests/spec_002b/common.rs
```
Each pattern must match at least once (tasks 02 to 07; task 01 needs only the `text.rs` line). If p1 names or signatures differ, stop, report the exact difference as a plan defect, and do not edit p1 files.

## 3c. Proto-Spec Candidates
- **PS-P2-01, DB-level guard against `category = 'love'` situations.** A `CHECK` or trigger on `situations` (new migration plus decision) so a bug in the validator cannot store a love situation that would shadow the derived love situations. Why not now: SPEC-002b says the schema needs no change, and a migration requires a new decision.
- **PS-P2-02, single-row reads on the update paths.** Replace `admin_reading_config()` in the four `update_*_d1` methods with a one-row `SELECT` (about 1 statement instead of up to 6) once p1 exposes a read runner. Why not now: it needs a p1 helper that is not in the Shared Contract; the cost is small with these table sizes.
- **PS-P2-03, hoist the per-entity D1 statement shape.** The four entity files repeat one create, update and delete builder shape. Why not now: each file owns its SQL; a macro or generic helper would hide the static SQL strings that the D1 tests pin.
- **PS-P2-04, limits on record counts.** Nothing bounds the number of categories, situations or suggestions an admin can create. Why not now: out of scope for SPEC-002b; the category delete is already constant size.
- **PS-P2-05, public view check of scenario 22.** Assert the `uncategorized_situations` list after deleting `love` through the client read model on the same local D1 database. Why not now: needs the client assembly code, which `admin` cannot link (D16); SPEC-002a scenario A1 covers it today.

## 3d. Deviations from, and additions to, the Shared Contract (for the Plan Auditor)
1. **Free functions named like the trait methods (A1)**, not inherent `_d1` / `_mem` methods: p1's trait impl delegates to them.
2. **p2 uses p1's `audit_stmt` and `run_guarded`.** The earlier p2 design (`guarded_audit_stmt` with `WHERE EXISTS`, `require_one_row`, `taxonomy_diff.rs`) was removed by the Plan Auditor. Delete batches now run the `DELETE` first (main) and `audit_stmt` second, like every other plan.
3. **Test sub-modules** `tests/{spec_002b,d1_write}/taxonomy/<entity>.rs` are new files inside p2's own `taxonomy.rs` module.
4. **`validate/taxonomy.rs` is shared with p3** (love status impl); p2 appends first with fully written paths and no `use` lines.
5. **Suggestion create audit fields**: `["category","sort_order","text"]` (no `id`, which the server assigns; `all_fields(&record, &["id"])`). Category and position creates include `key`. All lists are alphabetical (p1 rule), not declaration order.
6. **Scenario 14 (situation part, `category: nope`) and 15, 16, 18, 21, 22, 25 (taxonomy form), 26 (per entity)** are named `scenario_<id>_<slug>` (see section 5).
7. **Scenario 22**: p2 asserts the write side (see PS-P2-05).

## 4. Task Manifest
> **Execution Policy**: Each task below MUST be executed by a dedicated, fresh **Executor / Coder** agent. Before execution, each agent must read this `00_OVERVIEW.md` file first and run the Preflight. Strictly 1 agent per 1 task. Every task states that a compile, clippy or rustfmt error is a plan defect to report, never fixed with `#[allow]`.
> Each line ends with the executor tier: `[model/effort]`. Tasks run in order (each builds on the previous ones). Global order (Plan Audit): p1, then p2, then p3, then p4, then p5; p2 runs before p3 because both append to `validate/taxonomy.rs`.
- [x] `01_SHARED_VALIDATION_AND_DIFF.md`: Validation for the five taxonomy write types (file name kept; the diff helpers were dropped, p1's `changed_fields` is used) `[sonnet/medium]`
- [x] `02_CATEGORIES_CREATE_UPDATE.md`: Categories POST and PUT: D1 SQL, memory adapter, routes, shared write helpers, three test files `[sonnet/medium]`
- [x] `03_SITUATIONS.md`: Situations POST, PUT, DELETE (nullable category reference, `love` rejected) `[sonnet/medium]`
- [x] `04_SUGGESTIONS.md`: Suggestions POST (server UUIDv4), PUT, DELETE `[sonnet/medium]`
- [x] `05_POSITIONS.md`: Positions POST, PUT, DELETE `[sonnet/medium]`
- [x] `06_CATEGORY_DELETE_D10.md`: Category DELETE with the set-based D10 batch and one audit row per moved item (scenarios 18, 21, 22) `[sonnet/medium]`
- [x] `07_CROSS_CUTTING_TESTS.md`: Auth matrix, 405/404, 413, 503 atomicity, round trip, statement budget; red by mutation `[sonnet/medium]`
- [x] `08_DOCUMENTATION.md`: Feature doc, architecture note, learned rules `[haiku/low]`

## 5. Scenario coverage (p2 share)
| Scenario | Where asserted |
| :--- | :--- |
| 14 (situation with an unknown category; also suggestions) | `spec_002b taxonomy::situations::scenario_14_situation_with_an_unknown_category_is_400_invalid_reference`, `taxonomy::suggestions::create_with_an_unknown_category_is_400_invalid_reference`; D1 `create_with_a_missing_category_fails_the_foreign_key_and_rolls_back` |
| 15 (situation with category `love` is 400) | `spec_002b taxonomy::situations::scenario_15_situation_with_category_love_is_400_and_changes_nothing` (create and PUT); unit `situation_rules_reject_love_and_accept_uncategorized` |
| 16 (PUT with another key is 400, old key stays) | `taxonomy::categories::scenario_16_put_with_another_category_key_is_400_and_the_old_key_stays` |
| 18 (unknown category PUT or DELETE is 404) | `taxonomy::categories::scenario_18_put_to_an_unknown_category_is_404_and_writes_nothing`, `scenario_18_delete_of_an_unknown_category_is_404_and_writes_nothing` |
| 21 (delete `work`: 7 audit rows, items uncategorized) | D1 `scenario_21_deleting_work_writes_seven_audit_rows_and_uncategorizes_its_items`; host `scenario_21_delete_work_moves_items_to_uncategorized_and_audits_each_moved_item` |
| 22 (delete `love`, create it again) | D1 `scenario_22_deleting_love_moves_love_suggestions_and_keeps_love_statuses_and_texts` (write side, PS-P2-05) |
| 26 (read, PUT back, no changed fields) | `scenario_26_put_back_of_a_read_<entity>_is_unchanged_and_audited_with_no_fields` per entity and the `cross_cutting` round trip |
| 8, 9, 10, 13 for the 12 routes | `cross_cutting` auth matrix and 413 test (p1 owns the named scenario tests) |
| 25 (forced audit failure, 503, nothing changes) | D1 `scenario_25_a_failing_audit_insert_rolls_back_every_taxonomy_write` and per-entity `a_failing_audit_insert_rolls_back_*`; host `scenario_25_a_failed_audit_insert_or_an_outage_is_503_and_changes_nothing_for_every_write` (p3 owns the card form of scenario 25) |
