---
model: haiku
effort: low
reason: "The documentation text is supplied in full; the task copies it into two files and checks the result."
---

# Task 06: Documentation (daily writes)

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/master-data-admin-daily.md`
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent. When complete, hand off to the Verifier.
  3. Copy the text below without changing facts. Tests: none (documentation); the gate is the grep and `git status` check in section 4.

## 1. Action Items
- [ ] Create `docs/knowledges/features/master-data-admin-daily.md` with the content of section 2
- [ ] Append section 3 to the end of `docs/knowledges/code-standards.md` (additions only)
- [ ] Run the checks of section 4

## 2. File: `docs/knowledges/features/master-data-admin-daily.md` (new)
````markdown
# Master data admin: daily entries and daily metadata (SPEC-002b p4)

## Overview
Admins (role `admin` or higher) create, replace and delete daily card entries and replace the daily metadata through the `admin` Worker. Every write is validated, checked against its references inside the database, audited, and bumps the daily `updated` and `version` in the same atomic D1 batch. The public daily GET (SPEC-002a) shows the change after the 10-minute cache (D05).

Code map (all under `backend/admin/`):

| Concern | File |
| :--- | :--- |
| Routes and handlers | `src/master_data/routes/daily.rs` |
| Body validation (SPEC-002 section 4.5) | `src/master_data/validate/daily.rs` |
| Changed-field names, response record, stored form | `src/master_data/daily_diff.rs` |
| D1 SQL, plans and entry-point functions | `src/adapters/d1_master_data/daily.rs` |
| In-memory adapter (host tests) | `src/adapters/memory_master_data/daily.rs` |
| Scenario tests (host) | `tests/spec_002b/daily.rs` |
| Real-D1 tests | `tests/d1_write/daily.rs` (`make test-d1-write`) |

## API
All routes need a bearer token with role `admin` or higher and answer with `Cache-Control: no-store`. Contract: `docs/api/admin/openapi.yaml` v0.3.0.

| Method and path | Body | Success |
| :--- | :--- | :--- |
| `POST /v1/admin/daily-cards` | `DailyCardWrite` | 201, the stored record |
| `PUT /v1/admin/daily-cards/{card_id}` | `DailyCardWrite`, `card_id` equals the path | 200, the stored record |
| `DELETE /v1/admin/daily-cards/{card_id}` | none | 204, empty body |
| `PUT /v1/admin/daily-metadata` | `DailyMetadataWrite` (`schema_version`, `status`, `scope`, `auto_fallback_to_general_or_spread`) | 200, `DailyMetadata` with the new `version` and `updated` |

Errors: 400 `VALIDATION_FAILED` (unknown field, wrong type, missing field, text length, control characters, `sort_order` range, path key differs from body key; `version` and `updated` are not writable), 400 `INVALID_REFERENCE` (unknown card or unknown love-status key, also for a `null` text), 401, 403, 404 `NOT_FOUND` (update or delete of a missing entry), 405 `METHOD_NOT_ALLOWED`, 409 `CONFLICT` (create of an existing entry), 413 `PAYLOAD_TOO_LARGE` (body over 65,536 bytes), 503 `SERVICE_UNAVAILABLE`.

## Behavior
- `love_by_status` keys must be existing love statuses. A `null` text and an omitted key both mean no text. The response and the GET list every current key (`null` where no text) and a computed `missing_fields` in daily order.
- `missing_fields` in a request is accepted and ignored, so a GET body can be PUT back unchanged (scenario 26). Stored `NULL` text rows of an entry disappear after its first admin write; reads treat absence and `NULL` the same.
- Daily `updated` becomes the `Asia/Bangkok` date of the request (UTC+7, no DST). The trailing `-YYYY-MM-DD` of `version` is replaced by that date, or appended when there is none (`daily-v1-draft-2026-10-20` becomes `daily-v1-draft-2026-11-21`, `daily-v1` becomes `daily-v1-2026-11-21`). 2026-11-20 16:59:59 UTC is still the 20th in Bangkok; one second later it is the 21st. The bump also runs for an unchanged PUT.
- Audit rows: `event_type` `master_data.daily_card.<action>` or `master_data.daily_metadata.update`, `target_id` the card id (`1` for metadata). `metadata_json` lists changed field names only, never values: all writable fields on create, none on delete, per-key names such as `content.love_by_status.single`, and `[]` on an unchanged PUT. `version` and `updated` are never listed.

## How a write runs
1. Read batch (`D1MasterData::query_rows`): the stored entry as `row_json` (update only, for the field diff and an early 404), the love-status keys in daily order (create, update), the meta row (metadata). A delete needs no read.
2. A pure plan: static SQL statements with numbered parameters, an audit id from `new_audit_id()` and the response record.
3. One `run_guarded` batch (p1 appends the applied probe). Update: `UPDATE` entry, audit row, anchored delete of the text rows, anchored `INSERT` of the texts, anchored bump. Create has 4 statements, update 5, delete 4, metadata 3. With auth (2), the read batch and the probe the worst case is 10 of the 12 allowed per write (Free plan limit: 50). `applied = false` becomes 404.
4. The love texts are written with `DELETE` then `INSERT ... SELECT ... FROM json_each(?2) WHERE value IS NOT NULL`: two statements for any number of love statuses, and no `NULL` rows.

## Guidelines and invariants
- Integers and booleans are bound through `CAST(?N AS INTEGER)`; the adapter binds numbers as `Real`.
- The entry is changed with `UPDATE`, never replaced, because `daily_love_texts` rows reference it.
- Anchored batch (p1 rules): the main statement changes exactly one row, the audit row follows it (`WHERE changes() = 1`), and the love texts and the daily bump end their `WHERE` with `EXISTS (SELECT 1 FROM audit_events WHERE id = ?N)`. An update or delete that finds no entry, even after a racing delete, writes no audit row and no bump and answers 404.
- Largest real entry is about 9.6 KB. A fully maxed entry can exceed the 64 KiB cap and is rejected with 413 (SPEC-002 section 4.5).

## Linked decisions
D05, D06, D08, D09, D10, D15, D16. Battlegrounds: `docs/battlegrounds/SPEC-002b-p4-daily-writes/`.
````

## 3. Append to `docs/knowledges/code-standards.md` (end of file)
```markdown

## Patterns from SPEC-002b p4 (daily writes)

- A write is read batch, pure plan, one anchored write batch. The plan functions return static SQL statements and the response record and do no I/O, so host tests and the real-D1 tests (`admin/tests/d1_write/`) run the production code (enforced by: review only).
- Integer and boolean parameters of a write statement go through `CAST(?N AS INTEGER)` (enforced by: `admin/tests/d1_write/daily.rs`, `typeof` checks).
- Child text rows are written with `DELETE` plus `INSERT ... SELECT ... FROM json_each(?N) WHERE value IS NOT NULL`, never one statement per key (enforced by: `admin/tests/d1_write/daily.rs`).
- Audit `changed_fields` hold field names only, produced by the pure functions in `admin/src/master_data/daily_diff.rs` for both adapters (enforced by: unit and scenario tests).
- A real-D1 test renders `?N` parameters with a token scan, not string replace (enforced by: review only).

No new lint rule: clippy has no rule for these patterns.
```

## 4. Checks
```bash
test -f docs/knowledges/features/master-data-admin-daily.md
grep -c "Anchored batch" docs/knowledges/features/master-data-admin-daily.md
tail -n 12 docs/knowledges/code-standards.md
git status --short docs/knowledges
```
Expected: `test` prints nothing, the grep prints `1`, the `tail` shows the new section, and `git status` lists only `docs/knowledges/features/master-data-admin-daily.md` (new) and `docs/knowledges/code-standards.md` (modified). `git diff docs/knowledges/code-standards.md` shows additions only. No architecture file changes: p4 adds no library, binding or environment variable (p5 consolidates `docs/architectures/`).
