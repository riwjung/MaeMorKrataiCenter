# Master data admin writes: cards, art entries and love statuses (plan p3)

## Endpoints
`POST /v1/admin/cards`, `PUT|DELETE /v1/admin/cards/{card_id}`, `POST /v1/admin/card-art`, `PUT|DELETE /v1/admin/card-art/{card_id}`, `POST /v1/admin/love-statuses`, `PUT|DELETE /v1/admin/love-statuses/{key}`.

Role `admin` or higher, bearer token, `no-store`. POST answers 201, PUT answers 200 (the body is the accepted record), DELETE answers 204.

`GET /v1/admin/card-art` answers `{"cards": [...]}` (fixed by p3 task 04b).

## Errors

| Case | Status | Code |
| :--- | :--- | :--- |
| Duplicate key | 409 | `CONFLICT` |
| Missing record on PUT or DELETE | 404 | `NOT_FOUND` |
| Body key differs from path | 400 | `VALIDATION_FAILED` |
| Unknown love-status key in `meanings` or `details` (also with a `null` value) | 400 | `INVALID_REFERENCE` |
| Art entry for a missing card | 400 | `INVALID_REFERENCE` |
| Art entry `art` differs from its card, or the card has `art: null` | 400 | `VALIDATION_FAILED` |
| Card `art` change (including to `null`) while an art entry exists | 409 | `CONFLICT` |
| Card delete while a daily or art entry exists | 409 | `CONFLICT` |
| Love-status delete while a non-`NULL` text exists | 409 | `CONFLICT` |
| Any other batch failure | 503 | `SERVICE_UNAVAILABLE` |

## Love-status maps
An omitted key and `null` both mean "no text". A card write deletes the card's child rows and inserts one row per key with text (`json_each`), so admin writes never store `NULL` rows. Reads return every current key.

## Love statuses
Create writes only `love_statuses`; every card then reads `null` for the new key. Create, update and delete bump daily `updated` and `version` in the same batch. Delete removes the status's `NULL` rows (the seed has 22 daily `complicated` ones), then the status. A non-`NULL` row makes the foreign key fail and nothing changes.

## Audit
Event types are `master_data.card.*`, `master_data.card_art.*` and `master_data.love_status.*`. `changed_fields` come from p1's `all_fields` (create) and `changed_fields` (update): alphabetical, map keys dotted (`meanings.single`), absent and `null` equal, card-art names `renderedWidth` and `renderedHeight`. The main audit row uses the audit id passed into the batch.

## How a write is decided
Each write is one anchored batch (p1). The main statement carries the precondition (unknown love-status key, art change while an art entry exists, art entry `art` equal to the card's). The audit row is inserted only when that statement changed one row. Child rows and the daily bump are anchored on the audit row.

When nothing was applied, the store reads the facts and the same check (`master_data::card_rules`) names 404, 409 or 400. If no rule explains it, the answer is 503.

## Statement counts
Auth (2 statements) and the applied probe are included. Happy path / failure path:

| Entity | Create | Update | Delete |
| :--- | :--- | :--- | :--- |
| Card | 7/10 | 12/15 | 7/10 |
| Art entry | 5/7 | 7/9 | 5/7 |
| Love status | 6/8 | 8/10 | 9/11 |

All are far below the 50-query limit.

## How to verify
- `cargo test -p backend-admin --lib -- card_rules:: validate::cards:: validate::card_art:: adapters::d1_master_data::cards:: adapters::d1_master_data::card_art:: adapters::d1_master_data::love_statuses::`
- `cargo test -p backend-admin --test spec_002b cards::`
- `make test-d1-write`

## Linked decisions
D06, D09, D10 (not touched), D15, D16. Battleground: `docs/battlegrounds/SPEC-002b-p3-cards-art-love/01-precondition-guards/debate.md`.
