---
model: sonnet
effort: medium
reason: "Complete document texts and exact edits supplied; fact-check commands tell the executor which sentence to correct if the code differs."
---

# Task 06: Documentation, architecture, code standards and handoff notes

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/master-data-admin-write.md`
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent. When complete, hand off to the Verifier.
  3. Apply exact texts below. Where a fact-check command contradicts a sentence, change the sentence to match the code (the code and the contract are the truth) and list the change in your report. Do not change source code, tests (apart from the guard test below) or the contract.
  4. A compile, clippy or rustfmt error in the guard test is a **plan defect**. Stop and report it. Never use `#[allow]`.

**Preconditions:** tasks 01 to 05 are done and `verification-evidence.md` exists in this plan folder. Plans p1 to p4 are merged. Write all files in English. Style: plain sentences, no em dashes, no decorative bold, straight quotes.

Lean environment for the cargo command:

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Append the guard test to `admin/tests/spec_002b_integration/traceability.rs`, run it (red)
- [ ] Create `docs/knowledges/features/master-data-admin-write.md` and `docs/architectures/admin-master-data.md`
- [ ] Fill the traceability tables from the real test names
- [ ] Edit `master-data.md`, `deployment.md`, `code-standards.md`, `client-worker.md`, `HANDOFF.md`
- [ ] Run the guard test (green)

## 2. Harness
none

## 3. Tests

### File: `admin/tests/spec_002b_integration/traceability.rs` (append at the end of the file)
```rust

const FEATURE_DOC: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../docs/knowledges/features/master-data-admin-write.md"
);

#[test]
fn feature_doc_traceability_lists_every_requirement_and_scenario() {
    let text = fs::read_to_string(FEATURE_DOC).unwrap_or_else(|e| panic!("read {FEATURE_DOC}: {e}"));
    let rows: Vec<String> = text.lines().map(str::to_ascii_lowercase).collect();
    let mut missing = Vec::new();
    for id in SCENARIOS {
        let prefix = format!("| {id} |");
        if !rows.iter().any(|row| row.starts_with(&prefix)) {
            missing.push(format!("scenario {id}"));
        }
    }
    for number in 1..=24 {
        let prefix = format!("| r{number} |");
        if !rows.iter().any(|row| row.starts_with(&prefix)) {
            missing.push(format!("requirement R{number}"));
        }
    }
    assert!(missing.is_empty(), "traceability rows missing: {missing:?}");
    assert!(
        !text.contains("FILL:"),
        "a traceability cell still contains FILL: replace it with a test name"
    );
}
```

## 4. Red
```bash
cargo test -p backend-admin --test spec_002b_integration --locked feature_doc
```
Expected: FAIL with `read .../docs/knowledges/features/master-data-admin-write.md: No such file or directory`.

## 5. Implementation

### Step 5.1: collect the real test names for the traceability tables
Run from `backend/`:
```bash
grep -rn "fn scenario_" admin/tests | sed -E 's/^admin\/tests\/([^:]+):[0-9]+:.*fn (scenario_[a-z0-9_]+).*/\1 \2/' | sort
```
Each output line is `<file under admin/tests> <function name>`. A scenario id N belongs to every line whose function name starts with `scenario_<N>_` (B1 is `scenario_b1_`). In the scenario table below, replace each `FILL:` marker with those entries written as `<file>::<function>`, separated by `, `. Files under `d1_write/` are the real-D1 tests, files under `spec_002b/` are the host tests. Scenario 14 has entries from two plans. The traceability cell for a scenario must list at least one entry; if a scenario has none, stop and report it (the test of task 03 would have failed first).

### Step 5.2: create the feature document

### File: `docs/knowledges/features/master-data-admin-write.md` (new)
````markdown
# Master data admin write

> Permanent notes on the `admin` write path for master data (SPEC-002b, plans `SPEC-002b-p1-foundation-read` to `SPEC-002b-p5-integration-docs`). The schema and seed are in [master-data.md](master-data.md). The public read path is in [master-data-public-read.md](master-data-public-read.md). Module map and request flow: [admin-master-data.md](../../architectures/admin-master-data.md).
>
> Entity-level pages written by the other plans: [master-data-admin.md](master-data-admin.md) (foundation and reads), [master-data-admin-taxonomy-writes.md](master-data-admin-taxonomy-writes.md) (categories, situations, suggestions, positions), [master-data-admin-cards-art-love.md](master-data-admin-cards-art-love.md) (cards, art entries, love statuses), [master-data-admin-daily.md](master-data-admin-daily.md) (daily entries and metadata).

## 1. Overview

Authenticated admins (role `admin` or `owner`, active account) read and change master data through the `admin` Worker. Every change is validated, checked against references inside the database write itself, and audited. There are 29 operations on 10 path families, defined by `docs/api/admin/openapi.yaml` v0.3.0. No admin UI exists yet. The endpoints prepare for `frontend-admin`.

Request flow for a write:

1. Security middleware: request id, CORS, `Origin` check for state-changing methods, body cap (`MAX_BODY_BYTES`, 65,536 bytes), `no-store`.
2. Router, with the `405` and `404` fallbacks.
3. `RequireAdmin` extractor (token, role, active account). It runs before the body is parsed, so `401` and `403` win over `400` and `413` ordering rules that depend on the body.
4. `MasterJson<T>` extractor: parses and validates the body. Any parse or rule failure is `400 VALIDATION_FAILED`.
5. Handler: checks that the body key equals the path key, builds a `WriteCtx` (actor, request id, time, Bangkok date).
6. `MasterDataStore` method of the entity.
7. One anchored D1 batch: the main statement first, then the audit row (inserted only when the main statement changed exactly one row), then the other statements and, where listed in section 5, the daily bump. The batch is atomic.
8. The stored record as JSON (`201` or `200`) or an empty body (`204`).

## 2. Endpoints

| Path | Methods |
| :--- | :--- |
| `/v1/admin/cards` | `GET`, `POST` |
| `/v1/admin/cards/{card_id}` | `PUT`, `DELETE` |
| `/v1/admin/daily-cards` | `GET`, `POST` |
| `/v1/admin/daily-cards/{card_id}` | `PUT`, `DELETE` |
| `/v1/admin/daily-metadata` | `PUT` |
| `/v1/admin/card-art` | `GET`, `POST` |
| `/v1/admin/card-art/{card_id}` | `PUT`, `DELETE` |
| `/v1/admin/reading-config` | `GET` |
| `/v1/admin/categories`, `/v1/admin/categories/{key}` | `POST`; `PUT`, `DELETE` |
| `/v1/admin/situations`, `/v1/admin/situations/{key}` | `POST`; `PUT`, `DELETE` |
| `/v1/admin/suggestions`, `/v1/admin/suggestions/{id}` | `POST`; `PUT`, `DELETE` |
| `/v1/admin/positions`, `/v1/admin/positions/{key}` | `POST`; `PUT`, `DELETE` |
| `/v1/admin/love-statuses`, `/v1/admin/love-statuses/{key}` | `POST`; `PUT`, `DELETE` |

Success statuses: `GET` 200, `POST` 201 with the stored record, `PUT` 200 with the stored record, `DELETE` 204 with an empty body. `PUT` replaces the whole record. Keys are immutable: the body key (`id`, `card_id` or `key`) must equal the path key.

The four admin GETs return the same shapes the writes accept (sort orders, suggestion categories, `null` for a love status without text), so a record read from a GET can be sent back in a `PUT` unchanged. `GET /v1/admin/card-art` returns `{"cards": [...]}`. `GET /v1/admin/daily-cards` returns the metadata plus `cards` with a computed `missing_fields` on each entry.

## 3. Headers and errors

Every response, success or error, has `Cache-Control: no-store`. Handlers never set `Cache-Control`. Errors use the envelope `{request_id, code, message}`. The message names the field and the rule, never the submitted value.

| Status | Code | When |
| :--- | :--- | :--- |
| 400 | `VALIDATION_FAILED` | unknown field, wrong type, missing field, text length, pattern, integer bounds, control characters, body key differs from path key, situation with category `love`, art entry whose `art` differs from its card's `art` |
| 400 | `INVALID_REFERENCE` | a card, category or love status key in the body does not exist |
| 401 | `UNAUTHORIZED` | no valid bearer token |
| 403 | `FORBIDDEN` | role below `admin`, inactive account, or a state-changing request from a disallowed `Origin` |
| 404 | `NOT_FOUND` | update or delete of a missing key, or any method on an unknown path |
| 405 | `METHOD_NOT_ALLOWED` | a known path called with a method it does not accept; the response has an `Allow` header |
| 409 | `CONFLICT` | create with an existing key, delete of a record that is still referenced, card `art` change while an art entry exists |
| 413 | `PAYLOAD_TOO_LARGE` | body over 65,536 bytes |
| 503 | `SERVICE_UNAVAILABLE` | D1 unavailable or any statement of the batch failed; nothing is persisted |

The 405 and 404 rule applies to every `admin` route, including the SPEC-001 ones (D15). The SPEC-001 auth routes keep `BAD_REQUEST` for malformed JSON; only master-data routes use `VALIDATION_FAILED`.

CORS: `Access-Control-Allow-Methods` is `GET, POST, PUT, DELETE, OPTIONS` (D16). Master-data routes use the bearer token only and need no CSRF header (D15). The CSRF header stays on the cookie routes `/v1/auth/refresh` and `/v1/auth/logout`.

## 4. Validation (SPEC-002 section 4.5)

Hand-written validators (no `regex` crate, for CPU time and wasm size) in `admin/src/master_data/validate/`. They count Unicode code points, not bytes.

| Type | Rule |
| :--- | :--- |
| Short text | 1 to 200 characters, at least one character outside `\x00-\x20\x7F`, no control characters except newline |
| Long text | same, 1 to 2,000 characters (`details`, daily content) |
| Key | `^[a-z][a-z0-9_]{0,39}$` |
| Card id | `^[a-z0-9]+(-[a-z0-9]+)*$`, at most 64 characters |
| Suggestion id | at most 64 characters; the server assigns a UUIDv4 on create and a `POST` body with `id` is a `400` |
| Art path | `null` or `^/cards/v3/[a-z0-9-]+\.webp$`, at most 200 characters |
| Sort order | integer 0 to 10,000 |
| Love status text maps | keys must be existing love statuses (`INVALID_REFERENCE` otherwise); an omitted key and `null` both mean no text |
| `missing_fields` | accepted on a daily entry write and ignored |

A unit test in `validate/text.rs` reads `docs/api/admin/openapi.yaml` and fails if these numbers or patterns drift from the contract.

## 5. Write rules

- Atomic anchored batch. The main statement (which carries the preconditions that no constraint can express), the audit row, the child rows and the daily bump run in one `D1Database::batch`. The audit row is inserted `WHERE changes() = 1` after the main statement, and every later statement is anchored on that audit row, so a write that changed nothing leaves no audit row and no daily bump. Any failure rolls the whole batch back. When nothing was applied, the store reads the facts and names `404`, `409` or `400`; a constraint violation maps to `400`, `404` or `409`, never to `5xx`; an unexplained or unclassified database error maps to `503`.
- References are enforced by the database in the same write: foreign keys for card, category and love-status references, and conditions in the `WHERE` of the main statement for rules the schema cannot express (art consistency, `art` change while an art entry exists, love status with stored text, category `love`).
- Audit. Each create, update and delete writes one `audit_events` row: `event_type` `master_data.<entity>.<action>`, `target_id` the record key (`1` for daily metadata), `metadata_json` `{"entity","key","action","changed_fields"}`. `changed_fields` has all writable fields on create, none on delete, and the fields that differ from the stored row on update, sorted alphabetically (the order of the serialized JSON keys, not the declaration order). An unchanged `PUT` writes a row with `[]`. Map fields appear per key (`meanings.single`, `content.love_by_status.single`), nested daily fields by path (`content.theme`). Values never appear.
- Daily bump. A daily entry create, update or delete, a daily metadata update, and a love status create, update or delete also set daily `updated` to today in `Asia/Bangkok` and the trailing `YYYY-MM-DD` of `version` to the same date (appended as `-YYYY-MM-DD` when missing). `daily-v1-draft-2026-10-20` becomes `daily-v1-draft-<today>`; `daily-v1` becomes `daily-v1-<today>`.
- Category delete (D10). In the same batch, the category's situations and suggestions get `category` `NULL`, each moved record gets an `update` audit row with changed field `category`, and the category gets its `delete` row. Deleting category `love` leaves the love situations in `uncategorized_situations` of the public read.
- Card delete. `409` while a daily entry or an art entry references the card. Delete those first.
- Card update. `409` when `art` changes (including to `null`) while the card has an art entry.
- Love status delete. `409` only when a non-NULL text exists in `card_meanings`, `card_details` or `daily_love_texts`. The seed stores explicit NULL-text rows for some statuses; the delete removes those NULL rows in the same batch. Admin writes never store NULL-text rows.
- Last write wins (D06). There is no version check on `PUT`.

## 6. Testing

| Command | Covers |
| :--- | :--- |
| `cargo test -p backend-admin` | unit tests, the SPEC-001 scenarios, the SPEC-002b scenarios on the memory adapters (`admin/tests/spec_002b/`), and `admin/tests/spec_002b_integration/` (below) |
| `make test-d1-write` | every admin SQL statement on a real local D1 (SQLite) in an isolated state under `target/tmp/d1/`, through `admin/tests/d1_write/`. `make test-d1` runs it as a prerequisite |
| `make smoke-admin-local` | the real admin Worker under `wrangler dev` with local D1 and curl, then the client Worker on the same state |
| `make check` and the two clippy commands | format, lint and wasm32 build, as in `docs/knowledges/code-standards.md` |

`admin/tests/spec_002b_integration/` (plan p5):

- `store_contract.rs`: the `MasterDataStore` trait has 29 methods, none with a default body, and no `not implemented` text is left in `admin/src`.
- `surface.rs`: the route table equals the contract (25 paths, 29 master-data operations); every other method on a known path is `405` with `Allow`; every protected operation is `401` without a token; unknown paths are `404`; the four GETs are `200`; each entity answers create, update and delete once in dependency order, writes exactly 25 audit rows and leaves every list as it was.
- `traceability.rs`: every scenario 7 to 26, 29 and B1 has a test named `scenario_<id>_<slug>`, and this document lists all of them.

Host tests use the memory adapters, so they cannot find SQL or wasm bugs. `make test-d1-write` and `make smoke-admin-local` exist for those.

### Local smoke: `make smoke-admin-local`

Script: `scripts/smoke-admin-master-data.sh`. Needs Node.js, `lsof`, `worker-build` (see `docs/deployment.md`), and `admin/.dev.vars` with `PASSWORD_PEPPER`. Stop `make dev-admin` first. The first build can take minutes. Ports: admin `8789` (`SMOKE_ADMIN_PORT`), client `8788` (`SMOKE_PORT`).

What it does:

1. Runs `make migrate-local` and `make seed-local`, so every seeded row is at its seed value, and snapshots `admin/.wrangler/state` to `target/tmp/smoke-admin/state-snapshot`.
2. Creates a throwaway admin with `tools/create-user`. The password is random per run and is piped to the tool on stdin. It never appears in an argument, a log or the output.
3. Starts the admin Worker, logs in, and checks 401, 405, 404, 413, CORS preflight, a foreign `Origin`, the four GETs, an unchanged `PUT` per entity, one create, update and delete per entity, a referenced delete (409), the D10 category delete, a love status create with the daily bump, art consistency, invalid payloads and invalid references. Every response is checked for `no-store`.
4. Reads the audit rows from D1 and compares all 38 with the expected list (event type, target, changed field names, no values).
5. Starts the client Worker on the same state and checks that the public GETs show the changes.
6. On every exit it stops the Workers it started, restores the snapshot and checks the restored counts, the `the-fool` keyword and the daily `version`.

It cannot test 403 (login refuses `user` and inactive accounts, so no token exists) or 503 (no failure injection). Host scenarios 9, 10 and 25 and the `d1_write` scenario 25 test cover them. If the script is killed with `kill -9`, the next run refuses to start and prints the command that restores the snapshot.

## 7. Admin and public freshness (D05)

Admin reads and writes are uncached and see the database at once. The public `client` GETs are cached for 10 minutes (`Cache-Control: public, max-age=600`, Workers Cache, D13), and there is no purge yet (`TODO-011`). A change made through `admin` can therefore take up to 10 minutes at the edge, and up to about 20 minutes with a browser cache in front, to show on the public API. Workers Cache does not run under `wrangler dev`, so the local smoke shows the changes at once. The staging check in `docs/deployment.md` measures the real lag.

## 8. Guidelines and invariants

- The store, not the handler, decides `INVALID_REFERENCE`, `CONFLICT` and `NOT_FOUND`. A handler only checks the path key against the body key.
- All SQL is a static `&'static str` with numbered parameters. Never build SQL from values.
- Integers are bound as `D1Type::Real`, so SQL must not depend on a bound parameter being an integer. Do not emit one through `json_object` or `typeof`, and compare columns with columns.
- Child text rows (`card_meanings`, `card_details`, `daily_love_texts`) are replaced with a delete plus `INSERT ... SELECT ... FROM json_each(?N) WHERE value IS NOT NULL`, so the statement count does not grow with the number of love statuses.
- Statement budget: the Free plan allows 50 D1 queries per invocation, and authentication uses 2. Every write stays far below that (the largest, a card update, uses 12 statements including authentication on the happy path and 15 on the failure path that reads the facts).
- Every D1 call is wrapped in `SendFuture::new(async move { ... })`.
- Audit metadata holds names, never values.
- To add an entity: add its write type and `Validate` impl, its D1 and memory adapter files, its route file, the trait methods without default bodies, an `Entity` variant for the audit row, a D1 test, scenario tests named `scenario_<id>_<slug>`, a row in `ROUTES` of `surface.rs`, and a step in the smoke script.

## 9. Not covered

Pagination (`TODO-010`), cache purge (`TODO-011`), a rate limit on admin writes beyond the existing admin limiter, `approved_for_web` behavior, the admin UI, and image hosting.

## 10. Traceability

Requirements are the 24 EARS lines of SPEC-002b section 6, in order.

| ID | Requirement | Scenarios | Smoke section |
| :--- | :--- | :--- | :--- |
| R1 | Admin GETs are uncached and in write shapes | 26 | admin reads, round trip |
| R2 | A write persists the change and one audit row atomically | 7, 25 | round trip, audit rows |
| R3 | `event_type` and `target_id` | 7 | audit rows |
| R4 | `metadata_json` has names only | 7, 26 | audit rows |
| R5 | Last write wins (D06) | none, by design | not applicable |
| R6 | References and keys enforced in the same atomic operation | 11, 14, 19, 20 | cards, categories, love statuses |
| R7 | Daily `updated` and `version` bump | 23, 24 | round trip, love statuses |
| R8 | No token gives 401 | 8 | no token |
| R9 | Role below `admin` or inactive gives 403 | 9, 10 | not testable over HTTP |
| R10 | Invalid payload gives 400 | 12 | cards |
| R11 | Body over the cap gives 413 | 13 | 413, CORS |
| R12 | Missing card, category or love-status key gives 400 `INVALID_REFERENCE` | 14 | cards, categories |
| R13 | Situation with category `love` gives 400 | 15 | categories |
| R14 | Art entry whose `art` differs gives 400 | 17 | new card |
| R15 | Card `art` change with an art entry gives 409 | 29 | cards, new card |
| R16 | PUT body key differs from path key gives 400 | 16 | positions, categories, love statuses |
| R17 | Create with an existing key gives 409 | 11 | cards, positions, love statuses |
| R18 | Update or delete of a missing key gives 404 | 18 | positions, categories |
| R19 | Delete of a referenced card or a love status with text gives 409 | 19, 20 | cards, love statuses |
| R20 | Category delete moves items to uncategorized (D10) | 21, 22 | categories |
| R21 | D1 failure gives 503 and persists nothing | 25 | not testable (no failure injection) |
| R22 | Admin-created suggestions get a server UUIDv4 | none numbered | categories (UUIDv4 check) |
| R23 | `missing_fields` is ignored on write | 26 | round trip, new card |
| R24 | 405 on a known path, 404 on an unknown path | B1 | 405 and 404 |

| Scenario | Proven by |
| :--- | :--- |
| 7 | FILL: |
| 8 | FILL: |
| 9 | FILL: |
| 10 | FILL: |
| 11 | FILL: |
| 12 | FILL: |
| 13 | FILL: |
| 14 | FILL: |
| 15 | FILL: |
| 16 | FILL: |
| 17 | FILL: |
| 18 | FILL: |
| 19 | FILL: |
| 20 | FILL: |
| 21 | FILL: |
| 22 | FILL: |
| 23 | FILL: |
| 24 | FILL: |
| 25 | FILL: |
| 26 | FILL: |
| 29 | FILL: |
| B1 | FILL: |

## 11. Linked decisions

- [D05](../../decisions/D05.md): 10-minute public cache, no invalidation
- [D06](../../decisions/D06.md): admin writes are last-write-wins
- [D08](../../decisions/D08.md): English keys, Thai labels
- [D09](../../decisions/D09.md): master-data integrity rules
- [D10](../../decisions/D10.md): deleting a category leaves its items uncategorized
- [D11](../../decisions/D11.md): split into SPEC-002a and SPEC-002b
- [D15](../../decisions/D15.md): admin contract review, 405 and 404 rule
- [D16](../../decisions/D16.md): shared crate and CORS methods
- [SPEC-002b](../../specs/SPEC-002b-master-data-admin-write.md) and [SPEC-002 sections 4.1 to 4.5](../../specs/SPEC-002-master-data-to-backend.md)
- Contract: `../docs/api/admin/openapi.yaml` v0.3.0
````

In the scenario table, each `FILL:` cell is replaced as described in step 5.1 (the whole text `FILL:` is removed, only the test names remain).

### Step 5.3: create the architecture document

### File: `docs/architectures/admin-master-data.md` (new)
````markdown
# Admin master-data architecture

> The master-data write path of the `admin` Worker (`admin/`), as of plan `SPEC-002b-p5-integration-docs`. The public read path is in [client-worker.md](client-worker.md). Behavior and rules: [master-data-admin-write.md](../knowledges/features/master-data-admin-write.md).

## Module map

| Path | Role |
| :--- | :--- |
| `master-data/` (crate `backend-master-data`) | Shared row structs, `sql_bool`, `OrderedMap`, read SQL constants and the parse helper. `client` and `admin` both use it. `client` re-exports its old public names. No `worker` dependency. |
| `admin/src/master_data/model.rs` | Write and read types, one per contract schema, all `deny_unknown_fields`. |
| `admin/src/master_data/validate/` | `Validate` trait, `Violation`, the text toolkit (`text.rs`) and one file per entity group. |
| `admin/src/master_data/extract.rs` | `MasterJson<T>`: parse and validate the body, any failure is `400 VALIDATION_FAILED`. |
| `admin/src/master_data/write.rs` | `WriteCtx`, `AuditSpec`, `Entity`, `Action`, and the field-diff helpers `all_fields` and `changed_fields` (alphabetical, dotted paths). |
| `admin/src/master_data/daily_version.rs` | `bangkok_date` and `bump_version`, pure functions. |
| `admin/src/master_data/read.rs` | Pure assembly of the four admin GET bodies from the shared rows. |
| `admin/src/master_data/store.rs` | `MasterDataStore`: 4 reads and 25 writes, no default bodies. |
| `admin/src/master_data/routes/` | One router per entity, merged by `routes/mod.rs`. |
| `admin/src/adapters/d1_master_data/` | `D1MasterData`: `stmt.rs` (`SqlStmt`, `SqlParam`), `error_map.rs` (`classify_d1_error`), the batch runner in `mod.rs`, and one file of static SQL per entity. |
| `admin/src/adapters/memory_master_data/` | `MemoryMasterData` for host tests: writes are applied to a cloned state and swapped in on success, with `fail_audit` and `db_down` switches. |
| `admin/src/ports.rs` | `AppPorts.master_data: Arc<dyn MasterDataStore>`. |
| `admin/src/error.rs` | `validation_failed`, `invalid_reference`, `not_found`, `conflict`, `method_not_allowed` next to the SPEC-001 constructors. |
| `admin/src/middleware/security.rs` | Request id, CORS (`GET, POST, PUT, DELETE, OPTIONS`), `Origin` check, body cap, `no-store`. |
| `admin/src/lib.rs` | `build_router`: the routes, `method_not_allowed_fallback`, `fallback_not_found`. |
| `admin/tests/spec_002b/` | Host scenario tests on the memory adapters. |
| `admin/tests/d1_write/` | Real local D1 tests of every admin statement (`make test-d1-write`). |
| `admin/tests/spec_002b_integration/` | Plan p5 checks: trait contract, full surface, traceability. |
| `scripts/smoke-admin-master-data.sh` | Local smoke through the real Worker (`make smoke-admin-local`). |

## Write path

1. `RequireAdmin` then `MasterJson<T>` then the handler (path key against body key, `WriteCtx`).
2. The `MasterDataStore` method builds `Vec<SqlStmt>` with the main statement first, then `audit_stmt`, then child rows and the daily bump when the operation requires it.
3. `run_guarded` (built on `run_write`) sends them in one `D1Database::batch` inside one `SendFuture` and reports whether the main statement applied. A failure is classified by `classify_d1_error` (`Duplicate`, `MissingReference`, `ReferencedDelete`, `Other`). When the batch was not applied, or failed, the store runs diagnostic `SELECT`s to name the missing key or the conflict.
4. The result becomes `201`, `200`, `204` or one of the error statuses in the feature document.

## Cloudflare features used

- D1 binding `DB`, shared with `client`. `admin` is the only writer of master data.
- No new binding, library or environment variable was added by SPEC-002b. The only configuration change is the CORS method list in code.
- Free plan limit: 50 D1 queries per invocation. Authentication uses 2 and a write uses at most 15 including authentication (card update, failure path).
- Free plan CPU limit: 10 ms per request. Validation is single-pass and has no regex dependency.
````

### Step 5.4: edit `docs/knowledges/features/master-data.md`

Edit 1. Run `grep -n "will edit it (SPEC-002b)" docs/knowledges/features/master-data.md`. If it prints a line, replace this exact sentence in the first paragraph:

```
The `admin` Worker will edit it (SPEC-002b).
```
with:

```
The `admin` Worker edits it (SPEC-002b, see [master-data-admin-write.md](master-data-admin-write.md)).
```
If the grep prints nothing, an earlier plan already changed the sentence: skip this edit and confirm the paragraph links to `master-data-admin-write.md`; add the link if it does not.

Edit 2. Directly after the section

```
## Public read API

See [master-data-public-read.md](master-data-public-read.md) (written by plan SPEC-002a-p2-public-read).
```
insert (skip if a `## Admin write API` heading already exists):

```
## Admin write API

See [master-data-admin-write.md](master-data-admin-write.md) (SPEC-002b). Module map: [admin-master-data.md](../../architectures/admin-master-data.md).
```

Edit 3. After this exact line:

```
CI runs `make test-d1` in the job `d1-tests` (Node 22, `wrangler@4.168.0`).
```
insert the following paragraph (skip if the text `make test-d1-write` already appears in the file):

```

`make test-d1` also runs `make test-d1-write` (SPEC-002b): every admin write statement on a real local D1 through `admin/tests/d1_write/`, with the same `tools/d1-local` harness. The CI job `d1-tests` therefore covers it with no workflow change. `make smoke-admin-local` uses the developer state `admin/.wrangler/state`, like `make smoke-local`; it snapshots and restores that state.
```

Edit 4. In `## Linked decisions`, after the line `- [D13](../../decisions/D13.md)` add the lines (skip any that exist):

```
- [D06](../../decisions/D06.md)
- [D15](../../decisions/D15.md)
- [D16](../../decisions/D16.md)
- [SPEC-002b](../../specs/SPEC-002b-master-data-admin-write.md)
```

### Step 5.5: edit `docs/deployment.md`

Edit 1. In the command table, directly after the row that starts with `| Local Worker smoke test | make smoke-local` add:

```
| Admin SQL on real local D1 | `make test-d1-write` (also run by `make test-d1`) |
| Admin Worker smoke test | `make smoke-admin-local` (seeds admin/.wrangler/state, snapshots it, runs admin and client with wrangler dev, curls every admin master-data write, restores the snapshot) |
```

Edit 2. In the section `### Local D1 state`, find this exact text:

```
`make migrate-local`, `make seed-local` and (plan p2) `make smoke-local` use
```
and replace it with:

```
`make migrate-local`, `make seed-local`, `make smoke-local` and `make smoke-admin-local` use
```
If the exact text is not found, make the same change in that paragraph so that it lists both smoke targets as users of the developer state.

Edit 3. Append at the end of the file:

````markdown

## Admin master-data write: local checks and staging verification

### Local checks

- `make test-d1-write` runs `admin/tests/d1_write/`: every admin write statement on a real local D1 in an isolated state under `target/tmp/d1/`. `make test-d1` runs it as a prerequisite.
- `make smoke-admin-local` runs `scripts/smoke-admin-master-data.sh`. It runs `make migrate-local` and `make seed-local`, snapshots `admin/.wrangler/state`, creates a throwaway admin user (random password, piped on stdin, never printed), starts the admin Worker on port 8789 and the client Worker on port 8788 with `wrangler dev`, runs the checks, and restores the snapshot on every exit. Stop `make dev-admin` first, because it uses the same state. It needs `admin/.dev.vars` with `PASSWORD_PEPPER`, Node.js, `lsof` and `worker-build`. It never touches staging or prod.
- If a run is killed with `kill -9`, the dev database keeps the smoke changes. The next run refuses to start and prints the restore command: `rm -rf admin/.wrangler/state && cp -R target/tmp/smoke-admin/state-snapshot admin/.wrangler/state && rm -rf target/tmp/smoke-admin`.

### Staging verification (owner)

These steps change cloud state and have not been run. Do not run them without the owner's approval. Audit rows written to staging D1 stay there, because `audit_events` is append-only.

1. `[CLOUD]` `make deploy-staging` (admin first, then client), after `make migrate-staging` and `make seed-staging` if staging does not have the SPEC-002a schema and seed.
2. Log in with the owner account. Never put the password in an argument:
   ```bash
   S=https://maemorkratai-backend-admin-staging.maemorkratai.workers.dev
   C=https://maemorkratai-backend-client-staging.maemorkratai.workers.dev
   read -r -s -p "Owner email: " E; echo
   read -r -s -p "Owner password: " P; echo
   E="$E" P="$P" node -e 'process.stdout.write(JSON.stringify({ email: process.env.E, password: process.env.P }))' >/tmp/login.json
   TOKEN="$(curl -s -X POST -H 'Content-Type: application/json' --data-binary @/tmp/login.json "$S/v1/auth/login" | node -e 'console.log(JSON.parse(require("fs").readFileSync(0, "utf8")).access_token)')"
   rm -f /tmp/login.json; unset E P
   ```
3. Read-only: `curl -s -D - -o /dev/null -H "Authorization: Bearer $TOKEN" $S/v1/admin/cards` returns `200` and `cache-control: no-store`. Repeat for `/v1/admin/daily-cards`, `/v1/admin/card-art` and `/v1/admin/reading-config`.
4. One reversible write and the public lag (D05). Create a position, then poll the public API until it shows, then delete it and poll until it is gone:
   ```bash
   curl -s -o /dev/null -w '%{http_code}\n' -X POST -H "Authorization: Bearer $TOKEN" -H 'Content-Type: application/json' \
     -d '{"key":"smoke_pos","label":"Smoke position","sort_order":900}' $S/v1/admin/positions
   date +%T; until curl -s $C/v1/reading-config | grep -q smoke_pos; do sleep 20; done; date +%T
   curl -s -o /dev/null -w '%{http_code}\n' -X DELETE -H "Authorization: Bearer $TOKEN" $S/v1/admin/positions/smoke_pos
   date +%T; while curl -s $C/v1/reading-config | grep -q smoke_pos; do sleep 20; done; date +%T
   ```
   Expected: `201`, then the position shows within about 10 minutes, then `204`, then it is gone within about 10 minutes. Record the two measured delays in `HANDOFF.md`. If a delay is clearly longer than 10 minutes, report it as a D05 finding.
5. `curl -s -D - -o /dev/null -X DELETE -H "Authorization: Bearer $TOKEN" $S/v1/admin/reading-config` returns `405` with an `allow` header. `curl -s -D - -o /dev/null -X POST $S/v1/admin/nope` returns `404`.
6. `unset TOKEN`.
````

### Step 5.6: edit `docs/knowledges/code-standards.md`

Append at the end of the file:

````markdown

## Patterns from SPEC-002b (admin write path)

- A write is one `MasterDataStore` method. The handler parses with `MasterJson`, checks that the path key equals the body key, and builds a `WriteCtx`. The store decides `INVALID_REFERENCE`, `CONFLICT` and `NOT_FOUND` (enforced by: `admin/tests/spec_002b_integration/surface.rs`).
- The trait has no default method bodies, and no `not implemented` text stays in `admin/src` (enforced by: `admin/tests/spec_002b_integration/store_contract.rs`).
- One anchored D1 batch per write: the main statement first (preconditions in its `WHERE`), then the audit row (`WHERE changes() = 1`), then every other statement anchored on the audit row, so a rejected write leaves no audit row and no daily bump. All SQL is a static `&'static str` with numbered parameters; values are never concatenated (enforced by: `make test-d1-write`, review).
- Bound integers are `D1Type::Real`, so SQL must not depend on a bound parameter being an integer. Compare columns with columns and never emit a bound integer through `json_object` or `typeof` (enforced by: `make test-d1-write`).
- Child text rows are replaced with a delete plus `INSERT ... SELECT ... FROM json_each(?N) WHERE value IS NOT NULL`, so the statement count does not depend on the number of love statuses (enforced by: review).
- Audit `metadata_json` holds names, never text values (enforced by: the audit comparison in `scripts/smoke-admin-master-data.sh`).
- The memory adapter applies a write to a cloned state and swaps it in on success, to mimic batch atomicity (enforced by: review).
- A test that proves acceptance scenario N is named `scenario_<N>_<slug>` (`scenario_b1_<slug>` for B1) (enforced by: `admin/tests/spec_002b_integration/traceability.rs`).
- Smoke scripts run against local state only, never contain the remote flag of wrangler, snapshot and restore the state they change, stop every Worker they start in an `EXIT` trap, and never print a secret. A throwaway user gets a random password piped on stdin (enforced by: `bash -n`, review).
- A comment or message must not contain a token that a test forbids, such as `not implemented` in `admin/src` (enforced by: `store_contract.rs`).
- `cargo fmt` can need two passes before `cargo fmt --all --check` is clean (enforced by: CI).

No new lint rule: clippy has no rule for these patterns.
````

### Step 5.7: edit `docs/architectures/client-worker.md`

Append at the end of the file:

```

The admin counterpart (the write path and the uncached admin reads) is described in [admin-master-data.md](admin-master-data.md).
```

### Step 5.8: edit `HANDOFF.md`

Edit 1. In section 6, in the line that starts `- **Master data docs**:`, add after the last link in that line (before the end of the line): `, [docs/knowledges/features/master-data-admin-write.md](docs/knowledges/features/master-data-admin-write.md), [docs/architectures/admin-master-data.md](docs/architectures/admin-master-data.md)`.

Edit 2. In section 7 (History), insert one row directly after the row that starts `| 2026-11-26 | SPEC-002a executed`. Use the real date from `date +%F` and the numbers from `verification-evidence.md`:

```
| <date> | SPEC-002b plan p5 (integration, smoke, docs) executed: trait defaults removed, `spec_002b_integration` (<n> tests), `make smoke-admin-local` (<n> ok, <n> FAIL), `make test-d1` <n> passed. Evidence: `docs/plans/SPEC-002b-p5-integration-docs/verification-evidence.md`. Deviations: <none, or the list from the evidence file> |
```

Do not change `Project Status`, the milestone checklist or the spec status. The Verifier does that after its audit. Keep every other line of `HANDOFF.md` as it is.

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --test spec_002b_integration --locked
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
grep -c "FILL:" docs/knowledges/features/master-data-admin-write.md
grep -n "—" docs/knowledges/features/master-data-admin-write.md docs/architectures/admin-master-data.md || echo "no em dashes"
```
Expected: the integration binary reports `14 passed; 0 failed` (3 + 8 + 2 + 1); fmt and clippy print nothing; `grep -c` prints `0`; the last command prints `no em dashes`.

### Fact checks (run each; if the output contradicts the document, correct the document sentence)
```bash
grep -n "GET, POST, PUT, DELETE, OPTIONS" admin/src/middleware/security.rs
grep -n "SHORT_TEXT_MAX\|LONG_TEXT_MAX\|SORT_ORDER_MAX" admin/src/master_data/validate/text.rs | head -n 6
grep -rn "master_data\." admin/src/master_data/write.rs | head -n 5
ls admin/src/master_data admin/src/master_data/routes admin/src/adapters/d1_master_data admin/src/adapters/memory_master_data master-data
grep -n "test-d1-write\|smoke-admin-local" Makefile
grep -rn "fail_audit\|db_down" admin/src/adapters/memory_master_data/mod.rs | head -n 4
grep -n "cache-control\|Cache-Control" admin/src/master_data/routes/*.rs | head -n 3 || echo "handlers do not set Cache-Control"
```
Expected: the first prints one line with the method list; the second shows 200, 2000 and 10_000 (or 10000); the third shows the `master_data.` event type format; the `ls` output has the files named in the architecture module map; the Makefile has both targets; `fail_audit` and `db_down` exist; the last prints `handlers do not set Cache-Control`. If a file or constant is named differently, fix the document row, not the code.
