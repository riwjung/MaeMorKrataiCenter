---
model: sonnet
effort: medium
reason: "Documentation from fixed facts listed below; no code."
---

# Task 04: Documentation and architecture update

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/knowledge-local-shared-store.md` (new)
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent, after tasks 01 to 03 are green. When complete, hand off to Verifier.
  3. Apply the deslop rules in `.gb-sdlc/skills/deslop/SKILL.md`: sentence-case headings, no em dashes, no filler.
  4. Do not edit `docs/knowledges/features/local-release-preview.md` (p5 owns its update), `HANDOFF.md` or `TODO.md`. Do not edit any file outside the three listed in section 2.

## 1. Objective

Record how `knowledge-local` now runs on `backend-knowledge-store`, what stayed the same for operators, and the local audit trail.

## 2. Files

### 2.1 Create `docs/knowledges/features/knowledge-local-shared-store.md`

Write these sections, with the facts given. Keep it under about 120 lines.

1. `# knowledge-local on the shared release store`. One paragraph: since SPEC-003c (plan p2) the local CLI plans every release read and write with `backend-knowledge-store`, the crate the admin Worker uses, so the guard, evidence carry, readiness and publication rules have one implementation. `knowledge-local` stays a local development and preview tool against local D1 only (D55); staging and production changes use the admin API (link `../../specs/SPEC-003c-knowledge-admin-api.md`).
2. `## What did not change`. CLI verbs, flags and every stdout and stderr message (pinned by `tools/knowledge-local/tests/d1/cli.rs` and `preview.rs`); the public Rust API (`Store`, `StoreError` variants, `Publication`, `Confirmation`, `ImportOutcome`, `MAX_INPUT_BYTES` of 16 MiB); `make test-d1-knowledge`; the private state directory and Wrangler pinning rules in `src/d1.rs`.
3. `## How a command runs`. Numbered steps: (1) local pre-checks in the same order as before (input size and parse, release ID, revision and state, confirmation provenance, active pointer); (2) the shared planner returns one batch of bound statements, guard first and audit insert last; (3) `d1::script` renders each statement with `Stmt::to_literal_sql()` and joins them into one Wrangler script; (4) Wrangler runs the script atomically, so a failed guard or statement commits nothing; (5) after a failed batch the CLI re-reads and reports `StaleActive`, `StaleRevision` or `WrongState`, else `Database`. Reads use the shared header, chunk-page, evidence and active statements; each Wrangler row's `row_json` column goes to the shared `parse_*` decoders and `ChunkReader`; `decode_release` checks size, digest, parse and ID. Chunks after the first page are read in further scripts; a concurrent change between pages fails the digest check and reports `Corrupt`.
4. `## Prepared publication`. `prepare_publication` runs the readiness check (inside `plan_publish`) and keeps the planned batch; `commit` first re-reads the active pointer and the release header and reports `StaleActive`, `StaleRevision`, `WrongState` or `StaleEvidence` in that order, then runs the batch. `StaleEvidence` is a CLI-only check because the shared guards do not compare the evidence generation (p1 Battleground); the admin Worker needs none, since a later confirmation only adds evidence. A change that lands between the re-read and the batch still fails the batch guard (state, revision, digest, pointer).
5. `## Local audit trail`. `Db::migrate` applies `migrations/0001_init_auth.sql` and then `0003_reading_knowledge.sql` in one script (both idempotent), so local D1 also has the empty `users`, `sessions` and `jwks_keys` tables. Each successful write appends one `audit_events` row, built by the shared planner from the `AuditActor` the CLI passes (actor `knowledge-local`, id `knowledge-local-<pid>-<unix nanos>-<counter>`), `created_at` in seconds and `metadata_json` `{"release_id":..,"revision":..}`. Event types: `knowledge.release.upload` (import, edit, copy), `.submit`, `.reopen`, `.confirm`, `.publish`, `.rollback`. A rejected or failed write appends none. Local rows are not authoritative, are never synced, and do not identify a person.
6. `## Error mapping`. A table from the shared `StoreError` to the CLI `StoreError`: `MissingRelease` and `MissingSource` to `MissingRelease`; `NotReady(report)` to `NotReady(report.issues)`; `NeverPublished` to `Database` (not reached, the CLI checks the target state first); every other variant to the variant of the same name. `UnsafePath`, `MissingTool`, `Database` and `StaleEvidence` exist only in the CLI.
7. `## Tests`. `cargo test -p knowledge-local` (host); `make test-d1-knowledge` (local D1, needs `npm ci` in `backend/admin`), which runs `tests/d1` and the ignored in-crate tests: bridge decoding across chunk pages, one audit row per write, no audit row and no guard row after a failed batch.
8. `## Linked decisions`. D52, D55, D58 and the battleground record `../../battlegrounds/SPEC-003c-p2-knowledge-local-repoint/01_BRIDGE_AND_STORAGE/debate.md`.

### 2.2 Append to `docs/architectures/engine-a-release-storage.md`

Append at the end of the file (do not change existing text):

```markdown

## Local CLI on the shared store (SPEC-003c p2)

`tools/knowledge-local` no longer builds release SQL. It calls the `backend-knowledge-store` planners and decoders and renders each batch to literal SQL for one atomic Wrangler script. Local D1 now also applies `0001_init_auth.sql`, so every local write leaves one `audit_events` row with actor `knowledge-local`. See [knowledge-local on the shared release store](../knowledges/features/knowledge-local-shared-store.md).
```

### 2.3 Append to `docs/knowledges/code-standards.md`

Append at the end of the file:

```markdown

## Patterns from SPEC-003c p2 (knowledge-local re-point)

- Host tools that write release data call the `backend-knowledge-store` planners. Do not write release SQL by hand in a tool; render the shared batch with `Stmt::to_literal_sql()` and run it as one script.
- Keep caller-specific pre-checks (provenance from the caller, local paths) in the tool, before planning, and keep their order stable. Diagnose a failed batch by re-reading the header, not by parsing database errors.
- Local stores that run shared write batches apply `0001_init_auth.sql` so the audit insert succeeds. Do not filter statements out of a shared batch.

The `knowledge-local` CLI parity, audit and bridge tests enforce these patterns. No new lint rule: clippy has no rule for them.
```

## 3. Verification

```bash
cd backend
test -f docs/knowledges/features/knowledge-local-shared-store.md
grep -n "local D1 only" docs/knowledges/features/knowledge-local-shared-store.md
grep -n "Local CLI on the shared store" docs/architectures/engine-a-release-storage.md
grep -n "SPEC-003c p2" docs/knowledges/code-standards.md
grep -n "—" docs/knowledges/features/knowledge-local-shared-store.md || echo "no em dash"
git diff --stat -- docs/knowledges/features/local-release-preview.md HANDOFF.md TODO.md
```

Expected: the first four commands find their lines and the fifth prints `no em dash`. `HANDOFF.md` and `TODO.md` already carry unrelated uncommitted changes: take the same `git diff --stat` at the start of the task and confirm the last command prints the identical result.
