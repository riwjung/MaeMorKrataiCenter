# Battleground Debate Record

- **Plan**: `SPEC-002b-p4-daily-writes`
- **Task**: `02-love-text-rows` (used by task 02)
- **Date**: 2026-11-27
- **Status**: RESOLVED
- **Contender note**: positions written by the Planner; no subagents were spawned.

## 1. The Conflict / Decision Point
How a daily entry's `love_by_status` map becomes `daily_love_texts` rows within the 50-query limit, with the rule that admin writes never persist `NULL` text rows (estimate note 9).

## 2. Competing Options

### Option A: Delete all rows of the entry, then `INSERT ... SELECT ... FROM json_each(?2) WHERE value IS NOT NULL`
Two statements for any number of love statuses. The map travels as one JSON text parameter.
- **Security (#1)**: Static SQL, one bound parameter. Text values stay data, never SQL. Foreign keys reject unknown love-status keys inside the batch. A text that looks like JSON (`null`, `123`, `{"a":1}`) is a JSON string inside the map, so `json_each` returns it as TEXT. A real-D1 test pins this.
- **Technical Debt (#2)**: Simple, no key list in SQL. Rewrites rows that did not change (at most the number of love statuses, 6 today).
- **Speed (#3)**: Fastest.

### Option B: Upsert present keys (`ON CONFLICT DO UPDATE`), then delete rows whose key is absent or null
- **Security (#1)**: Same safety. Rows keep their rowid.
- **Technical Debt (#2)**: Two more statements, a `NOT IN (SELECT key FROM json_each ...)` clause that must handle nulls correctly, and an easy off-by-one in the delete.
- **Speed (#3)**: Slower, no measurable benefit at this size.

### Option C: One statement per love status
- **Security (#1)**: Same.
- **Technical Debt (#2)**: Violates the 50-query budget (estimate note 4) because the owner can create love statuses without limit.
- **Speed (#3)**: Simple, but rejected on the budget.

## 3. Outcome & Winning Rationale
- **Winner**: Option A (matches the Shared Contract rule "delete the rows, then INSERT ... SELECT ... json_each").
- **Justification**: C breaks the budget. B adds statements and a subtle delete for no benefit. A is constant-size and its only cost, rewriting at most a handful of rows, is irrelevant. The entry itself is changed with `UPDATE`, never by replacing the row, because `daily_love_texts` rows reference it and a replace would fail on the foreign key.
