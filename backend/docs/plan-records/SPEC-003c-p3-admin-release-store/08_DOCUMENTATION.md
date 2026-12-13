---
model: sonnet
effort: medium
reason: "Documentation with the required facts listed; short prose, no code changes."
---

# Task 08: Documentation & Architecture Update

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/knowledge-admin-store.md`
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent, after tasks 01 to 07 are green. When complete, hand off to the Verifier.
  3. Edit only the four files named below. Do not touch `HANDOFF.md`, `TODO.md`, route documentation (p4 owns it), `knowledge-store.md` (p1 owns it) or code. Follow the `deslop` skill (`.gb-sdlc/skills/deslop/SKILL.md`): plain statements, no filler.

## 1. Objective
Document the admin Worker's knowledge release store (port, D1 adapter, memory adapter, tests) so that the routes (p4), the owner trace work (p5) and later readers can use it without reading the code.

## 2. Feature Documentation Content

Create `docs/knowledges/features/knowledge-admin-store.md`. Confirm every name against `admin/src/knowledge/` and `admin/src/adapters/` before writing it.

1. **Overview.** `admin/src/knowledge/` holds the port (`store.rs`), value types (`model.rs`), the reading types p5 fills (`reading_model.rs`), small rules (`rules.rs`: audit actor, confirmation provenance, audit row mapping), the SQL port (`sql.rs`) and `SqlKnowledgeStore<P>` (`sql_store/`). Production wiring: `SqlKnowledgeStore::new(D1KnowledgeSql::new(db))` in `worker_env.rs`; host tests: `MemoryKnowledge` in `adapters/memory.rs`. Rules and statements come from `backend-knowledge-store` (link `knowledge-store.md`).
2. **Port.** The `KnowledgeAdminStore` method table (name, inputs, success value, typical `StoreError`s), copied from `store.rs`. `KnowledgeError { Store(StoreError), Infra(AppError) }`: the store never maps a `StoreError` to HTTP; p4 does. `Infra` carries 409 `busy()` after repeated guard rejection, 503 for D1 outages and 500 for bind failures.
3. **Write flow.** Read (one batch: header, evidence, active, first chunk page), plan with p1, run one guarded batch. On `SqlFailure::Rejected` (guard CHECK or a `knowledge_` UNIQUE failure) read and plan again; after `WRITE_ATTEMPTS = 2` return `busy()`. A rule error from the re-plan is the answer. Every committed write inserts exactly one audit row, last in the batch. Its metadata is `{"release_id":"<id>","revision":<n>}`, with `"revision":null` for a delete (a deleted draft has no resulting revision).
4. **D1 binding.** `Param::Text` as string, `Param::Int` as a number (refused above 2^53 - 1), `Param::Blob` as `Uint8Array`, `Param::Null` as null. Limits that matter: 100 bound parameters and 100,000 SQL bytes per statement, 2,000,000 bytes per bound value, one chunk (at most `CHUNK_BYTES`) per statement. Record the spike results from task 02 (Uint8Array stores a BLOB; plain arrays work locally but are undocumented; local D1 does not enforce the value limit).
5. **Reads.** `list`, `view` (readiness from `publication_report`, first publication when `active.generation == 0`), `content` (verified bytes). Known limit: a release over one chunk page read during a concurrent replace can return `Corrupt` (500); the next read succeeds.
6. **Memory adapter.** `MemoryKnowledge` checks every rule through the same planners (statements discarded) and shares `MemoryStore.audit_events`. `fail_next_write` simulates one 503. `EmptyReadings` is the reading stub until p5 replaces it.
7. **Tests.** Host: `cargo test -p backend-admin --lib knowledge` and `memory_knowledge`. Real D1: `make test-d1-knowledge-admin` (39 tests: spike, reads, writes, activation, acceptance, parity). `LocalSql` renders literal SQL into one file per batch; its `races` queue runs SQL before the next guarded batch to test the re-read loop. Each test uses its own fixture name.
8. **Linked decisions.** D53, D54, D55, D56, D58 and the battleground record `docs/battlegrounds/SPEC-003c-p3-admin-release-store/03_SQL_STORE_READS/debate.md`.

## 3. Architecture Update

1. Create `docs/architectures/knowledge-admin-store.md`: a short component view (routes (p4) -> `KnowledgeAdminStore` -> `SqlKnowledgeStore<D1KnowledgeSql>` -> D1; tests -> `SqlKnowledgeStore<LocalSql>` -> local D1; host -> `MemoryKnowledge`), the batch order (guard, changes, guard clear, audit) and the tables touched (`knowledge_releases`, `knowledge_release_chunks`, `knowledge_evidence`, `knowledge_active`, `knowledge_write_guard`, `audit_events`).
2. `docs/architectures/tech-stack.md`: note that `backend-admin` now depends on `backend-engine-a` and `backend-knowledge-store`, and add the `make test-d1-knowledge-admin` target to the test list if the file has one.
3. `docs/knowledges/code-standards.md`: add a section `## Patterns from SPEC-003c p3 (admin release store)` with these rules:
   - Put D1 behind a small batch port (`KnowledgeSql`) and keep orchestration generic, so real-D1 tests run the production code through a host implementation.
   - Bind blobs as `js_sys::Uint8Array`; never bind integers above 2^53 - 1.
   - A guarded batch that fails its guard is re-read and re-planned, a bounded number of times, then returns 409.
   - Host real-D1 harnesses render statements with `to_literal_sql` into one file and run them with `exec_file`; a race hook runs SQL between the read and the guarded batch.
   - Port errors are domain-typed (`KnowledgeError`); HTTP mapping lives in the routes.

## 4. Verification
```bash
cd /Users/sawettachatsuthum/AIVideoLocal/mmk-platform/backend
test -f docs/knowledges/features/knowledge-admin-store.md
test -f docs/architectures/knowledge-admin-store.md
grep -n "SPEC-003c p3" docs/knowledges/code-standards.md
grep -n "test-d1-knowledge-admin" docs/knowledges/features/knowledge-admin-store.md
```
Expected: every command exits 0.
