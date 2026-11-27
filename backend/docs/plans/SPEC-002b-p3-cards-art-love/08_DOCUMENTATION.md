---
model: sonnet
effort: medium
reason: "Documentation from the facts listed here; no code."
---

# Task 08: Documentation & Architecture Update

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/master-data-admin-cards-art-love.md` (new; the names `master-data-admin-write.md` and `docs/architectures/admin-master-data.md` belong to p5)
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent. When complete, hand off to Verifier.
  3. Follow `.gb-sdlc/skills/deslop/SKILL.md` (no em dashes, sentence-case headings, plain words).

## 1. Objective
Record how card, art entry and love-status writes behave, and the guard pattern this plan established.

## 2. Tests
No testable behavior. Gate: the files below exist with the listed content, and `cargo fmt --all --check` still passes (no code touched).

## 3. Feature documentation
Create `docs/knowledges/features/master-data-admin-cards-art-love.md` with the title `# Master data admin writes: cards, art entries and love statuses (plan p3)` and the content below. Do not create or edit `docs/knowledges/features/master-data-admin-write.md` (p5 owns it and links to this page). Content:

- **Endpoints.** `POST /v1/admin/cards`, `PUT|DELETE /v1/admin/cards/{card_id}`, `POST /v1/admin/card-art`, `PUT|DELETE /v1/admin/card-art/{card_id}`, `POST /v1/admin/love-statuses`, `PUT|DELETE /v1/admin/love-statuses/{key}`. Role `admin` or higher, bearer token, `no-store`. POST 201, PUT 200 (body is the accepted record), DELETE 204.
- **Errors**, as a table: duplicate key 409 `CONFLICT`; missing record on PUT/DELETE 404 `NOT_FOUND`; body key differs from path 400 `VALIDATION_FAILED`; unknown love-status key in `meanings`/`details` (also with a `null` value) 400 `INVALID_REFERENCE`; art entry for a missing card 400 `INVALID_REFERENCE`; art entry `art` differs from its card, or the card has `art: null`, 400 `VALIDATION_FAILED`; card `art` change (including to `null`) while an art entry exists 409; card delete while a daily or art entry exists 409; love-status delete while a non-`NULL` text exists 409; any other batch failure 503 `SERVICE_UNAVAILABLE`.
- **Love-status maps.** An omitted key and `null` both mean "no text". A card write deletes the card's child rows and inserts one row per key with text (`json_each`), so admin writes never store `NULL` rows. Reads return every current key.
- **Love statuses.** Create writes only `love_statuses`; every card then reads `null` for the new key. Create, update and delete bump daily `updated` and `version` in the same batch. Delete removes the status's `NULL` rows (the seed has 22 daily `complicated` ones), then the status; a non-`NULL` row makes the foreign key fail and nothing changes.
- **Audit.** `master_data.card.*`, `master_data.card_art.*`, `master_data.love_status.*`. `changed_fields` come from p1's `all_fields` (create) and `changed_fields` (update): alphabetical, map keys dotted (`meanings.single`), absent and `null` equal, card-art names `renderedWidth` / `renderedHeight`.
- **How a write is decided.** Each write is one anchored batch (p1): the main statement carries the precondition (unknown love-status key, art change while an art entry exists, art entry `art` equal to the card's), the audit row is inserted only when that statement changed one row, child rows and the daily bump are anchored on the audit row. When nothing was applied the store reads the facts and the same check (`master_data::card_rules`) names 404, 409 or 400; if no rule explains it the answer is 503.
- **Statement counts** (auth 2 included, happy path / failure path): probe included: card create 7/10, update 12/15, delete 7/10; art create 5/7, update 7/9, delete 5/7; love status create 6/8, update 8/10, delete 9/11. All far below the 50-query limit.
- **How to verify.** `cargo test -p backend-admin --lib -- card_rules:: validate::cards:: validate::card_art:: adapters::d1_master_data::cards:: adapters::d1_master_data::card_art:: adapters::d1_master_data::love_statuses::`, `cargo test -p backend-admin --test spec_002b cards::`, `make test-d1-write`.
- **Linked decisions.** D06, D09, D10 (not touched), D15, D16, battleground `docs/battlegrounds/SPEC-002b-p3-cards-art-love/01-precondition-guards/debate.md`.

## 4. Code standards (learned rules)
Append to section 4 of `docs/knowledges/code-standards.md`:

- `2026-11-27 SPEC-002b-p3-cards-art-love: A rule that no constraint enforces goes into the WHERE of the main statement (INSERT ... SELECT ... WHERE, UPDATE ... WHERE), never into a separate check statement. When the batch is not applied, the store reads the facts and runs the same pure check as before the write; a not-applied write that no rule explains is 503. Each such WHERE has an applied and a not-applied test on local D1 (enforced by: admin/tests/d1_write/cards.rs).`
- `2026-11-27 SPEC-002b-p3-cards-art-love: Store rules shared by the D1 and memory adapters live in one pure module (master_data::card_rules), called by both (enforced by: review only).`
- `2026-11-27 SPEC-002b-p3-cards-art-love: Route handler code added to a route file owned by another plan goes in a private writes module at the end of that file, so its use lines cannot collide (enforced by: review only).`

No new lint rule: clippy has none for these patterns.

## 5. Architecture update
No new library, binding, table, environment variable or migration. Do not edit any file in `docs/architectures/`: the architecture page `docs/architectures/admin-master-data.md` belongs to p5, which describes the anchored batches of all entities and links to the feature page of this plan.
