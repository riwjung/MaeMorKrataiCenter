# knowledge-local on the shared release store

Since SPEC-003c (plan p2) the local CLI plans every release read and write with `backend-knowledge-store`, the crate the admin Worker uses, so the guard, evidence carry, readiness and publication rules have one implementation. `knowledge-local` stays a local development and preview tool against local D1 only (D55); staging and production changes use the admin API ([SPEC-003c](../../specs/SPEC-003c-knowledge-admin-api.md)).

## What did not change

- CLI verbs, flags and every stdout and stderr message, pinned by `tools/knowledge-local/tests/d1/cli.rs` and `preview.rs`.
- The public Rust API: `Store`, the `StoreError` variants, `Publication`, `Confirmation`, `ImportOutcome` and `MAX_INPUT_BYTES` (16 MiB).
- `make test-d1-knowledge`.
- The private state directory and the Wrangler pinning rules in `src/d1.rs`.

## How a command runs

1. Local pre-checks run in the same order as before: input size and parse, release ID, revision and state, confirmation provenance, active pointer.
2. The shared planner returns one batch of bound statements, guard first and audit insert last. Evidence upserts are split so each statement stays within D1's 100,000-byte statement limit when rendered to a literal (`MAX_STATEMENT_BYTES` in `knowledge-store/src/write.rs`); local D1 rejects a longer statement with `SQLITE_TOOBIG`.
3. `d1::script` renders each statement with `Stmt::to_literal_sql()` and joins them into one Wrangler script.
4. Wrangler runs the script atomically, so a failed guard or statement commits nothing.
5. After a failed batch the CLI re-reads and reports `StaleActive`, `StaleRevision` or `WrongState`, else `Database`.

Reads use the shared header, chunk-page, evidence and active statements. Each Wrangler row's `row_json` column goes to the shared `parse_*` decoders and `ChunkReader`, and `decode_release` checks size, digest, parse and ID. Chunks after the first page are read in further scripts; a concurrent change between pages fails the digest check and reports `Corrupt`.

## Prepared publication

`prepare_publication` runs the readiness check (inside `plan_publish`) and keeps the planned batch. `commit` first re-reads the active pointer and the release header and reports `StaleActive`, `StaleRevision`, `WrongState` or `StaleEvidence` in that order, then runs the batch.

`StaleEvidence` is a CLI-only check because the shared guards do not compare the evidence generation (p1 battleground). The admin Worker needs none, since a later confirmation only adds evidence. A change that lands between the re-read and the batch still fails the batch guard (state, revision, digest, pointer).

## Local audit trail

`Db::migrate` applies `migrations/0001_init_auth.sql` and then `0003_reading_knowledge.sql` in one script (both idempotent), so local D1 also has the empty `users`, `sessions` and `jwks_keys` tables.

Each successful write appends one `audit_events` row. The shared planner builds it from the `AuditActor` the CLI passes: actor `knowledge-local`, id `knowledge-local-<pid>-<unix nanos>-<counter>`, `created_at` in seconds and `metadata_json` `{"release_id":..,"revision":..}`.

Event types: `knowledge.release.upload` (import, edit, copy), `.submit`, `.reopen`, `.confirm`, `.publish`, `.rollback`. A rejected or failed write appends none. Local rows are not authoritative, are never synced, and do not identify a person.

## Error mapping

| Shared `StoreError` | CLI `StoreError` |
| :--- | :--- |
| `MissingRelease`, `MissingSource` | `MissingRelease` |
| `NotReady(report)` | `NotReady(report.issues)` |
| `NeverPublished` | `Database` (not reached, the CLI checks the target state first) |
| `StaleActive { active, .. }` | `StaleActive(active)` |
| every other variant | the variant of the same name |

`UnsafePath`, `MissingTool`, `Database` and `StaleEvidence` exist only in the CLI.

## Tests

- `cargo test -p knowledge-local` runs the host tests.
- `make test-d1-knowledge` runs against local D1 (needs `npm ci` in `backend/admin`). It covers `tests/d1` and the ignored in-crate tests: bridge decoding across chunk pages, one audit row per write, and no audit row and no guard row after a failed batch.

## Linked decisions

D52, D55, D58 and the battleground record [01_BRIDGE_AND_STORAGE](../../battlegrounds/SPEC-003c-p2-knowledge-local-repoint/01_BRIDGE_AND_STORAGE/debate.md).
