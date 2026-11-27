# Battleground Debate Record

- **Plan**: `SPEC-002b-p2-taxonomy-writes`
- **Task**: `06-category-delete-batch` (D10 delete with one audit row per moved item)
- **Date**: 2026-11-26
- **Status**: RESOLVED

## 1. The Conflict / Decision Point
Deleting a category moves its situations and suggestions to `category = NULL`, writes one `update` audit row per moved item and one `delete` row for the category, then deletes the category, atomically, on the Workers Free plan (50 D1 queries per invocation, auth uses 2). The foreign keys have no delete action, so the moves must run before the delete.

## 2. Competing Options

### Option A: Set-based batch, constant 6 statements (advocate: contender on sonnet/medium)
`INSERT ... SELECT` audit rows for situations, the same for suggestions (both `ORDER BY sort_order, key|id`), `UPDATE situations SET category = NULL`, `UPDATE suggestions SET category = NULL`, guarded audit insert for the category, `DELETE FROM categories`. Audit ids come from `randomblob` in SQL.
- **Security (#1)**: Audit rows and moves run in one transaction over the same predicate, so the audited set is exactly the moved set, also when another admin attaches an item concurrently. Parameterised, no string-built SQL.
- **Technical Debt (#2)**: One fixed SQL shape. Cost: the audit JSON is written in SQL, a second copy of the `AuditSpec` format. A golden test compares the SQL output with `AuditSpec::metadata_json()` for every moved row.
- **Speed (#3)**: Six statements whatever the data size; no pre-read, no Rust loop.

### Option B: Read the items, one audit statement and one update per item (advocate: contender on sonnet/medium)
Read situations and suggestions of the category, build one audit insert per item with `AuditSpec`, then updates and the delete in one batch. The advocate proposed a hard cap of 40 items (409 above) and item-specific `WHERE key = ? AND category = ?` updates to narrow the race.
- **Security (#1)**: Item count is unbounded, so the batch grows past the 50-query limit (about 23 items exhaust it) or needs an artificial 409 that the spec forbids ("deleting a category never returns 409", D10). The read happens outside the batch, so an item attached after the read is moved without an audit row unless every update is guarded.
- **Technical Debt (#2)**: Reuses `AuditSpec`, but adds a cap, a loop, and per-item guards.
- **Speed (#3)**: More Rust and more tests.

## 3. Outcome & Winning Rationale
- **Winner**: Option A.
- **Justification**: B breaks the statement budget (note 4) or D10 itself, and leaves a race. A is constant size and race-free. The duplicated JSON format is covered by one golden test per moved entity type, and by the host test that compares both adapters' audit order.
- **Details fixed by this outcome**: audit ids are UUID-shaped strings built from `randomblob` (version nibble 4); moved-item audit rows are ordered by `sort_order` then key (situations) or id (suggestions); situations first, suggestions second, the category's own `delete` row last, and the memory adapter emits the same order. A missing category writes nothing and returns 404 through the `DELETE` statement's `changes = 0`.
