# Battleground Debate Record

- **Plan**: `SPEC-003c-p2-knowledge-local-repoint`
- **Task**: `03_REPOINT_STORE` (execution deviation, resolved by corrective task `03b_EVIDENCE_STATEMENT_SIZE`)
- **Date**: 2026-12-13
- **Status**: RESOLVED
- **Format**: short task-level battleground, judged by the resolution Planner. No contender subagents were spawned, because one option clearly wins on all three criteria below.

## 1. The decision point

Local D1 rejects task 03's rendered `confirm` batch with `statement too long: SQLITE_TOOBIG`. p1's `evidence_inserts` groups 1,000 evidence rows per `json_each` upsert. Rendered with `Stmt::to_literal_sql()` (values written into the SQL text as hex), each upsert is about 360 KB. D1, and the workerd SQLite under local Wrangler, limits a statement to 100,000 bytes of SQL text. The Worker path binds the values, so its SQL text is short and unaffected.

## 2. Competing options

### Option A: size-aware grouping in the shared `evidence_inserts`
- **Security (#1)**: One batch shape for Worker and CLI. Rows keep their order and stay inside the one guarded batch, so atomicity and the audit-row position do not change.
- **Technical Debt (#2)**: The limit is a named constant (`MAX_STATEMENT_BYTES`) and a test checks it for the widest legal labels. The rendered size is computed exactly from the hex rendering, with no worst-case guess about record keys. About 40 lines in one function.
- **Speed (#3)**: One corrective task; no change to `knowledge-local` or to any planner signature.

### Option B: lower `EVIDENCE_ROWS_PER_STMT` to a fixed worst-case count (about 40)
- **Security (#1)**: Same as A.
- **Technical Debt (#2)**: Correct only if the worst-case row width holds. That depends on record-key length (several stable keys of up to 64 bytes), field names and JSON escaping of 128-byte labels, so the proof is fragile. Typical confirmations would need about 70 statements instead of about 11.
- **Speed (#3)**: Smallest diff, but the worst-case analysis has to be written and kept true.

### Option C: `knowledge-local` re-splits oversized evidence statements before rendering
- **Security (#1)**: The CLI would run a batch that differs from the Worker's.
- **Technical Debt (#2)**: The CLI would have to parse `EVIDENCE_INSERT_SQL` parameters and rebuild statements, which breaks the p2 rule that tools do not build release SQL and couples the CLI to p1 internals.
- **Speed (#3)**: Local only, but rejected on #1 and #2.

## 3. Outcome and winning rationale
- **Winner**: Option A.
- **Why**: It fixes the defect where it is (p1's statement builder), keeps one batch shape for both executors, and bounds every evidence statement exactly rather than by an estimate. The Worker gets more, smaller statements in the same `db.batch()`, which still counts as one D1 query.
- **Verified**: the resolution agent applied Option A temporarily: the new size test failed on the old code (red), `backend-knowledge-store` tests and clippy passed with it, and all 7 ignored `knowledge-local` lib tests passed against local D1. The temporary change was removed; task `03b_EVIDENCE_STATEMENT_SIZE.md` applies it.
