# Battleground Debate Record

- **Plan**: `SPEC-003c-p3-admin-release-store`
- **Task**: `03_SQL_STORE_READS` (the shape of the admin store, which tasks 03 to 07 follow)
- **Date**: 2026-12-12
- **Status**: RESOLVED

## 1. The Conflict / Decision Point
The admin Worker needs a `KnowledgeAdminStore` over D1 that runs p1's statement planners, and a memory store for host route tests. The question was where the D1 seam sits and how the real-D1 tests reach the production code. `worker::D1Database` exists only on wasm32, and the current admin D1 tests (`admin/tests/d1_write`) drive `npx wrangler d1 execute` from the host and cannot call the Worker adapter.

## 2. Competing Options

### Option A: A batch port trait and one generic store
- **Advocate**: Contender Agent A (Sonnet)
- **Shape**: `trait KnowledgeSql { async fn batch(&self, Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure> }`. `SqlKnowledgeStore<P: KnowledgeSql>` holds all orchestration (read, plan, one guarded batch, re-read on guard rejection). Production uses `D1KnowledgeSql` (binds `Param::Blob` as `Uint8Array`, integers as numbers). The d1 tests use `LocalSql`, which renders `Stmt::to_literal_sql()` into one file and runs it with `exec_file` on local D1. The memory adapter is a separate state machine that calls the same planners for every rule check.
- **Security (#1)**: One orchestration path for production and the real-D1 tests, so the guard, audit-last order and re-read loop that run in production are the ones tested. Parameter binding in production; literal SQL only in the test harness.
- **Technical Debt (#2)**: About 60 lines of port code plus a host `FakeSql`. The only untested piece on real D1 is the JS bind conversion, which the planning spike covered.
- **Speed (#3)**: Each write is one read batch and one write batch. Tests reuse the existing `d1-local` crate.

### Option B: An embedded SQLite memory adapter
- **Advocate**: considered by the planner, no contender run
- **Shape**: Run the migrations and the planners' SQL in `rusqlite` for the memory adapter.
- **Security (#1)**: Same SQL in host tests, but not D1's engine or limits.
- **Technical Debt (#2)**: `rusqlite` is not in the offline crate cache and needs a C toolchain in the admin build; disk had about 3 GB free.
- **Speed (#3)**: Fast tests, but the dependency cost was blocking.

### Option C: Direct adapter functions in the master-data style
- **Advocate**: Contender Agent C (Sonnet)
- **Shape**: Free functions in `adapters/knowledge_d1.rs` per operation, as in `master_data` writes, with real-D1 tests that re-create the same batches through the CLI.
- **Security (#1)**: The tests would check copies of the batches, not the production orchestration; a drift in the re-read loop or batch order would go unseen.
- **Technical Debt (#2)**: Two orchestration copies (adapter and test harness) to keep in step.
- **Speed (#3)**: Slightly less code at first.

## 3. Outcome & Winning Rationale
- **Winner**: Option A
- **Justification**: Security first: the real-D1 suite runs the production orchestration (Option C tests a copy). Technical debt: one orchestration, no native dependency (Option B). Speed is equal. The memory adapter keeps parity through shared planners plus a step-by-step parity test on local D1 (task 07).
