# Master data admin API

> Permanent notes on the admin master-data API of the `admin` Worker (SPEC-002b). This file describes what plan `SPEC-002b-p1-foundation-read` built. Plans p2 to p5 extend it. The public read path is in [master-data-public-read.md](master-data-public-read.md), the schema and seed in [master-data.md](master-data.md).

## 1. Overview

SPEC-002b adds an authenticated admin API for master data on the `admin` Worker. Plan p1 delivered the foundation:

- the shared crate `backend-master-data`, used by both Workers (D16)
- the contract error codes, the 405 rule for known paths and the 404 rule for unknown paths (D15)
- CORS methods `GET, POST, PUT, DELETE, OPTIONS` (D16)
- the write engine: audit rows, changed-field names, the Bangkok date, the daily version bump, the anchored batch and the error backstop
- the `MasterDataStore` port with a D1 adapter and a memory adapter
- the four admin GETs

Every entity write (the 25 operations of contract v0.3.0) comes later: p2 (taxonomy), p3 (cards, card art, love statuses) and p4 (daily). Until then the write methods of both adapters are stubs that return `not_implemented`, and the three `foundation::scenario_{8,9,10}_writes_*` tests are `#[ignore]`d.

## 2. Crates and modules

| Path | Role |
| :--- | :--- |
| `master-data/` (`backend-master-data`) | Shared by `client` and `admin` (D16). No `worker` dependency and no `#[event(fetch)]` export, so it builds for the host and for wasm32. Modules: `rows` (row types, `sql_bool`, `OrderedMap`), `order` (sort helpers), `parse` (`parse_rows` and the `*_from_sets` functions, `RowsError`), `sql` (read SQL constants and the four read batches). `client` re-exports every public name. |
| `admin/src/master_data/` | `model` (write types), `validate` (the `Validate` trait and the text and limit rules), `write` (write context and audit), `daily_version`, `store` (the `MasterDataStore` trait), `extract` (`MasterJson`), `read` (admin GET assembly), `routes` (one file per entity plus `mod.rs`). |
| `admin/src/adapters/d1_master_data/` | The D1 adapter. `mod.rs` holds `D1MasterData` and one trait impl. `stmt`, `error_map` and `daily` hold the engine pieces, `read` the admin reads, and there is one file per entity (`cards`, `card_art`, `categories`, `situations`, `suggestions`, `positions`, `love_statuses`; daily writes live in `daily`). |
| `admin/src/adapters/memory_master_data/` | The in-memory adapter for host tests. Same file layout, plus `fixture` (the fixed test data). |

A Worker crate never depends on the other Worker crate, because each one exports `#[event(fetch)]`. Code both need goes in `master-data/`.

## 3. Admin GETs

All four need a bearer token of an active user with role `admin`. A missing token is 401, other roles and inactive admins are 403. Responses are `200` with `Cache-Control: no-store` (the security middleware adds it; handlers never set it). Bodies use the write types, so each record can be sent back with PUT.

| Path | Response type | Order |
| :--- | :--- | :--- |
| `GET /v1/admin/cards` | `Vec<CardWrite>` | `sort_order`, then `id`. |
| `GET /v1/admin/daily-cards` | `AdminDailyDocument` | Entries by `sort_order`, then `card_id`. |
| `GET /v1/admin/card-art` | `AdminCardArtManifest`: the object `{"cards": [CardArtWrite, ...]}` (the client `CardArtManifest`) | `sort_order`, then `id`. |
| `GET /v1/admin/reading-config` | `AdminReadingConfig` | Categories, situations and positions by `sort_order`, then `key`. Suggestions by `sort_order`, then `id`. Love statuses by `reading_sort_order`, then `key`. |

Rules from `master_data/read.rs`:

- `meanings` and `details` on a card, and `love_by_status` on a daily entry, carry every current love-status key. A key with no stored text is `null`. Keys that are no longer love statuses are dropped. The maps serialize in alphabetical key order.
- `missing_fields` on a daily entry lists the `null` texts as `content.love_by_status.<key>`, in daily love-status order (`daily_sort_order`, then `key`).
- The reading config lists every stored situation and every suggestion, including uncategorized ones (D10). Love situations are the love statuses, so the situations table has none.
- `card-art` takes its `sort_order` from the card row.
- `GET /v1/admin/card-art` is an object with the key `cards`, as contract v0.3.0 requires (`CardArtManifest`); the other three GETs answer their document directly (`GET /v1/admin/cards` is a bare array of `CardWrite`). The store method `admin_card_art` and `assemble_admin_card_art` return the bare `Vec<CardArtWrite>`; `routes/card_art.rs` wraps it in `AdminCardArtManifest`.

D1 cost per request: 2 auth queries plus one batch. The batches are `READING_CARDS_BATCH` (2 statements), `DAILY_CARDS_BATCH` (3), `CARD_ART_BATCH` (1) and `READING_CONFIG_BATCH` (5). The worst case is 7 queries, well under the Free plan limit of 50.

## 4. Errors

| Status | Code | Used for |
| :--- | :--- | :--- |
| 400 | `VALIDATION_FAILED` | A body that does not parse or breaks a `Validate` rule, and a path key that differs from the body key. |
| 400 | `INVALID_REFERENCE` | A card, category or love-status key that does not exist. |
| 404 | `NOT_FOUND` | A missing record, and any method on an unknown path. |
| 409 | `CONFLICT` | A duplicate key on create, a record that is still referenced on delete, or a card `art` change while the card has an art entry. |
| 405 | `METHOD_NOT_ALLOWED` | A known path called with a method it does not serve. |

`BAD_REQUEST` stays on the SPEC-001 auth routes. Constructors on `AppError`: `validation_failed`, `invalid_reference`, `not_found`, `conflict`, `method_not_allowed`.

The 405 comes from `fallback_method_not_allowed` (`admin/src/routes/health.rs`), registered as the router's `method_not_allowed_fallback`. axum adds the `Allow` header from the route's method router. Unknown paths go to `fallback_not_found` (404). Both responses carry `no-store` and the standard error envelope (D15).

CORS preflight answers `Access-Control-Allow-Methods: GET, POST, PUT, DELETE, OPTIONS` (D16). It is set in `admin/src/middleware/security.rs`.

## 5. Validation

`MasterJson<T>` (`master_data/extract.rs`) is the body extractor of every write. Any parse failure (malformed JSON, wrong content type, unknown field, wrong type, missing field) and any `Validate` violation is 400 `VALIDATION_FAILED`. The message names the field and the rule only, for example ``Field `name` violates rule `max_length`.``, never the submitted value. The body size cap (413) runs earlier, in the security middleware. `ensure_path_key` rejects a PUT body whose key differs from the path key.

The text rule, from the `validate/text.rs` module doc: characters are Unicode code points. U+0000 to U+0009, U+000B to U+001F and U+007F are rejected (newline U+000A is allowed). At least one character above U+0020 other than U+007F must be present. U+00A0 and zero-width characters therefore count as visible.

| Rule | Limit |
| :--- | :--- |
| `short_text` | 1 to 200 code points |
| `long_text` | 1 to 2,000 code points |
| `sort_order` | 0 to 10,000 |
| `key` | `^[a-z][a-z0-9_]{0,39}$` |
| `card_id` | `^[a-z0-9]+(-[a-z0-9]+)*$`, at most 64 characters |
| `suggestion_id` | plain text, at most 64 characters |
| art path | `null` or `^/cards/v3/[a-z0-9-]+\.webp$`, at most 200 characters |
| `width`, `height`, `renderedWidth`, `renderedHeight`, `bytes` | at least 1 |
| `sha256` | 64 lowercase hex characters |

No `regex` crate is used (10 ms CPU budget and wasm size). Entity `impl Validate` blocks are added by p2, p3 and p4 in `validate/<entity>.rs`.

## 6. Write engine (for p2, p3, p4)

The anchored-batch rule, from the `master_data/write.rs` module doc. It applies to every D1 write in `adapters::d1_master_data`:

1. The main statement changes exactly one row when the write is valid and none otherwise. Rules that are not constraints go into its `WHERE`.
2. The next statement is `audit_stmt` (`... WHERE changes() = 1`).
3. Every later statement ends its `WHERE` with `EXISTS (SELECT 1 FROM audit_events WHERE id = ?N)` bound to the same audit id.
4. `D1MasterData::run_guarded` appends the applied probe and reports whether the audit row, and therefore the whole write, exists.

Pieces:

- `run_guarded(kind, audit_id, stmts)` runs the batch and returns `Ok(true)` when applied. On `Ok(false)` nothing was written, and the caller runs a diagnostic read to answer 404, 409 or 400.
- `query_rows(Vec<SqlStmt>)` runs pre-reads. Each statement is a `SELECT json_object(...) AS row_json ...`. Parse the result with `backend_master_data::parse::parse_rows`. `run_static_read` does the same for parameterless batches.
- `classify_d1_error(cause, kind)` is the backstop for a constraint error that still reaches the batch result. A `UNIQUE constraint failed` cause is 409. A `FOREIGN KEY constraint failed` cause is 400 `INVALID_REFERENCE` for `WriteKind::Upsert` and 409 for `WriteKind::Delete`. Anything else, including a failed audit insert, is 503 with the cause kept in the log only.
- `daily_bump_stmt(today, audit_id)` bumps `daily_meta.updated` and `version`. A version that ends in `-YYYY-MM-DD` has that date replaced, otherwise `-<today>` is appended. `bump_version` in `daily_version.rs` applies the same rule for the memory adapter, and `bangkok_date` converts Unix seconds to the Asia/Bangkok date.
- `changed_fields(stored, new, ignore)` (update) and `all_fields(record, ignore)` (create) return dotted field names in alphabetical order, for example `meanings.single`. A key missing on one side counts as `null`. Daily writes pass `ignore = ["missing_fields"]`. Deletes use an empty list.
- Audit rows use `event_type` `master_data.<entity>.<action>` (for example `master_data.card.update`), `target_id` set to the record key (`1` for daily metadata) and `metadata_json` `{"entity":..,"key":..,"action":..,"changed_fields":[..]}` in that key order. It holds field names only, never values.
- Memory adapter: `apply_write(ctx, |state| ...)` runs the closure on a clone of the state and swaps it in only on success, pushing the audit rows. `fail_audit` makes every write return 503 and change nothing. `db_down` makes every read and write return 503.

Entity plans replace the stub function bodies in their own files and keep the signatures. The trait impl in each adapter `mod.rs` is not edited.

## 7. Testing

| Command | Covers |
| :--- | :--- |
| `cargo test -p backend-admin --lib` | 59 unit tests (validation rules, write engine, error mapping, read assembly, route fallbacks). |
| `cargo test -p backend-admin --test spec_002b` | Host scenarios on the memory adapters through `build_router`: 8 passed, 3 ignored (the write scenarios wait for p5). Covers 401/403 on reads and writes, 413, 405 and 404, 503, the admin GET shapes with `no-store`, and the CORS preflight. Helpers are in `tests/spec_002b/common.rs`. |
| `make test-d1-write` | 6 tests on real local D1 through `tools/d1-local`: the admin read batches on the full seed, the anchored batch (data, audit and daily bump together, a missing key changing nothing, a forced audit failure rolling back), backstop classification of real constraint errors, and the bump SQL against `bump_version`. Helpers are in `tests/d1_write/support.rs`. `test-d1` depends on it, so CI runs it. |
| `cargo test -p backend-master-data` | 6 tests of the shared crate. |

Regression set for the move of code into `master-data/`: `cargo test -p backend-client`, `make test-d1-read` and `make smoke-local`.

## 8. Guidelines and invariants

- Never format a bare `worker::d1::D1Error` with `{}`. It throws in wasm. Use `D1Error::cause()`, or the `Display` of `worker::Error`.
- Integers are bound to D1 as REAL, so SQL never emits a bound integer through `json_object` (it would print `5.0`).
- Every statement after the audit statement is anchored on the audit id.
- Handlers take `RequireAdmin` first and never set `Cache-Control`.
- Ordering and response shaping live in `master_data/read.rs`, shared by both adapters.

## 9. Linked decisions

[D05](../../decisions/D05.md), [D06](../../decisions/D06.md), [D08](../../decisions/D08.md), [D09](../../decisions/D09.md), [D10](../../decisions/D10.md), [D15](../../decisions/D15.md), [D16](../../decisions/D16.md). Battlegrounds are under `docs/battlegrounds/SPEC-002b-p1-foundation-read/` (`04_WRITE_ENGINE_error-mapping`, `04_WRITE_ENGINE_audit-changed-fields`, `05_STORE_store-impl-split`).
