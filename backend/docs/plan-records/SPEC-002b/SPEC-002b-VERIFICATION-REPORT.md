# SPEC-002b verification report (verifier role, 2026-11-30)

Spec: `docs/specs/SPEC-002b-master-data-admin-write.md`. HEAD `ab6582b`; SPEC-002b code range `fc3458e..HEAD` (the SPEC-002a verified commit, 55 commits, 98 backend files). Local only: no [CLOUD] target, no `--remote`, no commit, no tracked-file edit (final `git status` shows only the pre-existing `M HANDOFF.md`, `M docs/plans/SPEC-002b-PLAN-AUDIT.md`, `?? docs/plans/.obsidian/`).

## Overall verdict: PASS

No blocking failure. Every command is green, every acceptance scenario maps to non-vacuous tests (scenario 22 and the public-read clause of scenario 21 are covered only indirectly, see section 3 and TODO-027), decisions D05-D16 are respected, and no OWASP A01-A10 issue was found. 11 non-blocking suggestions are listed, each tied to an existing TODO id or marked new.

## 1. Command results (lean env: DEBUG=0, INCREMENTAL=0)

| Command | Result |
| :-- | :-- |
| `cargo test --workspace --locked` | PASS, 344 passed, 0 failed, 76 ignored (D1 tests). admin lib 136, d1_write 1 (+65 ignored), spec_001 6, spec_002b 96, spec_002b_integration 14, client lib 20, client spec_001 5, spec_002a 13, seed scenarios 6, master-data 6, create-user 3, seed-build 5+3+3+7+20 (+10 ignored), client d1 (1 ignored). |
| `cargo fmt --all --check` | PASS, no output |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS, 0 warnings (re-run after `touch` of the lib roots to defeat the clippy cache: Checking admin/client, Finished) |
| `cargo clippy --workspace --exclude create-user --target wasm32-unknown-unknown --locked -- -D warnings` (the form in the task) | PASS (seed-build and d1-local also check for wasm32, so the extra exclusions are not needed here) |
| `cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --target wasm32-unknown-unknown --locked -- -D warnings` (HANDOFF form, the one in code-standards and CI) | PASS, 0 warnings |
| `make check` | PASS |
| `make test-d1` | PASS: d1_write 65 passed 0 failed (1078 s), client d1_master_data_sql 1 passed (28 s), seed-build d1 10 passed (138 s). All on real local D1 via `wrangler`. |
| `make smoke-local` | PASS, 70 ok, 0 FAIL, "all checks passed" |
| `make smoke-admin-local` | PASS, 375 ok, 0 FAIL, "all checks passed", final line "restore: local D1 matches the seeded state taken before the run" |

Real Workers under local `wrangler dev` against local D1 (the required "run the Worker locally" step):
- `smoke-local`: client Worker on 127.0.0.1:8788. Sections: migrate and seed local D1; four public GETs (`/v1/cards`, `/v1/daily-cards`, `/v1/card-art`, `/v1/reading-config`) without and with Origin; counts and types; errors (405 with Allow on a known path, 404 on an unknown path); `GET /health` Cache-Control (informational, 503 without R2).
- `smoke-admin-local`: admin Worker on 8789 plus client Worker on 8788 on the same state. A throwaway admin user with a random password piped on stdin is created, then login `POST /v1/auth/login`. Sections: 401 without a token; 405/404 (scenario B1); 413, CORS and Origin rules; admin reads (`GET /v1/admin/cards`, `/daily-cards`, `/card-art`, `/reading-config`: 200, no-store, counts, write shapes); round trip PUT-back for every read shape (scenarios 24, 26); cards POST/PUT/DELETE (7, 11, 12, 14, 19, 29); new card + art entry + daily entry create/update/delete order (14, 17, 19, 29); daily-metadata PUT; positions POST/PUT/DELETE; categories, situations (including category `love` -> 400, missing category -> 400), suggestions (server UUIDv4, client-chosen id -> 400) and the D10 category delete (15, 16, 18, 21); love statuses (20, 23, 409 on delete with texts); audit rows read back from D1 and compared; client Worker on the same state shows the admin changes (public daily lists the new love status, public uncategorized situation, public `situations.love`). No 403 (role `user` / inactive) and no 503 step in the smoke (TODO-035 already tracks that; both are covered on the host).
- Process check after all runs: no `wrangler` or `workerd` processes left; none were started by me beyond the two make targets and `make test-d1`, which stop their own. Disk free stayed 1.7 GB (target already built; no abort needed).

## 2. Mutation spot checks (all restored byte-identically, `git diff` shows no production change)

| Mutation | Test run | Result |
| :-- | :-- | :-- |
| `admin/src/middleware/security.rs:151` CORS methods reverted to `GET, POST, OPTIONS` (D16) | `cargo test -p backend-admin --lib` | RED: `routes::health::tests::preflight_allows_put_and_delete_for_allowed_origins_only` fails (135 pass, 1 fail) |
| Remove the path-key check (`&& false`) in `routes/categories.rs` only | spec_002b | stays green: the memory adapter (`memory_master_data/categories.rs:56`) and the D1 adapter repeat the check (defense in depth, not vacuity) |
| Remove the path-key check in both route and memory adapter (scenario 16) | spec_002b | RED: `scenario_16_put_with_another_category_key_is_400_and_the_old_key_stays` (95 pass, 1 fail) |
| `adapters/d1_master_data/categories.rs` `MOVE_SUGGESTIONS_SQL` no longer sets `category = NULL` (D10) | `d1_write -- --ignored scenario_21` on local D1 | RED: `scenario_21_deleting_work_writes_seven_audit_rows_and_uncategorizes_its_items` fails at the delete (FK error) |

## 3. Scenario to test map

Host tests (memory adapter through the real router, `admin/tests/spec_002b/`), D1 tests (real local D1, `admin/tests/d1_write/`, `make test-d1-write`), and smoke. `spec_002b_integration/traceability.rs::every_spec_002b_scenario_has_a_named_test` additionally forces a `fn scenario_<id>_` for all 22 ids (it checks names only; I read the tests below for content).

| Scenario | Host test (file) | D1 / other |
| :-- | :-- | :-- |
| 7 | `scenario_7_keyword_update_is_stored_audited_and_not_cached` (cards.rs:121): event_type, target_id, actor `u-admin`, changed_fields `["keyword"]`, no-store | `scenario_7_card_update_stores_keyword_and_audit_row` (d1_write/cards.rs:139) |
| 8, 9, 10 | `scenario_8/9/10_writes_*` (foundation.rs:132-142): all 25 write operations with body `{}` (so 401/403 proves auth runs before body parsing), snapshot and audit list unchanged; plus the read variants | `surface.rs` every operation 401 without token |
| 11 | `scenario_11_duplicate_card_id_is_409` (cards.rs:139) | `scenario_11_card_create_and_duplicate_id` (d1_write/cards.rs:183) |
| 12 | `scenario_12_invalid_card_payloads_are_400` (cards.rs:153): empty name, 2,001-char detail, unknown field, `https://evil.example/x.webp`, `\u0007`, sort_order 10,001, wrong type, blank keyword on PUT; each asserted with snapshot + audit unchanged | validator unit tests in `validate/text.rs` |
| 13 | `scenario_13_oversized_write_is_413_and_changes_nothing` (foundation.rs:147): exactly 65,537 bytes | enforced in middleware before any store (`security.rs:87-120`) |
| 14 | cards.rs:198 (art for `x-card`, `widowed` in meanings/details), daily.rs:190 and :204 (daily entry for `x-card`, `widowed` key even with null, count and version unchanged), situations.rs:73 (category `nope`) | d1_write/cards.rs:215 and :322 |
| 15 | `scenario_15_situation_with_category_love_is_400_and_changes_nothing` (situations.rs:54) | smoke (category love -> 400) |
| 16 | `scenario_16_put_with_another_category_key_is_400_and_the_old_key_stays` (categories.rs:169), mutation-confirmed red | smoke |
| 17 | `scenario_17_art_entry_must_match_its_card` (cards.rs:233) incl. card with `art: null` | d1_write/cards.rs:322 |
| 18 | categories.rs:198 (PUT) and :305 (DELETE) -> 404, nothing written | d1_write `deleting_a_missing_category_writes_nothing` |
| 19 | `scenario_19_card_with_dependents_is_409_until_they_are_deleted` (cards.rs:266) with art entry; the daily-entry variant is in D1 | d1_write/cards.rs:267 (daily entry + art entry, then 204) |
| 20 | `scenario_20_love_status_with_stored_text_is_409` (cards.rs:322) | smoke |
| 21 | `scenario_21_delete_work_moves_items_to_uncategorized_and_audits_each_moved_item` (categories.rs:217, synthetic category with 3+3, per-item audit order and metadata) | `scenario_21_deleting_work_writes_seven_audit_rows_and_uncategorizes_its_items` (d1_write/taxonomy/categories.rs:156, seeded `work`, 7 rows 1 delete + 6 updates, SQL metadata byte-equal to Rust metadata); mutation-confirmed red; smoke (public GET shows uncategorized) |
| 22 | none on host | `scenario_22_deleting_love_moves_love_suggestions_and_keeps_love_statuses_and_texts` (d1_write/taxonomy/categories.rs:246): 3 love suggestions to NULL, love statuses and all text tables unchanged, 4 audit rows, `love` can be created again. PARTIAL: no test reads the public `uncategorized_situations` (6 love situations) or `situations.love` after the real delete/re-create; the read model is covered by SPEC-002a scenario A1 (`apply_a1`). Already tracked: `TODO-027` |
| 23 | `scenario_23_new_love_status_reads_as_null_and_bumps_daily_version` (cards.rs:335) | d1_write/cards.rs:399; smoke |
| 24 | daily.rs:446, :458, :470, :494 (replace date, append, odd shapes, Bangkok midnight and year-end) | d1_write/daily.rs (13 tests) |
| 25 | cards.rs:397; `taxonomy/cross_cutting.rs:200` (every write, plus outage) | d1_write/cards.rs:521, taxonomy/cross_cutting.rs:146 (forced audit trigger on real D1) |
| 26 | cards.rs:421, categories.rs:135, situations.rs:149, suggestions.rs:149, positions.rs:118, daily.rs:353 | smoke round trip for every read shape |
| 29 | `scenario_29_art_change_while_art_entry_exists_is_409` (cards.rs:473): null and a new path | d1_write/cards.rs:239 |
| B1 | `scenario_b1_wrong_method_is_405_and_unknown_path_is_404` (foundation.rs:163) incl. Allow, envelope, no-store, nothing changed | `surface.rs` 405 with Allow on every known path, 404 on every unknown path, contract route table checked against `openapi.yaml` v0.3.0; smoke |

Also covered: 29 admin operations / 25 writes each succeed once with exactly one audit row (`surface.rs::all_25_write_operations_succeed_once_and_leave_no_residue`), no stub text in `admin/src` (`store_contract.rs`), CORS preflight for PUT/DELETE.

## 4. Decisions

| Decision | Respected | Evidence |
| :-- | :-- | :-- |
| D01-D04 (shared D1, RBAC, security layer) | Yes | `RequireAdmin` on all 29 handlers (grep: 29 `async fn` vs 29 `RequireAdmin(` in `master_data/routes/*.rs`); envelope and no-store unchanged |
| D05 10-min cache, errors and admin `no-store` | Yes | Public GETs unchanged in `client` (handlers untouched; client suites 13+6+5 green; smoke-local checks `max-age=600` on 200 only). Admin sets no `Cache-Control` in handlers; middleware adds `no-store` (`security.rs:128-129`) |
| D06 last write wins | Yes | No row version, no conditional update; audit still written |
| D07 seed unchanged | Yes | no migration or seed edit (`git diff --stat fc3458e..HEAD -- migrations seed` empty); smoke restores seeded state |
| D08 keys, Thai labels | Yes | Key patterns in `validate/text.rs:70-95`; Thai text round-trips in cards tests |
| D09 integrity (INVALID_REFERENCE, keys immutable, null love keys, art equals card art, daily bump, version suffix) | Yes | scenarios 14, 16, 17, 23, 24, 29 |
| D10 category delete moves, one audit row per moved item, love deletable | Yes | `delete_category_stmts` (6 statements, audit rows first, then moves, delete, own row); scenario 21/22; mutation red |
| D11 split / re-test through admin writes | Yes with one caveat | Scope matches. The "re-test the uncategorized read side end to end" part is only partial (scenario 22, TODO-027) |
| D12 405/404 rule | Yes | client unchanged and green; admin applies the same rule (D15) |
| D13 Workers Cache config | Yes | `client/wrangler.toml` not changed since SPEC-002a |
| D14 accept miss CPU | Not affected | no change to the client read path logic (shared crate refactor only; behavior suites green) |
| D15 contract v0.3.0 | Yes | `openapi.yaml` `version: 0.3.0`; `surface.rs::route_table_matches_contract_v0_3_0`; `GET /v1/admin/card-art` answers `{"cards": [...]}` (fix 04b, tested in foundation.rs); suggestion id PUT-back, optional `missing_fields`, limits in schemas |
| D16 shared crate + admin CORS PUT/DELETE | Yes | `master-data/` crate has no `worker` dep and no `#[event]`; `security.rs:151`; origins unchanged; mutation red |

## 5. Lint suppression and strictness (`fc3458e..HEAD`)

- `git diff fc3458e..HEAD` on `*.rs`, `*.toml`, scripts, Makefile: no added `#[allow]`, `#![allow]`, `#[expect]`, `deny`/`forbid`/`warn` lint attribute, clippy config, rustfmt config, `#[ignore]` without a reason (all D1 ignores carry the standard reason), `|| true`, or CI change (`../.github` unchanged). Workspace `Cargo.toml` change is only `members += master-data`. Makefile change only adds `test-d1-write` and `smoke-admin-local`.
- Existing suppressions in the tree are all pre-SPEC-002b: `admin/src/middleware/auth.rs:23 #[allow(clippy::result_large_err)]` (SPEC-001/Phase 0, with a comment; contradicts the "never `#[allow]`" line in code-standards, which only exempts the two `dead_code` test-support modules) and `client/tests/support/mod.rs:3`, `client/tests/seed_support/mod.rs:3` (documented exception).
- New `unsafe` in tests (not a lint suppression): no-op waker `unsafe { Waker::from_raw(...) }` copied into `admin/src/routes/health.rs:70`, `admin/src/master_data/extract.rs:78` (test modules) and `admin/tests/spec_002b/common.rs:63`. `surface.rs` already uses `Waker::noop()` (stable since 1.85, the workspace `rust-version`). Not blocking; extends `TODO-022`.
- New patterns are recorded in `docs/knowledges/code-standards.md` (sections for p1-p4 and the "SPEC-002b (admin write path)" block).

## 6. OWASP Top 10 on the SPEC-002b changes

| # | Verdict | Evidence |
| :-- | :-- | :-- |
| A01 Broken Access Control | PASS | All 29 master-data handlers take `RequireAdmin` first, so 401/403 precede body parsing and the store (`routes/mod.rs` header, `middleware/auth.rs:102` `Role::Admin`; inactive user -> 403 `auth.rs:77`). Tested for all 25 writes and 4 reads x (no token, `user`, inactive admin): foundation.rs:132-142 with an invalid body so ordering is proven; `surface.rs` 401 for every operation. Unknown path 404, wrong method 405 (deny by default). No IDOR concept (single-tenant master data). |
| A02 Cryptographic Failures | PASS | No secrets in source or scripts (grep). Smoke script generates a random password with `crypto.randomBytes`, pipes it on stdin, never prints it. No new crypto; audit ids are UUIDv4 in Rust and `randomblob` UUID-shaped in SQL (identifiers only). |
| A03 Injection | PASS | Every D1 statement is a `&'static str` with `?N` params bound through `D1Type` (`adapters/d1_master_data/stmt.rs:1-4`, `mod.rs:54-63` `bind`). The only `format!`/`replace` that renders values into SQL is `SqlParam::to_sql_literal` / `SqlStmt::to_literal_sql` (`stmt.rs:22-70`), documented and used only by the test harness `tests/d1_write/support.rs`; production calls `bind`. No `format!` with SQL in `adapters/d1_master_data` or `master_data`. Child text rows use `json_each(?N)` with a serialized map. Inputs validated by hand-written patterns (`validate/text.rs`), art paths forced to `^/cards/v3/[a-z0-9-]+\.webp$`. No HTML rendering. |
| A04 Insecure Design | PASS | One anchored atomic D1 batch per write: main statement, audit `WHERE changes() = 1` (`write.rs:146`), later statements anchored on the audit row, applied probe; rules not enforceable by constraints sit in the statement `WHERE`; FK without cascade; D10 delete atomic with per-item audit; daily bump inside the batch; forced-audit-failure tests prove rollback (scenario 25 on real D1). Last-write-wins is the accepted design (D06). |
| A05 Security Misconfiguration | PASS | CORS list explicit, never `*`; allowed methods extended only to PUT/DELETE (`security.rs:151`), origins unchanged; non-allowed Origin on POST/PUT/PATCH/DELETE -> 403 (`security.rs:78`); preflight from a bad origin -> 403 (tested). Writes use bearer tokens not cookies, so CSRF does not apply to them; cookie routes keep the CSRF header check. `no-store` + `nosniff` on every admin master-data and error response. Dev-only values stay in `.dev.vars`/`[vars]` dev. |
| A06 Vulnerable Components | PASS (cargo-audit not run) | `Cargo.lock` diff adds only the workspace crate `backend-master-data` (serde, serde_json already present) and a workspace dev-dependency edge `admin -> d1-local`; no third-party crate added or version changed. `cargo audit` is not installed, so no CVE scan was run (tracked by TODO-006 item 5). |
| A07 Authentication Failures | PASS | No auth code changed (JWT verify, issuer/audience, expiry, inactive-user session revoke are SPEC-001). Master-data routes reuse it; token expiry exercised by the daily tests that need a long-lived test token. |
| A08 Software and Data Integrity | PASS | Every write type has `#[serde(deny_unknown_fields)]` (16 occurrences in `model.rs`), wrong types and bad JSON -> 400 `VALIDATION_FAILED` via `MasterJson` (`extract.rs`), wrong content type -> 400. Body cap `MAX_BODY_BYTES=65536` (wrangler vars, default in config) enforced on Content-Length and on the buffered body (`security.rs:87-120`), 413 tested at 65,537 bytes. serde_json recursion limit applies. Only residual: collection record counts and the ignored `missing_fields` size are bounded by the body cap only (TODO-026). |
| A09 Logging and Monitoring | PASS | One audit row per write: actor user id, `master_data.<entity>.<action>`, target key, metadata `{entity,key,action,changed_fields}` with field names only, never values (`write.rs:96-144`; asserted in `write.rs` unit test and the smoke audit comparison). No email, IP or token in audit rows. 5xx detail goes only to `console_error!` with request id (`error.rs:187-192`); the response carries a fixed message (`error.rs:130`: "Required service dependency is unavailable.", tested "simulated" not in body); validation messages name field and rule, not the submitted value (extract.rs test). Denied requests are logged as in SPEC-001. |
| A10 SSRF | PASS | The write path makes no outbound requests; the only URL-like field (`art`) is a relative path validated by pattern, and a full URL is rejected (scenario 12). |

Error responses: all `AppError` constructors use fixed public messages (`error.rs:66-190`); D1 SQLite text only reaches the log (`error_map.rs:48-52`).

## 7. Blocking failures

None.

## 8. Non-blocking suggestions (proto-spec candidates)

1. Public read-through check of scenarios 21 and 22 after the real production delete: already `TODO-027` (do not duplicate). Suggested scope when graduated: in `make smoke-admin-local`, delete the seeded category `love` (and `work`) on the throwaway state, read `/v1/reading-config` from the client Worker and assert `uncategorized_situations` (6 love-derived, then the work ones), then re-create `love` and assert `situations.love`; the smoke currently only does this with a synthetic category.
2. 403 and 503 in the smoke script: already `TODO-035`.
3. `cargo audit` on CI / local: already `TODO-006` item 5; this run could not scan (not installed).
4. Record-count and `missing_fields` bounds: already `TODO-026`.
5. Extend `TODO-022` (replace the `unsafe` no-op waker with `Waker::noop()`) to cover the three copies SPEC-002b added (`admin/src/routes/health.rs:70`, `admin/src/master_data/extract.rs:78`, `admin/tests/spec_002b/common.rs:63`) and the older `admin/src/auth/password.rs:185`, `admin/tests/spec_001_scenarios.rs:30`, `client/src/security/turnstile.rs:189`, `client/tests/spec_001_scenarios.rs:32`. Right now `TODO-022` names only `client/tests/support`. NEW wording only (edit of an existing item).
6. NEW: `admin/src/middleware/auth.rs:23 #[allow(clippy::result_large_err)]` contradicts code-standards section 3 ("never `#[allow]` ... the one documented exception is dead_code"). Either box the rejection (`Result<_, Box<Response>>`) or add it to the documented exceptions. Pre-existing (SPEC-001), noted in `TODO-006` history only.
7. NEW: `master_data::extract::ensure_path_key` is only used by its own tests; the handlers and both adapters repeat the comparison inline (cards `routes/cards.rs`, `categories.rs:36`, `memory_master_data/categories.rs:56`, D1 `update_category`). Use one helper (or delete the dead one and fix the doc comment in `store.rs:3`), and add a route-level mutation test so each layer is proven by itself.
8. NEW: the 136 step checkboxes inside the plan task files (`docs/plans/SPEC-002b-p*/0N_*.md`) were never ticked (only the overviews were). Decide whether executors should tick them; the HANDOFF moves of the plan folders will archive them as is.
9. NEW (small): `scenario_13` proves the 413 only through `POST /v1/admin/cards` with a JSON string body; add one 413 case per method (PUT) and a chunked body without `Content-Length` to lock the second cap path (`axum::body::to_bytes` branch, `security.rs:106`).
10. `make test-d1` takes about 21 minutes (d1_write 1078 s: one `wrangler d1` process per test at `--test-threads=1`). Consider batching fixtures per module or a CI timeout note. Related: `TODO-034` (harness statement splitting), `TODO-038` (CI job for the admin smoke); NEW only for the runtime part.
11. NEW (docs): `scripts/smoke-admin-master-data.sh` kills Workers by `pkill -f "wrangler dev --ip 127.0.0.1 --port N"`; fine locally, but note in `docs/deployment.md` that it must not run on a shared machine that has an unrelated `wrangler dev` on 8788/8789.

Gate logs were kept outside the repo. Outcome: PASS; plans archived to `docs/plan-records/` on 2026-11-30.
