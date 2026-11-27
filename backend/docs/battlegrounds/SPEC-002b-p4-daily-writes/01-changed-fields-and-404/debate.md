# Battleground Debate Record

- **Plan**: `SPEC-002b-p4-daily-writes`
- **Task**: `01-changed-fields-and-404` (estimate notes 3 and 5, applied to daily entries and daily metadata; used by tasks 01, 02, 03)
- **Date**: 2026-11-27
- **Status**: RESOLVED
- **Contender note**: the three positions below were written by the Planner. No subagents were spawned, to keep the session inside the token budget.

## 1. The Conflict / Decision Point
A daily update must (a) list the changed field names in its audit row, (b) answer `404` when the entry does not exist, (c) leave `daily_meta.version` and `updated` alone when it answers `404`, and (d) stay one atomic batch. A D1 batch cannot feed one statement's result into the next, so something has to read the stored row, or SQL has to compute the diff.

## 2. Competing Options

### Option A: Pre-read in Rust, one shared diff, batch afterwards
One `SELECT` batch (stored entry as `row_json`, love-status keys), diff in a pure Rust function used by both adapters, then one write batch (`UPDATE`, delete texts, insert texts from `json_each`, audit, bump). `404` comes from the pre-read. The `meta.changes` of the `UPDATE` catches a delete that raced in between.
- **Security (#1)**: All SQL is static and parameterised. The diff is typed Rust that host tests cover. Race window: the entry vanishes between read and batch. The response is then `404`, but the audit row and a date-only bump persist. No data is exposed or lost, and D06 accepts last-write-wins with an audit trail.
- **Technical Debt (#2)**: One diff implementation shared by D1 and memory adapters. Uses only the Shared Contract builders (`audit_stmt`, `daily_bump_stmt`). Needs one extra primitive from p1, `D1MasterData::query_rows` (a read batch with bound parameters).
- **Speed (#3)**: Fastest to write and test. Costs 1 to 2 extra D1 statements (budget: 7 to 9 with auth, limit 12).

### Option B: Diff computed in SQL (`INSERT ... SELECT json_array(...)` before the `UPDATE`)
The audit row is an `INSERT ... SELECT ... FROM daily_cards WHERE card_id = ?1`, so it exists only when the entry exists, and changed fields come from `CASE` expressions over about 25 columns plus a symmetric diff of the love-text rows.
- **Security (#1)**: Race-free for the audit row. Verbose SQL raises the chance of a wrong comparison, for example integers bound as `Real` (note 8).
- **Technical Debt (#2)**: The weakest. The memory adapter needs a second diff implementation, ordering relies on `json_group_array` over an ordered subquery, and `audit_stmt` from p1 is bypassed. The bump still runs unconditionally, so `404` would still bump the version unless a gated copy of p1's bump SQL is written, which duplicates the version expression.
- **Speed (#3)**: Slowest. No extra read, but the SQL needs a long real-D1 test matrix.

### Option C: Option A plus a failing guard statement that aborts the batch when the entry is gone
For example `UPDATE daily_meta SET id = CASE WHEN EXISTS (...) THEN 1 ELSE 2 END WHERE id = 1`, which breaks `CHECK (id = 1)` and rolls the batch back.
- **Security (#1)**: Closes the race window completely.
- **Technical Debt (#2)**: Abuses a CHECK constraint as an assertion. p1's `classify_d1_error` does not know the error text, so it becomes a 503 unless p1 adds a class. Cross-plan change for a race that D06 already accepts.
- **Speed (#3)**: Medium, and needs p1 changes.

## 3. Outcome & Winning Rationale
- **Winner**: Option A.
- **Justification**: Security is equal for the exposed surface: A's only gap is a harmless audit row and date bump in a race between two of about three admins, which D06 accepts and the audit trail explains. B and C buy a race fix with SQL that is hard to verify (B) or a cross-plan error class (C). A keeps one diff in Rust, uses p1's builders unchanged, and the real-D1 tests check every statement. The race is recorded as proto-spec candidate P4-PS-1.

## 4. Addendum (2026-11-27): superseded in part by p1's anchored batch
While this plan was being written, p1 recorded its own battleground (`docs/battlegrounds/SPEC-002b-p1-foundation-read/04_WRITE_ENGINE_error-mapping/debate.md`). It chose an anchored batch: the main statement changes exactly one row, the audit statement follows it with `WHERE changes() = 1`, later statements end their `WHERE` with `EXISTS (SELECT 1 FROM audit_events WHERE id = ?N)`, and `D1MasterData::run_guarded` reports whether the audit row exists. That closes the race that Option A accepted here (a delete between read and batch no longer leaves an audit row or a bump) and makes Option C unnecessary.
- **What stays from this debate**: the pre-read in Rust for `changed_fields` (p1's own audit-changed-fields battleground also chose a pre-read) and the pure diff shared by both adapters.
- **What changes**: 404 on update and delete comes from `run_guarded` returning `false` (the pre-read only answers early on update). Delete needs no read. Proto-spec P4-PS-1 is dropped.
- **Open for the Plan Auditor**: p1 offers a generic `changed_fields<T: Serialize>` (alphabetical order of the serialized keys). This plan keeps its own declaration-order functions in `daily_diff.rs`, because the Shared Contract names declaration order. Swapping to p1's helper changes the expected order in the task 01 tests and is the only edit needed.
