# Code Standards (Living)

> One way of writing code in this project, enforced by tools. Agents follow this file; the first plan creates the toolchain if it is missing (guardrail 05). Prefer adding a lint rule over adding prose.

## 1. Stack & Toolchain
| Stack | Linter / formatter | Type check | Check command |
| :--- | :--- | :--- | :--- |
| Rust (stable in CI, 1.100 locally), `worker` 0.8.7, axum 0.8, edition 2021 | `rustfmt`, `clippy` with `-D warnings` | `cargo check` for wasm32 | `make check` (see the command set below) |

The command set. All of these block the build in CI:

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings`
- `make check`
- `cargo test --workspace --locked`

On the 8 GB Mac, run commands with the lean environment:

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 2. Test Harness
- Runner: `cargo test`; command: `cargo test --workspace --locked`.
- Host tests use in-memory adapters (`MemoryClientStore`, `tower::ServiceExt::oneshot`).
- SQL tests run through `make test-d1` with the `tools/d1-local` crate (see `features/master-data.md`).
- Admin master-data SQL runs through `make test-d1-write` (real local D1, `admin/tests/d1_write/`). `make test-d1` depends on it, next to `make test-d1-read`.
- Layout: unit tests sit next to the code, integration tests in `<crate>/tests/`. The D1 tests of `seed-build` are in `tools/seed-build/tests/d1/`.

## 3. Conventions
- Host-only tools live in `tools/<name>` and are excluded from the wasm32 commands (`create-user`, `seed-build`, `d1-local`).
- CLI arguments use the `--key=value` form, as in `create-user` and `seed-build`.
- Tool errors are `Result<_, String>` printed with the tool name, followed by exit code 1.
- Never use `#[allow]` or other lint suppression in production code, and never to get past a new lint. A lint is fixed in the code. The one documented exception is a module-level `#![allow(dead_code)]` with a reason comment in test-support modules that several test binaries of one crate share (`client/tests/support/`, `client/tests/seed_support/`, plan p2).
- Migrations are DDL only. `tools/seed-build/tests/migrations_ddl_only.rs` enforces this.
- Seed data changes go through `seed/*.json` and `seed-build`.

## 4. Learned Rules
> Added by each plan's documentation task. Note whether a lint rule now enforces it.
- 2026-11-26 SPEC-002a-p1-schema-seed: Write `format!` arguments inline (`{name}`). Clippy's `uninlined_format_args` rejects positional identifiers (enforced by: clippy).
- 2026-11-26 SPEC-002a-p1-schema-seed: Test helpers shared by test binaries of different crates live in a dev-only crate (`tools/d1-local`). Helpers used by several modules of one test binary live in that binary (`tests/d1/main.rs` plus modules), so no `dead_code` allowance is needed (enforced by: review only).
- 2026-11-26 SPEC-002a-p1-schema-seed: D1 tests are `#[ignore = "needs npx wrangler and local D1; run with make test-d1"]` (enforced by: review only).
- 2026-11-26 SPEC-002a-p1-schema-seed: The seed upsert is always `ON CONFLICT(<pk>) DO UPDATE`, never `INSERT OR REPLACE`. REPLACE deletes the row first, which fails on foreign keys and loses rows that are not in the seed (enforced by: `tools/seed-build/tests/d1/seed.rs`).
- 2026-11-27 SPEC-002b-p1-foundation-read: Code shared by both Workers lives in `master-data/` (no `worker` dependency). A Worker crate never depends on the other Worker crate, because each exports `#[event(fetch)]` (enforced by: review only).
- 2026-11-27 SPEC-002b-p1-foundation-read: A trait implemented by entity files across plans has one `impl` per adapter that delegates to free functions in the entity files. Entity plans replace function bodies, never the trait impl (enforced by: review only).
- 2026-11-27 SPEC-002b-p1-foundation-read: Admin write batches follow the anchored-batch rule. D1 tests prove "nothing changed" with `support::snapshot`, which includes `audit_events` (enforced by: review only).
- 2026-11-27 SPEC-002b-p1-foundation-read: Format D1 errors through `D1Error::cause()` or the `Display` of `worker::Error`, never a bare `D1Error` with `{}`, which throws in wasm (enforced by: review only).
- 2026-11-27 SPEC-002b-p2-taxonomy-writes: A missing key changes no row, so p1's anchored audit insert (`WHERE changes() = 1`) writes no audit row; 404 comes from the applied probe (enforced by: `admin/tests/d1_write/taxonomy/`).
- 2026-11-27 SPEC-002b-p2-taxonomy-writes: Audit metadata built in SQL (`json_object`) must stay byte-identical to `AuditSpec::metadata_json()`; a D1 test compares both for every SQL-built row (enforced by: `scenario_21_deleting_work_writes_seven_audit_rows_and_uncategorizes_its_items`).
- 2026-11-27 SPEC-002b-p2-taxonomy-writes: Entity plans reuse p1's `all_fields` and `changed_fields` for audit field lists and add no private diff module (enforced by: review only).
- 2026-11-27 SPEC-002b-p2-taxonomy-writes: Per-topic test modules live in `tests/<binary>/<topic>/<entity>.rs` under the topic file, so plans that run in parallel never edit the same test file (enforced by: review only).
- 2026-11-27 SPEC-002b-p3-cards-art-love: A rule that no constraint enforces goes into the WHERE of the main statement (INSERT ... SELECT ... WHERE, UPDATE ... WHERE), never into a separate check statement. When the batch is not applied, the store reads the facts and runs the same pure check as before the write; a not-applied write that no rule explains is 503. Each such WHERE has an applied and a not-applied test on local D1 (enforced by: admin/tests/d1_write/cards.rs).
- 2026-11-27 SPEC-002b-p3-cards-art-love: Store rules shared by the D1 and memory adapters live in one pure module (master_data::card_rules), called by both (enforced by: review only).
- 2026-11-27 SPEC-002b-p3-cards-art-love: Route handler code added to a route file owned by another plan goes in a private writes module at the end of that file, so its use lines cannot collide (enforced by: review only).

## Patterns from SPEC-002a (client read path)

- A port returns unsorted typed rows. Ordering and response shaping live in one pure module (`client/src/master_data.rs`) shared by the D1 and memory adapters.
- D1 statements are static `SELECT`s that return one `row_json` TEXT column built with `json_object`, parsed with serde_json into typed rows. Booleans use `sql_bool`. `"key"` is quoted.
- Every D1 call in an `async_trait` method goes through one `SendFuture::new(async move { ... })` block.
- Every adapter SQL constant is exercised against real local D1 (SQLite) in `make test-d1`, through the production parse and assembly functions, by `client/tests/d1_master_data_sql.rs`, which uses the shared `tools/d1-local` harness. `tools/seed-build` does not depend on `client`.
- Public cacheable responses set `Cache-Control` and `Vary: Origin` in the handler, and only on `200`. Errors use `ClientError::into_response_with_request_id` (`no-store`).
- Test helpers shared by several files under `client/tests/` live in a `support`-style module with a module-level `#![allow(dead_code)]` and a comment giving the reason (each test file is its own crate). This is the documented exception to the no-`#[allow]` rule in the Conventions section above.

No new lint rule: clippy has no rule for these patterns.

## Patterns from SPEC-002b p4 (daily writes)

- A write is read batch, pure plan, one anchored write batch. The plan functions return static SQL statements and the response record and do no I/O, so host tests and the real-D1 tests (`admin/tests/d1_write/`) run the production code (enforced by: review only).
- Integer and boolean parameters of a write statement go through `CAST(?N AS INTEGER)` (enforced by: `admin/tests/d1_write/daily.rs`, `typeof` checks).
- Child text rows are written with `DELETE` plus `INSERT ... SELECT ... FROM json_each(?N) WHERE value IS NOT NULL`, never one statement per key (enforced by: `admin/tests/d1_write/daily.rs`).
- Audit `changed_fields` hold field names only, produced by the pure functions in `admin/src/master_data/daily_diff.rs` for both adapters (enforced by: unit and scenario tests).
- A real-D1 test renders `?N` parameters with a token scan, not string replace (enforced by: review only).

No new lint rule: clippy has no rule for these patterns.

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
