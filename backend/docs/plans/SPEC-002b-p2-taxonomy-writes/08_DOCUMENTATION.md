---
model: haiku
effort: low
reason: "Mechanical task: the complete document text is supplied below and is copied into three files."
---

# Task 08: Documentation & Architecture Update

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/master-data-admin-taxonomy-writes.md`
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent. When complete, hand off to the Verifier.
  3. Copy the text below exactly. This task has no code and no tests; its gate is the checks in section 5.

## 1. Action Items
- [ ] Create `docs/knowledges/features/master-data-admin-taxonomy-writes.md` (section 2)
- [ ] Append the learned rules to `docs/knowledges/code-standards.md` (section 4)
- [ ] Run the checks of section 5

## 2. File: `docs/knowledges/features/master-data-admin-taxonomy-writes.md` (create, full content)
````markdown
# Master data admin writes: categories, situations, suggestions, positions

SPEC-002b plan p2. Admin write endpoints for the four taxonomy entities of the reading flow. Admins
(role `admin` or higher) create, replace and delete records; every write is validated, checked
against its references inside the database, audited and answered with `Cache-Control: no-store`.

## Endpoints

| Operation | Method and path | Success | Body |
| :--- | :--- | :--- | :--- |
| Create category | `POST /v1/admin/categories` | 201 | `CategoryWrite` |
| Replace category | `PUT /v1/admin/categories/{key}` | 200 | `CategoryWrite`, `key` equals the path key |
| Delete category | `DELETE /v1/admin/categories/{key}` | 204 | none |
| Create situation | `POST /v1/admin/situations` | 201 | `SituationWrite` |
| Replace situation | `PUT /v1/admin/situations/{key}` | 200 | `SituationWrite` |
| Delete situation | `DELETE /v1/admin/situations/{key}` | 204 | none |
| Create suggestion | `POST /v1/admin/suggestions` | 201 | `SuggestionCreate` (no `id`; the server assigns a UUIDv4) |
| Replace suggestion | `PUT /v1/admin/suggestions/{id}` | 200 | `SuggestionRecord`, `id` equals the path id |
| Delete suggestion | `DELETE /v1/admin/suggestions/{id}` | 204 | none |
| Create position | `POST /v1/admin/positions` | 201 | `PositionWrite` |
| Replace position | `PUT /v1/admin/positions/{key}` | 200 | `PositionWrite` |
| Delete position | `DELETE /v1/admin/positions/{key}` | 204 | none |

The contract is `docs/api/admin/openapi.yaml` v0.3.0. Records are read with
`GET /v1/admin/reading-config` (plan p1) in the same shapes, so a read record can be sent back in a
PUT unchanged.

## Rules

- Validation (400 `VALIDATION_FAILED`): unknown field, wrong type, missing field, text length (short text 1 to 200
  code points), no visible character, control characters other than newline, `sort_order` outside
  0 to 10,000, key pattern `^[a-z][a-z0-9_]{0,39}$`. A situation with `category: love` is rejected
  (love situations come from love statuses). A suggestion may use category `love` or `null`.
- A PUT whose body key or id differs from the path is 400 `VALIDATION_FAILED`. Keys are immutable.
- A create with an existing key is 409 `CONFLICT`. An update or delete of a missing key is 404 `NOT_FOUND`.
- A situation or suggestion that names a category that does not exist is 400 `INVALID_REFERENCE`.
- Positions and suggestions have no dependents, so their deletes are never 409.
- Deleting a category (D10) never returns 409. The same batch sets `category = NULL` on its
  situations and suggestions and writes one `update` audit row per moved item (changed field
  `category`), then the category's `delete` row. Moved items appear in the public
  `uncategorized_situations` and `uncategorized_suggestions` lists. Deleting `love` moves only love
  suggestions; love situations are derived from love statuses, which keep their texts.
- D1 down or a failed statement in the batch is 503 `SERVICE_UNAVAILABLE`; nothing persists, including
  the audit row.
- Concurrent edits are last-write-wins (D06).

## Audit rows

Every write inserts one row into `audit_events`: `event_type` `master_data.<entity>.<action>`
(`category`, `situation`, `suggestion`, `position`; `create`, `update`, `delete`), `target_id` the key
or id, `metadata_json` `{"entity":"..","key":"..","action":"..","changed_fields":[..]}` with field
names only, in alphabetical order. Create lists every writable field (a suggestion create lists
`category`, `sort_order`, `text`; the server-assigned `id` is left out), update lists the fields that differ from the stored record (empty
for an unchanged PUT, still audited), delete lists none.

## How a write runs

- One anchored D1 batch per request (p1's engine). Create, update and delete: the data statement first, then
  `audit_stmt` (`WHERE changes() = 1`), then the applied probe that `run_guarded` appends.
- A missing key changes no row, so no audit row is written; the probe reports `applied: 0` and the adapter
  answers 404.
- An update first reads the stored record through the admin read model and computes `changed_fields`
  in Rust with p1's `write::changed_fields` (alphabetical order), shared by the D1 and the memory adapter. A
  record edited between that read and the batch can make the field list slightly stale (D06).
- The category delete is constant size: six statements, with `INSERT ... SELECT` audit rows for the moved
  items (ids are UUID-shaped strings built from `randomblob`; the metadata equals `AuditSpec::metadata_json()`).
- Statement budget (Workers Free, 50 queries): auth 2, update read at most 5, writes 2, probe 1, category
  delete 6 plus the probe. The largest request uses 10.

## Where the code is

| What | Path |
| :--- | :--- |
| Validation | `admin/src/master_data/validate/taxonomy.rs` |
| Field lists and diffs | `admin/src/master_data/write.rs` (p1: `all_fields`, `changed_fields`) |
| D1 SQL and functions | `admin/src/adapters/d1_master_data/{categories,situations,suggestions,positions}.rs` |
| Memory adapter | `admin/src/adapters/memory_master_data/{categories,situations,suggestions,positions}.rs` |
| Routes | `admin/src/master_data/routes/{categories,situations,suggestions,positions}.rs` |

## Tests

- `cargo test -p backend-admin --lib taxonomy` and the `categories`, `situations`, `suggestions`,
  `positions` unit tests (validation, diffs, statement shapes).
- `cargo test -p backend-admin --test spec_002b taxonomy::` runs the scenarios on the memory adapter through the router
  (scenarios 14 (situation), 15, 16, 18, 21, 25 and 26 (taxonomy slice), plus auth, 405/404, 413 and 503 matrices).
- `make test-d1-write` runs every statement on real local D1 (scenarios 21 and 22 on the seed,
  rollback on a forced audit failure, missing keys write nothing).
- Scenario 22 is covered on the write side here (love suggestions become uncategorized, love statuses and
  their texts are unchanged, `love` can be created again). The public read side (love situations listed as
  uncategorized) is covered by SPEC-002a scenario A1.

## Linked decisions

D06 (last write wins), D09 (integrity rules), D10 (category delete), D15 (contract v0.3.0, 405/404 rule),
D16 (shared crate, CORS methods).
````

## 3. Architecture
The architecture page `docs/architectures/admin-master-data.md` belongs to p5. p2 creates no file with that name; the write path of the taxonomy entities is described in the feature page above.

## 4. File: `docs/knowledges/code-standards.md` (append these lines at the end of section "4. Learned Rules", directly after the last bullet of that list and before the heading "Patterns from SPEC-002a")
```markdown
- 2026-11-27 SPEC-002b-p2-taxonomy-writes: A missing key changes no row, so p1's anchored audit insert (`WHERE changes() = 1`) writes no audit row; 404 comes from the applied probe (enforced by: `admin/tests/d1_write/taxonomy/`).
- 2026-11-27 SPEC-002b-p2-taxonomy-writes: Audit metadata built in SQL (`json_object`) must stay byte-identical to `AuditSpec::metadata_json()`; a D1 test compares both for every SQL-built row (enforced by: `scenario_21_deleting_work_writes_seven_audit_rows_and_uncategorizes_its_items`).
- 2026-11-27 SPEC-002b-p2-taxonomy-writes: Entity plans reuse p1's `all_fields` and `changed_fields` for audit field lists and add no private diff module (enforced by: review only).
- 2026-11-27 SPEC-002b-p2-taxonomy-writes: Per-topic test modules live in `tests/<binary>/<topic>/<entity>.rs` under the topic file, so plans that run in parallel never edit the same test file (enforced by: review only).
```

## 5. Checks
```bash
test -s docs/knowledges/features/master-data-admin-taxonomy-writes.md
grep -c "SPEC-002b-p2-taxonomy-writes" docs/knowledges/code-standards.md
grep -n "—" docs/knowledges/features/master-data-admin-taxonomy-writes.md || true
```
Expected: the first two commands print nothing and exit 0; the `grep -c` prints `4` (or a higher number if later plans added their own lines with the same plan name, which they do not); the last command prints nothing (no em dashes).
