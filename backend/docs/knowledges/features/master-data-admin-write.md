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
| 7 | `d1_write/cards.rs::scenario_7_card_update_stores_keyword_and_audit_row`, `spec_002b/cards.rs::scenario_7_keyword_update_is_stored_audited_and_not_cached` |
| 8 | `spec_002b/foundation.rs::scenario_8_reads_without_a_token_are_401`, `spec_002b/foundation.rs::scenario_8_writes_without_a_token_are_401` |
| 9 | `spec_002b/foundation.rs::scenario_9_reads_with_a_user_token_are_403`, `spec_002b/foundation.rs::scenario_9_writes_with_a_user_token_are_403` |
| 10 | `spec_002b/foundation.rs::scenario_10_reads_with_an_inactive_admin_are_403`, `spec_002b/foundation.rs::scenario_10_writes_with_an_inactive_admin_are_403` |
| 11 | `d1_write/cards.rs::scenario_11_card_create_and_duplicate_id`, `spec_002b/cards.rs::scenario_11_duplicate_card_id_is_409` |
| 12 | `spec_002b/cards.rs::scenario_12_invalid_card_payloads_are_400` |
| 13 | `spec_002b/foundation.rs::scenario_13_oversized_write_is_413_and_changes_nothing` |
| 14 | `d1_write/cards.rs::scenario_14_and_17_art_entry_rules`, `d1_write/cards.rs::scenario_14_unknown_love_status_key_writes_nothing`, `spec_002b/cards.rs::scenario_14_unknown_card_and_love_status_references_are_400`, `spec_002b/daily.rs::scenario_14_unknown_card_is_invalid_reference_and_changes_nothing`, `spec_002b/daily.rs::scenario_14_unknown_love_status_key_is_invalid_reference_even_with_null`, `spec_002b/taxonomy/situations.rs::scenario_14_situation_with_an_unknown_category_is_400_invalid_reference` |
| 15 | `spec_002b/taxonomy/situations.rs::scenario_15_situation_with_category_love_is_400_and_changes_nothing` |
| 16 | `spec_002b/taxonomy/categories.rs::scenario_16_put_with_another_category_key_is_400_and_the_old_key_stays` |
| 17 | `spec_002b/cards.rs::scenario_17_art_entry_must_match_its_card` |
| 18 | `spec_002b/taxonomy/categories.rs::scenario_18_delete_of_an_unknown_category_is_404_and_writes_nothing`, `spec_002b/taxonomy/categories.rs::scenario_18_put_to_an_unknown_category_is_404_and_writes_nothing` |
| 19 | `d1_write/cards.rs::scenario_19_card_delete_conflicts_until_dependents_are_gone`, `spec_002b/cards.rs::scenario_19_card_with_dependents_is_409_until_they_are_deleted` |
| 20 | `d1_write/cards.rs::scenario_20_love_status_delete_needs_no_stored_text_and_drops_null_rows`, `spec_002b/cards.rs::scenario_20_love_status_with_stored_text_is_409` |
| 21 | `d1_write/taxonomy/categories.rs::scenario_21_deleting_work_writes_seven_audit_rows_and_uncategorizes_its_items`, `spec_002b/taxonomy/categories.rs::scenario_21_delete_work_moves_items_to_uncategorized_and_audits_each_moved_item` |
| 22 | `d1_write/taxonomy/categories.rs::scenario_22_deleting_love_moves_love_suggestions_and_keeps_love_statuses_and_texts` |
| 23 | `d1_write/cards.rs::scenario_23_love_status_create_and_update_bump_daily_version`, `spec_002b/cards.rs::scenario_23_new_love_status_reads_as_null_and_bumps_daily_version` |
| 24 | `spec_002b/daily.rs::scenario_24_midnight_bangkok_boundary_and_year_end`, `spec_002b/daily.rs::scenario_24_other_version_shapes`, `spec_002b/daily.rs::scenario_24_version_date_is_replaced_and_updated_is_set`, `spec_002b/daily.rs::scenario_24_version_without_a_trailing_date_gets_one_appended` |
| 25 | `d1_write/cards.rs::scenario_25_failed_audit_insert_rolls_back_the_card_update`, `d1_write/taxonomy/cross_cutting.rs::scenario_25_a_failing_audit_insert_rolls_back_every_taxonomy_write`, `spec_002b/cards.rs::scenario_25_failed_audit_is_503_and_changes_nothing`, `spec_002b/taxonomy/cross_cutting.rs::scenario_25_a_failed_audit_insert_or_an_outage_is_503_and_changes_nothing_for_every_write` |
| 26 | `spec_002b/cards.rs::scenario_26_unchanged_round_trip_is_200_with_no_changed_fields`, `spec_002b/daily.rs::scenario_26_put_back_unchanged_keeps_the_entry_and_lists_no_fields`, `spec_002b/taxonomy/categories.rs::scenario_26_put_back_of_a_read_category_is_unchanged_and_audited_with_no_fields`, `spec_002b/taxonomy/positions.rs::scenario_26_put_back_of_a_read_position_is_unchanged_and_audited_with_no_fields`, `spec_002b/taxonomy/situations.rs::scenario_26_put_back_of_a_read_situation_is_unchanged_and_audited_with_no_fields`, `spec_002b/taxonomy/suggestions.rs::scenario_26_put_back_of_a_read_suggestion_is_unchanged_and_audited_with_no_fields` |
| 29 | `d1_write/cards.rs::scenario_29_art_change_with_art_entry_writes_nothing`, `spec_002b/cards.rs::scenario_29_art_change_while_art_entry_exists_is_409` |
| B1 | `spec_002b/foundation.rs::scenario_b1_wrong_method_is_405_and_unknown_path_is_404` |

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
