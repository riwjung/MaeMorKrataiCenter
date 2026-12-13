# Battleground Debate Record

- **Plan**: `SPEC-003c-p5-owner-trace-contract`
- **Task**: `02_READING_ADMIN_SQL`
- **Date**: 2026-12-12
- **Status**: RESOLVED

## 1. The decision point

The owner reading list pages newest first (50 per page, signed keyset cursor) and can be filtered to readings with a stage that ended in `needs_owner` (D54, D55). The estimate left two linked choices open: how the `needs_owner` filter is evaluated, and whether migration `0006` adds an index. Facts that bound the choice:

- `reading_sessions` has `CHECK (expires_at = started_at + 2592000)` and the index `reading_sessions_expiry (expires_at, reading_id)` (migration 0004).
- The stage record JSON is split into 32 KiB parts in `reading_stage_parts`. A `needs_owner` record (three or four cards and `{"state":"needs_owner"}`) is a few hundred bytes, so it is always whole in part 0. A ready record longer than 32 KiB has a truncated, invalid-JSON part 0.
- D58 forbids changing the stored format; the spec forbids new columns.

## 2. Competing options

Three Sonnet contenders (preset `battleground-contender.md`) argued one option each.

### Option A: SQL filter, keyset on the existing index, no migration
- **Security (#1)**: All values bound; the HMAC cursor is verified before any value reaches SQL. A `json_valid` guard keeps one malformed row from failing the owner list. Only matching rows are read into the Worker, so non-matching customer content is never loaded.
- **Technical debt (#2)**: No migration and no duplicate index. Ordering by `expires_at` equals ordering by `started_at` because of the 0004 CHECK. The filter depends on the `$.result.state` shape at part 0, which a test pins.
- **Speed (#3)**: One static statement per variant, one cursor helper.
- **Weakness**: the `EXISTS` probe runs per candidate row, so a sparse filter walks more index entries (bounded by the 30-day window, each probe a primary-key prefix lookup).

### Option B: SQL filter plus migration 0006 `(started_at DESC, reading_id DESC)`
- **Security (#1)**: Same as A. Orders by the column that means "recent", so it does not depend on the 0004 CHECK staying true.
- **Technical debt (#2)**: Adds a redundant B-tree that every reading write maintains, on a shared table. The spec allows 0006 only if the existing index cannot serve the page. Pointed out that SQLite does not promise short-circuit evaluation of `json_valid(x) AND json_extract(x, ...)`; a `CASE WHEN json_valid(x) THEN json_extract(x, ...) END` guard is required in A and B alike.
- **Speed (#3)**: One more file and a migration rollout before code ships.

### Option C: no SQL filter; decode and verify records in Rust
- **Security (#1)**: List and trace view share one typed decoder with digest checks, so they cannot disagree on corrupt rows. Argued that part 0 misses multi-part and expansion-stage cases; both claims are wrong for this format (a `needs_owner` record always fits in part 0, and the probe is not limited to stage 1).
- **Technical debt (#2)**: A scan loop with a step cap returns short pages with a cursor, a new contract shape.
- **Speed (#3)**: Most code. Highest CPU and D1 reads per request under the 10 ms Free-plan budget, because every non-matching record is hashed and decoded.

## 3. Outcome and winning rationale
- **Winner**: Option A, with B's `CASE WHEN json_valid` guard.
- **Justification**: Security ties between A and B and favors A over C (C loads and hashes every non-matching customer record and has a CPU and read amplification path on the Free plan). On technical debt A wins: no migration `0006`, no second index, stored format untouched. The CHECK dependency B raised is real but local: `READING_TTL_SECS` in `admin/src/knowledge/reading_sql.rs` names it, the D1 tests insert rows through the real CHECK, and a retention change would have to edit migration 0004's CHECK anyway. The `needs_owner_record_always_fits_in_part_zero` test in Engine A pins the part-0 invariant.
- **Evidence gathered while planning**: `EXPLAIN QUERY PLAN` of the later-page statement on SQLite 3.53 with migrations 0001 to 0005 applied reports `SEARCH s USING INDEX reading_sessions_expiry (expires_at>? AND (expires_at,reading_id)<(?,?))` and no temporary B-tree for the order. A row whose part 0 is `{"cards":[` is listed with `needs_owner: false` and does not fail the query. Task 05 repeats both checks on local D1.
- **Migration `0006`**: not created.
