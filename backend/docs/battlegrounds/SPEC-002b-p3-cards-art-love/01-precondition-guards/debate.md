# Battleground Debate Record

- **Plan**: `SPEC-002b-p3-cards-art-love`
- **Task**: `01-precondition-guards` (applies to tasks 01 to 04: how card, card-art and love-status writes enforce 404 / 409 / 400 and compute audit `changed_fields`)
- **Date**: 2026-11-26
- **Status**: RESOLVED
- **Contenders**: three agents on `sonnet` / `medium`, one per option, from one shared brief (estimate notes 3 and 5).

## 1. The Conflict / Decision Point
p3 has rules that no single foreign key enforces:
- A card's `art` must not change while it has an art entry (409). A concurrent art-entry create must not leave `card_art.art` different from `cards.art`.
- An art entry's `art` must equal its card's `art` (400 `VALIDATION_FAILED`).
- A `meanings` / `details` key must be a love status even when its value is `null` (400 `INVALID_REFERENCE`). A `null` value writes no child row, so the foreign key never sees it.
- Update and delete of a missing record must be 404 and must not leave an audit row or a daily bump.
- The audit row lists changed fields against the stored row, with map fields per key.

Every write is one atomic D1 batch. The question is how the batch refuses a write and how the adapter picks the status code.

## 2. Competing Options

### Option A: Read facts, guarded batch, diagnose on failure
Updates read the stored row, the art entry and the love-status keys in one read batch. A pure check function decides 404 / 409 / 400 and Rust computes `changed_fields`. Every write batch starts with static guard statements that raise an SQLite error only when a precondition fails, for example `SELECT json('guard:card_target' || substr(g.present, 1, 0)) FROM (SELECT count(*) AS present FROM cards WHERE id = ?1) g WHERE g.present = 0`. PK and FK constraints cover duplicates, references and referenced deletes. On any batch error the adapter re-reads the same facts and runs the same check. If the facts explain nothing, it returns the runner's error (503). Error text is never parsed.
- **Security (#1)**: The guards run inside the batch transaction, so the art-lock race, the art-consistency race and the null-key case are closed. A missing record never gets an audit row or a daily bump. The status code never depends on D1 message wording.
- **Technical Debt (#2)**: The audit and bump builders of p1 stay plain. One pure check per entity serves both the pre-check and the diagnosis, so they cannot drift. The guard is one documented SQL pattern. Its cost is that each rule exists twice (check function and guard), tied together by real-D1 tests.
- **Speed (#3)**: Moderate. One read plus one write on the happy path of an update, a third round trip only on failure.
- **Weakest point (contender)**: The guard relies on `json()` raising "malformed JSON" and on the column reference stopping constant factoring. Mitigation: a real-local-D1 test per guard that asserts it fires and that it does not fire on valid state.

### Option B: Changes-chained batch, no read
Every statement carries its precondition in `WHERE`. The audit row is an `INSERT ... SELECT` that computes the changed-field array in SQL. The bump is conditional. The adapter reads `meta.changes` per statement to choose the code.
- **Security (#1)**: Check and write share one statement, so no read-to-write window exists, and the audit diff uses the row the write saw.
- **Technical Debt (#2)**: The per-key map diff (`meanings.<key>`) in SQL is the hardest part to write and read. p1's `audit_stmt` and `daily_bump_stmt` need guarded variants, which edits Shared Contract items owned by p1. Attributing a 0-change result to the right rule needs a careful statement order per entity.
- **Speed (#3)**: One round trip, but the slowest to build and test.

### Option C: Read facts, plain batch
Read first, check every rule in Rust, then a batch without guards; races surface only as PK / FK errors classified from error text.
- **Security (#1)**: The art-lock race can leave `card_art.art != cards.art`, a real integrity gap. A key with a `null` value that names a love status deleted after the read passes. A concurrent delete between read and batch leaves an audit row for a record that is gone.
- **Technical Debt (#2)**: Lowest code volume, but depends on classifying FK error text that names no table.
- **Speed (#3)**: Fastest to build.

## 3. Outcome & Winning Rationale
- **Winner**: Option A.
- **Justification**: Security first: A and B close the races, C does not (its own contender conceded that A is right if zero race tolerance is wanted, and SPEC-002b requires nothing to persist on a rejected write). Between A and B, A has less debt. It leaves p1's builders unchanged, keeps the audit diff in tested Rust, and needs no message parsing. B's only extra guarantee is a race-free audit diff. Under D06 (last-write-wins, about 3 admins) a field list computed from a read a few milliseconds old is acceptable, and the estimate's note 5 accepts it explicitly.
- **Details fixed by this outcome**:
  1. Guard pattern: `SELECT json('guard:<name>' || substr(g.<col>, 1, 0)) FROM (SELECT count(*) AS <col> ... ) g WHERE <condition on g>`. The guard name documents intent only; production code never reads the error text. The aggregate column reference makes the expression non-constant. Each guard has a real-D1 test for firing and for not firing.
  2. Update flow: read facts, `check_update`, build statements, `run_write`. Create and delete flow: build statements, `run_write`. On a batch error both re-read the facts and return the check's error if it names one, otherwise the runner's error.
  3. Love-status delete relies on the foreign key for the 409: the batch deletes the status's `NULL` child rows, then the status. A remaining non-`NULL` row fails the `DELETE`, and the whole batch rolls back (owner decision on note 9).
  4. Child text rows: delete the card's rows, then `INSERT ... SELECT ... FROM json_each(?N) WHERE value IS NOT NULL` (Shared Contract 3.4). Admin writes never persist `NULL` rows.
  5. `changed_fields`: create lists every field in declaration order, including the key, and expands maps to the keys that carry text. Update lists the differing fields and never the key. Absent and `null` map values are equal. Map fields are `meanings.<key>`, `details.<key>`. Card-art fields use the JSON names (`renderedWidth`, `renderedHeight`).

## 4. Addendum (2026-11-27): aligned with p1's anchored batch
Plan p1 resolved estimate note 3 in its own battleground (`docs/battlegrounds/SPEC-002b-p1-foundation-read/04_WRITE_ENGINE_error-mapping/debate.md`, Option C, with a spike on real local D1): the main statement carries the precondition in its `WHERE` and changes exactly one row or none, `audit_stmt` inserts only `WHERE changes() = 1`, later statements (child rows, daily bump) are anchored on the audit id, and `run_guarded` appends a probe that reports whether the write was applied. p1's `audit_stmt` cannot follow a guard statement or child-row statements, so Option A's guard statements would break the audit insert.

p3 keeps what Option A decided and drops only the guard mechanism:
- The read of facts before an update, the pure checks in `master_data::card_rules`, and the second read when a write was not applied (to choose 404 / 409 / 400) stay as decided. A write that is not applied and that no rule explains returns 503.
- The preconditions move into the main statements: the card `INSERT ... SELECT` and `UPDATE` reject unknown love-status keys (also with `null` values) and the art change while an art entry exists; the art-entry `INSERT ... SELECT` and `UPDATE` require the card's `art` to match.
- Child text rows and the daily bump follow the audit row, anchored on it. Statements before the main statement (the card's child rows on a card delete, the `NULL` rows on a love-status delete) find nothing when the target is missing, as p1 rule 4 requires.
- Constraint failures (duplicate key, referenced delete) are classified by p1's `classify_d1_error` from `D1Error::cause()`.
- Audit field lists use p1's `write::all_fields` and `write::changed_fields`, so names are alphabetical with dotted map keys, as for every other entity.

The security outcome is the same as Option A: the races are closed inside the batch, nothing persists on a rejected write, and the status code never depends on parsing a message for a decision that changes data. The `json()` guard pattern is not used anywhere.
