---
model: sonnet
effort: medium
reason: "Documentation with the required facts listed; short prose, no code changes."
---

# Task 08: Documentation & Architecture Update

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/knowledge-store.md`
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent, after tasks 01 to 07 are green. When complete, hand off to the Verifier.
  3. Edit only the four files below. Do not touch `HANDOFF.md`, `TODO.md`, operator documentation (`local-release-preview.md`, runbooks; plan p5 owns them) or code. Follow the `deslop` skill (`.gb-sdlc/skills/deslop/SKILL.md`): plain statements, no filler.

## 1. Objective
Document the shared release-store crate and the two Engine A additions so that the admin adapter (p3), the routes (p4), the `knowledge-local` re-point (p2) and later readers can use them without reading the code.

## 2. Feature Documentation Content

Create `docs/knowledges/features/knowledge-store.md` with these sections and facts. Read the code in `knowledge-store/src/` and the Engine A changes to confirm each name before writing it.

1. **Overview.** `backend-knowledge-store` (`knowledge-store/`) is a pure crate used by the admin Worker and `knowledge-local`. It plans parameterised statement batches, decodes `row_json` rows and applies the release rules. It does no I/O and has no `worker`, `axum` or `libc` dependency; it builds for host and wasm32.
2. **Statement model.** `Stmt { sql: &'static str, params: Vec<Param> }`, `Param::{Text, Int, Blob, Null}`. Integers appear only inside `CAST(?N AS INTEGER)` (the admin adapter binds integers as reals). `Stmt::to_literal_sql()` renders values as literals for host harnesses (text as `CAST(X'..' AS TEXT)`, blobs as `X'..'`); production code binds parameters. `max_placeholder()` lets tests check that every marker has a parameter.
3. **Reads.** Table of `header_stmt`, `chunks_stmt` (64 parts per page), `evidence_stmt`, `list_stmt`, `active_stmt` and their parsers (`parse_header`, `parse_evidence`, `parse_list`, `parse_active`), the `ChunkReader` loop (copy the snippet from Task 04), `assemble_payload` (download bytes, verified) and `decode_release` (verified snapshot). Corrupt rows, sizes, digests or IDs return `StoreError::Corrupt`; no header row returns `MissingRelease`; no active row returns `Active::NONE` (generation 0).
4. **Writes.** Table with one row per planner: `plan_upload`, `plan_delete`, `plan_transition`, `resolve_selection` + `plan_confirm`, `plan_publish`, `plan_rollback`. For each: inputs the caller reads first, rule checks in order, errors, resulting revision or active pointer, audit event type. Take the rules from tasks 05, 06 and 07.
5. **Batch shape and atomicity.** Guard first, changes, guard clear, audit last. The guard predicate (state, revision, digest as upper-case hex, active pointer for switches) fails the `knowledge_guard_passed` CHECK and the whole batch rolls back with no audit row. Why `evidence_generation` is not in the guard (the state-machine invariant) and that any new evidence write outside `in_review` confirmation must add it back. Link the battleground record `docs/battlegrounds/SPEC-003c-p1-release-store-core/05_GUARD_AUDIT_UPLOAD/debate.md`.
6. **Evidence statements.** One `json_each` upsert per at most 1,000 rows, digests concatenated into one blob and cut with `substr`; replace deletes and reinserts kept rows with their original provenance; source copy carries evidence that matches both the source and the new value.
7. **Failure handling for callers.** Re-read and re-plan after a failed batch; a returned rule error is the answer, otherwise the caller's own I/O error (503 in the admin Worker). `MissingSource` is returned by the caller when the named source has no row.
8. **Audit.** `AuditActor { id, actor_user_id, created_at }`, event types (`knowledge.release.upload`, `.delete`, `.submit`, `.reopen`, `.confirm`, `.publish`, `.rollback`, `knowledge.reading.trace_read`), metadata `{"release_id":..,"revision":..}` or `{"reading_id":..}`, never content. The planners take `Option<&AuditActor>`: `knowledge-local` passes `Some` with its constant local actor (SPEC-003c p2), the admin Worker passes `Some` with the verified staff actor, and the in-memory test adapter passes `None` because it records its own audit list. `EVENT_TRACE_READ` names the owner trace-read event; its guarded insert lives in the admin Worker (p5), not here.
9. **Engine A additions.** `PublicationReport { complete, missing, unconfirmed, issues }` and `publication_report` (counting rules from Task 01; `publication_issues` is now `publication_report(..).issues`). `ConfirmGroup`, `ConfirmSelection`, `UnknownSelection`, `ReleaseSnapshot::fields_of`, with the group table from Task 02.
10. **Errors.** Table of every `StoreError` variant and when it occurs. Note that HTTP status mapping belongs to the admin routes (p4).
11. **Tests.** `cargo test -p backend-knowledge-store` (binaries `stmt`, `read`, `upload`, `review`, `publish`), `cargo test -p backend-engine-a --test readiness_report --test confirm_groups`. Real-D1 coverage of the same statements lives in the admin suite (p3) and `make test-d1-knowledge` (p2).
12. **Linked decisions.** D23, D25, D28, D29, D34, D53, D54, D55, D56, D58.

## 3. Architecture Update

### `docs/architectures/tech-stack.md`

Add this row to the workspace crate table directly after the `backend-engine-a` row:

```markdown
| `backend-knowledge-store` | `knowledge-store/` | host and wasm32 | Pure release-store rules shared by the admin Worker and `knowledge-local`: statement batches, row decoding, write guards and audit rows ([knowledge store](../knowledges/features/knowledge-store.md)). Depends on `backend-engine-a`, Serde, serde_json and sha2. |
```

and append this sentence after the paragraph that starts with "Plan `SPEC-002b-p1-foundation-read` added":

```markdown
Plan `SPEC-003c-p1-release-store-core` added `backend-knowledge-store`. It added no new external library, service or environment variable.
```

### `docs/architectures/engine-a-release-storage.md`

Append this section at the end of the file:

```markdown
## Shared store crate (SPEC-003c)

The release rules above now live in `backend-knowledge-store` ([knowledge store](../knowledges/features/knowledge-store.md)). The admin Worker executes its statement batches through D1 `batch()`, and `knowledge-local` renders the same statements to literals. Guards compare state, revision, payload digest and, for switches, the active pointer; evidence generation is no longer part of a guard because evidence changes only by confirming an `in_review` release. Every admin write appends one audit row as the last statement of its batch.
```

## 4. Code Standards Update

Append these bullets to section 4 "Learned Rules" of `docs/knowledges/code-standards.md`:

```markdown
- 2026-12-12 SPEC-003c-p1-release-store-core: Release-store rules shared by the admin Worker and `knowledge-local` live in the pure crate `knowledge-store/` (no `worker`, `axum` or `libc`). Adapters execute its `Stmt` batches and never write their own release SQL (enforced by: review only).
- 2026-12-12 SPEC-003c-p1-release-store-core: A release write batch is guard, changes, guard clear, audit. The guard is an `INSERT INTO knowledge_write_guard` whose `passed` value is the predicate, so a false predicate aborts the whole batch (enforced by: `knowledge-store/tests/*`, p3 real-D1 tests).
- 2026-12-12 SPEC-003c-p1-release-store-core: Bulk evidence rows use one `json_each` upsert per at most 1,000 rows with all 32-byte digests in one blob parameter cut by `substr`; the JSON and the blob are built from the same slice (enforced by: `knowledge-store/tests/upload.rs`).
- 2026-12-12 SPEC-003c-p1-release-store-core: Digests in SQL predicates compare as `hex(column) = ?` with upper-case text, so guards do not depend on blob binding (enforced by: review only).
```

Add no lint rule: clippy has no rule for these patterns.

## 5. Verification

```bash
test -f docs/knowledges/features/knowledge-store.md
grep -n "backend-knowledge-store" docs/architectures/tech-stack.md
grep -n "Shared store crate (SPEC-003c)" docs/architectures/engine-a-release-storage.md
grep -c "SPEC-003c-p1-release-store-core" docs/knowledges/code-standards.md
```
Expected: the file exists, both greps print a line, and the count is at least 4.
