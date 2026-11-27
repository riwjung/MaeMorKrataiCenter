# Battleground Debate Record

- **Plan**: `SPEC-002b-p1-foundation-read`
- **Task**: `04_WRITE_ENGINE` (estimate note 3: mapping D1 failures to 400/404/409)
- **Date**: 2026-11-27
- **Status**: RESOLVED

## 1. The conflict / decision point
Every admin write is one D1 batch: data statements, one `audit_events` row, sometimes the daily bump. A rejected write must persist nothing. Missing references and duplicate keys must map to 400 `INVALID_REFERENCE` / 409, never 5xx. Update and delete of a missing key are 404. Some rules are not constraints (art consistency, art change while an art entry exists, love-status text on delete). How does the adapter decide the status, and how does it keep the audit row and the bump from persisting when the main statement did nothing?

## 2. Spike on real local D1 (wrangler 4.168, `--persist-to target/tmp/spike_p1`, removed afterwards)
| Probe | Result |
| :--- | :--- |
| Duplicate primary key | `UNIQUE constraint failed: categories.key: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_PRIMARYKEY)` |
| Missing FK target on insert | `FOREIGN KEY constraint failed: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_FOREIGNKEY)` (names no table) |
| Delete of a referenced card | same FOREIGN KEY text |
| Test trigger `RAISE(ABORT, 'forced audit failure')` | `forced audit failure: SQLITE_CONSTRAINT (extended: SQLITE_CONSTRAINT_TRIGGER)` |
| `UPDATE` then `INSERT ... UNIQUE` violation in one `--command`, and the same in one `--file` | both roll back the `UPDATE` |
| `UPDATE` 1 row, `SELECT changes()`, `UPDATE` missing row, `SELECT changes()` | `1`, then `0` |
| `UPDATE` 1 row; `INSERT INTO audit_events ... SELECT ... WHERE changes() = 1`; `UPDATE daily_meta ... WHERE id = 1 AND EXISTS (SELECT 1 FROM audit_events WHERE id = 'aud-1')`; `SELECT json_object('applied', EXISTS (...)) AS row_json` | `{"applied":1}`, bump applied |
| Same chain on a missing key | `{"applied":0}`, no audit row, `daily_meta.updated` unchanged |
| Forced audit failure after a real `UPDATE cards` | error, keyword unchanged |
| `INSERT ... SELECT ... FROM json_each(?) j WHERE j.value IS NOT NULL` | NULL entries skipped; unknown love-status key fails with the FOREIGN KEY text |
| Daily bump `CASE WHEN version GLOB '*-[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]' THEN substr(version, 1, length(version) - 10) \|\| ?1 ELSE version \|\| '-' \|\| ?1 END` | `daily-v1-draft-2026-10-20` gives `daily-v1-draft-2026-11-21`; `daily-v1` gives `daily-v1-2026-11-21`; `2026-10-20` (no leading `-`) gives `2026-10-20-2026-11-21`; `''` gives `-2026-11-21` |
| `json_object('n', 5.0 + 0)` | `5.0` (note 8a confirmed) |
| `wrangler d1 execute --local --json` output | prints `meta.duration` only, never `meta.changes` |

Source reading (no run): workerd throws `new Error("D1_ERROR: <msg>", { cause: new Error(<msg>) })`. worker-rs 0.8.7 `D1Error::cause()` returns the clean `<msg>`. `Display` of `D1Error` itself does `JsString::from(cause)` on an `Error` object and `unwrap_throw`s (a wasm-only crash); `Display` of `worker::Error::D1` prints a `Debug` dump and is safe. The adapter therefore reads `D1Error::cause()` and never formats a bare `D1Error`.

## 3. Competing options

### Option A: constraint aborts plus error-text classification (contract default)
- **Advocate**: Contender A (sonnet/medium).
- **Security (#1)**: the database is the enforcer for keys and references. But with an unconditional audit and bump, a 404 detected from `meta.changes == 0` after the batch means the audit row and the bump already committed. The advocate conceded this violates "nothing persists" and needs a guard, which moves A toward C.
- **Technical debt (#2)**: classification depends on D1 wording. The FK text names no table, so a racy diagnostic read names the key.
- **Speed (#3)**: fewest moving parts per endpoint.

### Option B: pure guarded statements, `meta.changes` per statement
- **Advocate**: argued by both contenders as the weakest.
- **Security (#1)**: no reliance on error text, but every status decision reads `meta.changes`, which the CLI never prints, so the 404/409/400 split is wasm-only and untested at SQL level.
- **Technical debt (#2)**: `changes() > 0` chains break as soon as a child statement sits between the main write and the audit. No way to tell 400 from 409 without an extra read.
- **Speed (#3)**: medium.

### Option C: anchored batch (main precondition in SQL, audit `WHERE changes() = 1`, later statements anchored on the audit id, in-batch probe) plus text classification as a backstop
- **Advocate**: Contender C (sonnet/medium).
- **Security (#1)**: atomic in SQL. A rejected precondition leaves no data, no audit row and no bump. The final probe reads the audit row, so "applied" means data, audit and bump exist together. PK/FK errors that still happen map to 409/400 by fixed substrings of `D1Error::cause()`; anything else is 503 (fail closed).
- **Technical debt (#2)**: one rule for every entity: the audit statement directly follows the single-row main statement, everything after it is anchored, the probe is appended by the runner. `changes()` positional semantics are pinned by a real-D1 test. Two mechanisms exist (anchor and backstop), but the backstop is one pure function.
- **Speed (#3)**: 3 to 5 statements per write plus the probe; the probe result is visible through `tools/d1-local`, unlike `meta.changes`.

## 4. Outcome and winning rationale
- **Winner**: Option C.
- **Justification**: A, as specified in the Shared Contract, persists the audit row and the daily bump on a 404 (contract defect, recorded for the Plan Auditor). Fixing it requires the guard C already has. C never needs `meta.changes` for a decision, and its probe is testable on real local D1. Text classification stays only as a backstop, so a D1 wording change degrades to 503, not to a wrong 2xx.
- **Rules the engine imposes on p2, p3, p4** (written into task 04 and the overview):
  1. The main statement changes exactly one row when the write is valid and zero rows otherwise. Non-constraint rules go into its `WHERE` (for example `INSERT INTO card_art ... SELECT ... WHERE EXISTS (SELECT 1 FROM cards WHERE id = ?1 AND art = ?2)`).
  2. The next statement is `audit_stmt(ctx, spec, audit_id)` (`... WHERE changes() = 1`).
  3. Every later statement (child rows, extra audit rows, `daily_bump_stmt(today, audit_id)`) ends its `WHERE` with `EXISTS (SELECT 1 FROM audit_events WHERE id = ?N)`.
  4. Statements before the main statement must be no-ops when the precondition fails (D10 moved-item audits and moves are naturally empty for a missing category).
  5. `D1MasterData::run_guarded(kind, audit_id, stmts)` appends the probe and returns `true` (applied) or `false`. On `false` the store runs its diagnostic read and returns 404, 409 or 400. A batch error goes through `classify_d1_error(cause, kind)`.
