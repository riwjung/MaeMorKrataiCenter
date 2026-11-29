# Project Handoff & Session State (`HANDOFF.md`)

> **Role & Purpose**: This document preserves cross-session continuity between human developers and autonomous AI agents.
> **Rule for Incoming Agents**: Always read this file at the start of a session to understand current status, what has been completed, in-flight work, and immediate next steps. Update this file before concluding your session.

One handoff for the whole `backend/` workspace (`client` and `admin` Workers). Until 2026-11-24 each service kept its own file; that history is condensed in section 7.

---

## 1. Executive Summary & Progress

- **Project Status**: `EXECUTED (SPEC-002b all 39 tasks of plans p1 to p5 done 2026-11-29, local gate green; next: /gb-verify, then the owner's staging steps)` · SPEC-002a verified and deployed to staging 2026-11-26 (admin `7de18622`, client `691103c7`); D13 checks pass; miss CPU above the 10 ms target, accepted for now (D14)
- **Last Updated**: 2026-11-29
- **Owner**: the project owner, alone since 2026-11-24 (frontend and backend). The scaffold was built by a friend who has stopped.
- **Active Session Agent**: Developer + Claude Code
- **Progress Snapshot**: Both Workers exist; 98 tests pass (11 more D1 tests behind `make test-d1`) and both build for wasm32 on the owner's Mac (2026-11-26). `admin` has complete auth (SPEC-001). `client` now also serves the four public master-data GETs from D1 (SPEC-002a, local only until the owner deploys). Staging runs on `*.workers.dev` with D1 (no R2 yet) and still holds the pre-SPEC-002a code, schema and no seed; prod is not deployed and there is no custom domain.

### Milestone Checklist
- [x] SPEC-001 infra scaffold, both services, verified and OWASP-audited (2026-11-16)
- [x] `backend-client` + `backend-admin` merged into one `backend/` workspace (2026-11-20)
- [x] Cloudflare deploy prep: Makefile targets, `backend-ci` and manual `backend-deploy` workflows, `docs/deployment.md` (2026-11-20)
- [x] SPEC-002 master data approved, Spectre audit passed in 3 rounds; API contracts v0.2.0 drafted (2026-11-21)
- [x] Phase 0: local toolchain, `make test` / `make check`, rustfmt + clippy clean (CI now blocking), docs updated for solo ownership, one HANDOFF/TODO (2026-11-24, awaiting commit)
- [x] First staging deploy on `*.workers.dev` (2026-11-25): login, `/v1/me`, JWKS and refresh rotation verified live; `/health` 503 until R2 is enabled
- [x] SPEC-002a master data schema, seed and public read API implemented, verified and OWASP-audited (2026-11-26); staging migrate, seed and deploy pending (owner steps below)
- [ ] SPEC-002b admin write, then the frontend reading master data from the API
- [ ] 3+1 reading engine (`TODO-003`)

---

## 2. What We Have in Current (Current State)

- **Working Components**:
  - `admin/`: email + password login (PBKDF2-SHA256 100k + pepper), ES256 access JWT (15 min), HttpOnly refresh cookie (7 days) with rotation and replay detection (family revoke), RBAC `owner > admin > user`, `/v1/me`, owner-only key rotation, `/.well-known/jwks.json`, audit events, CORS/CSRF/rate-limit/body-cap middleware, error envelope.
  - `client/`: security pipeline (request id, CORS, 60 req/min per path+IP, 32 KB body cap), `GET /health`, and four public master-data GETs (`/v1/cards`, `/v1/daily-cards`, `/v1/card-art`, `/v1/reading-config`; contract `../docs/api/client/openapi.yaml` v0.2.1) read from D1 through a read-only `MasterDataPort` and static `SELECT` statements; `Cache-Control: public, max-age=600` only on 200 (D05); `405` with `Allow` on a known path, `404` on an unknown path, errors `no-store` (D12); Workers Cache enabled in `client/wrangler.toml` for dev, staging and prod (D13, no purge). Turnstile guard and JWKS verifier exist but no route uses them yet.
  - `migrations/0001_init_auth.sql`: `users`, `sessions`, `jwks_keys`, `audit_events`. Applied through the admin Worker's D1 binding.
  - `migrations/0002_master_data.sql`: 12 master-data tables (DDL only, foreign keys without cascade, nullable `category`).
  - `seed/*.json` + `tools/seed-build` (validates, renders 1,669 upserts) + `make seed-local` / `seed-staging` / `seed-prod` ([CLOUD], confirm first). `tools/d1-local` is the dev-only local-D1 test harness behind `make test-d1`.
  - `master-data/` (`backend-master-data`, SPEC-002b p1 task 01): shared master-data rows, SQL consts, parse and order helpers used by `client` (and later `admin`).
  - `tools/create-user`: creates a user via `wrangler d1 execute` (password prompted, min 12 chars).
- **Architecture & Tech Stack**:
  - Core Stack: Rust (workers-rs 0.8.5 + axum 0.8) compiled to `wasm32-unknown-unknown`, one crate per Worker.
  - Database / Storage: Cloudflare D1 shared by both Workers (one per env); R2 `PUBLIC_ASSETS` (both) and `PRIVATE_STORAGE` (admin only).
  - Pattern: ports (`ports.rs` traits) + adapters (`adapters/worker_env.rs` real, `adapters/memory.rs` for tests).
- **Verification Status**:
  - Tests (2026-11-26, Rust 1.100): `cargo test --workspace --locked` 98 passed, 0 failed, 11 ignored (D1 tests): admin 7 lib + 6 scenarios, client 20 lib + 5 SPEC-001 + 13 SPEC-002a + 6 seed scenarios (+1 ignored D1 SQL), create-user 3, seed-build 5 lib + 3 main + 3 migrations + 7 seed files + 20 validation (+10 ignored D1). `make test-d1` 11 passed on real local D1. `make smoke-local` 70 checks ok on the real client Worker under `wrangler dev`. `make check` (wasm32) clean.
  - Host tests use the pure-Rust PBKDF2 path and the in-memory store, so they cannot catch wasm-only or D1-only bugs. Run the local Worker (`make dev-admin`) and the login/refresh smoke test before deploying.
  - Security Audit: `PASSED` (OWASP A01–A10, both services, 2026-11-16; SPEC-002a plans p1 and p2, 2026-11-26: [`docs/plan-records/SPEC-002a-p1-schema-seed/security-audit.md`](docs/plan-records/SPEC-002a-p1-schema-seed/security-audit.md), [`docs/plan-records/SPEC-002a-p2-public-read/security-audit.md`](docs/plan-records/SPEC-002a-p2-public-read/security-audit.md)).
  - Rustfmt / clippy: clean on host (`--all-targets`) and wasm32 (`--exclude create-user --exclude seed-build --exclude d1-local`) with `-D warnings`; blocking in CI since 2026-11-24.

---

## 3. Active In-Flight Work

- **Active Spec**: [`SPEC-002b`](docs/specs/SPEC-002b-master-data-admin-write.md) (`APPROVED`, `PASSED`, `complex`; amended by D15 2026-11-26). SPEC-002a is `COMPLETED` (2026-11-26).
- **Active Plan**: SPEC-002b plans written and audited 2026-11-27 (verdict ALIGNED, see [`SPEC-002b-PLAN-AUDIT`](docs/plans/SPEC-002b-PLAN-AUDIT.md); estimate in [`SPEC-002b-ESTIMATE`](docs/plans/SPEC-002b-ESTIMATE.md)): `SPEC-002b-p1-foundation-read` (9 tasks), `-p2-taxonomy-writes` (8), `-p3-cards-art-love` (8), `-p4-daily-writes` (6), `-p5-integration-docs` (6). Execute strictly in order p1, p2, p3, p4, p5 and, inside a plan, task 01 upward, one fresh executor per task (p3 and p4 both edit `master_data/mod.rs`). Progress (2026-11-29): p1 `01_SHARED_CRATE` done (shared crate `master-data/` = `backend-master-data`, client re-exports it; client tests, `make test-d1-read`, `make smoke-local`, `make check` green); p1 `02_ERRORS_405_CORS` done (admin 405/404 fallbacks, contract error constructors, CORS PUT/DELETE); p1 `03_MODEL_VALIDATION` done (admin write model types, Validate trait, text validators, contract-limit drift test; admin lib 28 tests); p1 `04_WRITE_ENGINE` done (write engine, audit statement, changed fields, Bangkok date, D1 statement helpers, error map, daily bump; admin lib 45 tests: the p1 overview's running total omits the 7 pre-existing admin lib tests, and the task's red command passes two cargo filters, so the executor used one); p1 `05_STORE_PORTS` done (MasterDataStore port, MasterJson extractor, D1 and memory adapter skeletons with entity stubs, AppPorts wiring; admin lib 54 tests); p1 `06_ADMIN_READS` done (admin read assembly, the four admin GETs, master-data route tree; admin lib 59 tests); p1 `07_SCENARIO_HARNESS` done (admin tests/spec_002b harness, scenarios 8/9/10 reads, 13, B1, 503, preflight: 8 passed, 3 write auth scenarios ignored until p5 task 01); p1 `08_D1_WRITE_HARNESS` done (admin tests/d1_write on real local D1, `make test-d1-write` 6 passed, part of `make test-d1`); p1 `09_DOCUMENTATION` done, plan p1 complete (feature doc master-data-admin.md, tech-stack.md workspace crates, code-standards rules; workspace 164 passed, 0 failed, 20 ignored); p2 `01_SHARED_VALIDATION_AND_DIFF` done (Validate for the five taxonomy write types; admin lib 64 tests); p2 `02_CATEGORIES_CREATE_UPDATE` done after 3 plan fixes (category POST/PUT on D1 and memory, routes, spec_002b 15 passed + 3 ignored, d1_write categories 5 passed); p2 `03_SITUATIONS` done (situation POST/PUT/DELETE; spec_002b 28 passed + 3 ignored, d1_write situations 9 passed); p2 `04_SUGGESTIONS` done (suggestion POST with server UUIDv4, PUT, DELETE; spec_002b 40 passed + 3 ignored, d1_write suggestions 9 passed); p2 `05_POSITIONS` done (position POST/PUT/DELETE; spec_002b 49 passed + 3 ignored, d1_write positions 7 passed); p2 `06_CATEGORY_DELETE_D10` done after 1 test fix in the plan (category DELETE with the D10 batch, one audit row per moved item; spec_002b 52 passed + 3 ignored, d1_write categories 10 passed); p2 `07_CROSS_CUTTING_TESTS` done (taxonomy auth matrix, 405/404, 413, 503 atomicity, round trip, statement budget; spec_002b 57 passed + 3 ignored; `make test-d1-write` 42 passed); p2 `08_DOCUMENTATION` done, plan p2 complete (feature doc master-data-admin-taxonomy-writes.md, 4 code-standards rules); p3 `01_CARD_RULES_AND_VALIDATION` done (card, art entry and love-status rules and Validate impls; admin lib 84 tests); p3 `02_CARD_STORE` done (card writes in D1 and memory adapters; admin lib 90 tests); p3 `03_CARD_ART_STORE` done (art entry writes in both adapters; admin lib 93 tests); p3 `04_LOVE_STATUS_STORE` done (love-status writes with NULL-row cleanup and daily bump; admin lib 96 tests); p3 `04b_ADMIN_READ_CONTRACT_FIX` done (`GET /v1/admin/card-art` now answers `{"cards": [...]}` per contract); p3 `05_SCENARIO_TESTS` done at red as planned (13 host scenario tests in spec_002b cards.rs fail at their first write, 405/404, until p3 06 adds the routes); p3 `06_ROUTES` done (nine card, card-art and love-status write routes; task 05 green; spec_002b 70 passed + 3 ignored); p3 `07_D1_WRITE_TESTS` done (10 card, art and love-status tests on real local D1; `make test-d1-write` 52 passed); p3 `08_DOCUMENTATION` done, plan p3 complete (feature doc master-data-admin-cards-art-love.md, 3 code-standards rules); p4 `01_DAILY_RULES` done (daily validation and pure rules; admin lib 113 tests); p4 `02_D1_DAILY_STATEMENTS` done after 1 plan fix (daily SQL, read/write plans, parsers, D1 daily methods; admin lib 126 tests); p4 `03_MEMORY_DAILY_ADAPTER` done (memory daily writes on the same rules; admin lib 136 tests); p4 `04_DAILY_ROUTES_AND_SCENARIOS` done after 1 plan fix (daily-card and daily-metadata write routes, 23 host scenarios; spec_002b 93 passed + 3 ignored); p4 `05_D1_DAILY_SQL_TESTS` done (13 daily tests on real local D1; `make test-d1-write` 65 passed); p4 `06_DOCUMENTATION` done, plan p4 complete (feature doc master-data-admin-daily.md, code-standards p4 patterns); p5 `01_TRAIT_DEFAULTS_REMOVAL` done (`store::not_implemented` deleted, write auth scenarios 8/9/10 enabled; spec_002b 96 passed, 0 ignored; spec_002b_integration 3 passed); p5 `02_FULL_SURFACE_TEST` done (surface.rs: contract route table, 405/401/404 on every path, 29 operations, 25 writes with 25 audit rows; spec_002b_integration 11 passed); p5 `03_SCENARIO_TRACEABILITY_TEST` done (every scenario 7-26, 29, B1 has a scenario_<id>_ test; spec_002b_integration 13 passed); p5 `04_ADMIN_SMOKE_SCRIPT` done (`make smoke-admin-local`: 375 checks ok on the real admin and client Workers under local wrangler dev, 38 audit rows, local D1 restored afterwards; red by mutation caught); p5 `05_VERIFICATION_RUN` done (full local gate green: workspace 343 passed 0 failed 76 ignored, make test-d1 green, smoke-local 70 ok, smoke-admin-local 375 ok; evidence in p5 verification-evidence.md); p5 `06_DOCUMENTATION` done, plan p5 complete; all 39 tasks done. Final gate 2026-11-29: `make test` 344 passed 0 failed 76 ignored, `make check` clean, fmt and clippy clean. Next: /gb-verify. The plans were not compiled; a compile or clippy error found by an executor is a plan defect to report, not to patch. Proto-spec candidates of the plans are `TODO-023` to `TODO-039`. SPEC-002a plans are archived in `docs/plan-records/`.
- **Deviations**: 2026-11-29 p2 task 02 stopped at red (plan defect: step 1 replaced the D1 `categories.rs` with only tests, deleting p1's stubs that `mod.rs` still calls; step 2 had no `delete_category`). Resolution agent fixed the plan: entity files keep p1's stubs at red, `delete_category` stubs stay until p2 task 06; the same defect was fixed in p2 03/04/05, p3 02/03/04, and p4 02 (duplicate stubs). Plan-only change, no owner decision. Re-run then stopped at clippy: the memory `categories.rs` and `positions.rs` blocks imported `MasterState` without using it; plan lines changed to `use super::MemoryMasterData;` (scan of p2 to p4 found no other unused `super` import). Third run stopped at clippy again: the p2 test `Harness.mem` field is dead code until task 07; removed from task 02's harness and task 07 now uses `h.store.master_data` for the fault hooks. p2 task 06 stopped at D1 green: the scenario 21 D1 test checked every audit id for UUID shape although the category's own row uses the passed `"audit-1"`; the test now checks the six moved-item ids for UUID shape and the seventh equals `audit-1` (test-only). p2 task 08 (docs) stopped before writing: its doc text said audit `changed_fields` are in declaration order; the code (p1 `all_fields`, serde_json without `preserve_order`) and tests use alphabetical order; sentence corrected. p3 task 05 stopped at red: p1's `GET /v1/admin/card-art` returned a bare array, but contract v0.3.0 (D15) says `CardArtManifest` `{"cards": [...]}`; the other three admin GETs match. Resolution: new corrective task p3 `04b_ADMIN_READ_CONTRACT_FIX` (route wraps the Vec, p1 test and doc fixed), inserted before p3 05; total now 39 tasks. p3 task 07 stopped at compile: `db.snapshot(MASTER_TABLES)` passed the `[&str; 13]` const where `&[&str]` is expected; changed to `&MASTER_TABLES` in p3 07 and p4 05. p4 task 02 stopped at clippy (`int_plus_one` on a test assertion `2 + worst + 1 <= 12`); rewritten as the equivalent `2 + worst < 12`. p4 task 04 stopped after red: 8 daily tests set the store clock to 2026/2027 while p1's test tokens expire at 1_700_000_900, so they got 401; resolution (test-only): `TestApp::admin_token_until(exp)` in `common.rs`, the daily tests use a token valid until 1_900_000_000; production auth unchanged.
- **Current Task In-Flight**: None
- **Active Battleground**: None

---

## 4. Leftovers, Blockers & Next Steps

### Immediate Next Steps (For Next Agent / Developer)
Owner steps for SPEC-002a (each needs the owner's approval; agents never run `[CLOUD]` targets):
1. [x] **Decided 2026-11-26 (D14): accept for now and watch (`TODO-020`).** CPU of a cache miss: Staging 2026-11-26, 140 cache-busting requests via `wrangler tail`: `/v1/cards` p50 9 ms, p90 33 ms, p99 45 ms; `/v1/daily-cards` p50 10 ms, p90 20 ms, p99 41 ms; `/v1/card-art` p99 12 ms; `/v1/reading-config` p99 17 ms. All 140 `ok`, no exception, no error 1102, but p99 is above the 10 ms Free-plan target. Hits (most traffic, D13) use no CPU. Revisit before the production frontend reads the API or on the first error 1102: `TODO-018` (spec change) or Workers Paid.
2. [x] Done 2026-11-26: ruleset `main-ci` (active, default branch) requires `check-and-test` and `d1-tests`, blocks deletion and force pushes; Repository admin is on the bypass list, so the owner's direct pushes still land (GitHub logs "Bypassed rule violations"), while PRs must pass both checks. `backend-ci` has path filters, so a frontend-only PR waits on checks that never run; merge it as admin or add a skip job before relying on PRs.
3. [x] Done 2026-11-26: push (`0d847ca`), CI green (both jobs), `cf-dry-run`, `migrate-staging` (`0002`), `seed-staging` (1,669 statements in one `--file`; counts 78/74/78/22 null/12/4), `deploy-staging`. D13 checklist: second GET is `cf-cache-status: HIT` for all four (incl. 355 KB daily-cards, 252 KB cards) with the same `x-request-id`; `age` counts up (24 s observed), so total staleness stays within D05's 10 minutes and the 20-minute question is moot; per-Origin variants are separate (allowed origins get their own `Access-Control-Allow-Origin`, others none); 405/404 have no cache entry, 404 and `/health` 503 show `BYPASS`, all `no-store`.

4. [ ] Enable R2 on the Cloudflare account (needs a payment method; free tier), create the staging buckets, restore the commented `r2_buckets` blocks in both `wrangler.toml`, redeploy. `/health` should then return 200.
5. [ ] Replace the Turnstile always-pass test secret on staging client with a real widget secret before any route uses Turnstile.
6. [ ] `gb-execute` SPEC-002b (admin write), plans p1 to p5 in order (planned and audited 2026-11-27). Admin contract review done 2026-11-26 (D15, v0.3.0). The frontend switch (outside the spec, D11) is live on the staging frontend since 2026-11-26 (`7b65334`, auto-deployed by Cloudflare from `main`): `https://mmk-frontend-client.maemorkratai.workers.dev` reads master data from the staging API with the bundled JSON as fallback (`<html data-master-data="api">` verified in headless Chrome); Vercel production still uses the bundled JSON; its 3-card result box that reads `source_message` / `source_line` must be removed or hidden (D12).
7. [ ] Then the 3+1 reading engine (`TODO-003`).

### Leftovers & Technical Nuances
- **Leftover Tasks**: `TODO-006` items 2–5 (HTTPS URL guard, redacted security logs, login timing parity, `cargo-audit`). SPEC-002a follow-ups: `TODO-015` to `TODO-022`; SPEC-002b plan candidates: `TODO-023` to `TODO-039` (see TODO.md).
- **Known Blockers / Warnings**:
  - Staging: D1 `maemorkratai-db-staging` (`f920237f-…`, APAC); Workers `https://maemorkratai-backend-admin-staging.maemorkratai.workers.dev` and `https://maemorkratai-backend-client-staging.maemorkratai.workers.dev`. `JWT_ISSUER` / `JWKS_URL` point at the admin workers.dev URL. Secrets are set; the owner keeps the generated values (pepper, KEK, owner password) in a private file outside the repo.
  - Staging has no R2 bindings (R2 not enabled on the account); the blocks are commented in both `wrangler.toml`.
  - Prod: `database_id` is still a placeholder and its vars still assume `*.maemorkratai.com`.
  - Deploy admin before client: admin publishes the JWKS the client verifies against.
  - The owner's Mac is low on disk. A lean local build keeps `target/` near 0.6 GB: `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0`. `cargo clean` frees it. `worker-build` must stay on 0.8 (`cargo install worker-build@^0.8 --locked`) while the crate is `worker` 0.8; 0.9 refuses to build. Installed on the owner's Mac 2026-11-25; both Worker bundles build.
  - `/gb-plan`, `/gb-execute`, `/gb-verify` are Claude Code skills in `.claude/skills/` that wrap `.gb-sdlc/workflows/02`–`04` and the presets in `.gb-sdlc/agents/` (written for Gemini). `.gb-sdlc/config.yaml` now has the `models:` block the rules referred to.
  - Ingestion scope undecided (`TODO-014`).

---

## 5. Proto-Specs & Deferred Ideas

- See [TODO.md](./TODO.md). One register for both services since 2026-11-24; its section 0 maps the old per-service IDs that older docs still use.

---

## 6. Context & Reference Pointers

- **Master Instructions**: [CLAUDE.md](./CLAUDE.md) · [GEMINI.md](./GEMINI.md) · [AGENTS.md](./AGENTS.md)
- **Specs**: SPEC-002 onward in [docs/specs/](docs/specs/); SPEC-001 in [docs/admin/specs/](docs/admin/specs/) and [docs/client/specs/](docs/client/specs/)
- **Decisions**: D05–D13 in [docs/decisions/](docs/decisions/); D01–D04 in [docs/admin/decisions/](docs/admin/decisions/) (same text in `docs/client/decisions/`)
- **Architectures**: [docs/admin/architectures/](docs/admin/architectures/), [docs/client/architectures/](docs/client/architectures/)
- **Researches**: [docs/researches/](docs/researches/), plus the per-service folders
- **Completed Plan Records**: [docs/admin/plan-records/](docs/admin/plan-records/), [docs/client/plan-records/](docs/client/plan-records/); SPEC-002a: [docs/plan-records/SPEC-002a-p1-schema-seed/](docs/plan-records/SPEC-002a-p1-schema-seed/), [docs/plan-records/SPEC-002a-p2-public-read/](docs/plan-records/SPEC-002a-p2-public-read/), estimate and plan audit in [docs/plan-records/SPEC-002a/](docs/plan-records/SPEC-002a/)
- **Master data docs**: [docs/knowledges/features/master-data.md](docs/knowledges/features/master-data.md), [docs/knowledges/features/master-data-public-read.md](docs/knowledges/features/master-data-public-read.md), [docs/architectures/client-worker.md](docs/architectures/client-worker.md), [docs/knowledges/code-standards.md](docs/knowledges/code-standards.md), [docs/knowledges/features/master-data-admin-write.md](docs/knowledges/features/master-data-admin-write.md), [docs/architectures/admin-master-data.md](docs/architectures/admin-master-data.md)
- **Deployment runbook**: [docs/deployment.md](docs/deployment.md)
- **Actors and roles**: [docs/knowledges/actors-and-roles.md](docs/knowledges/actors-and-roles.md)
- **Reading engine rules and data model**: [../docs/context/09-reading-rules-v0.md](../docs/context/09-reading-rules-v0.md), [10](../docs/context/10-reading-master-data.md), [11](../docs/context/11-phase-2-plan.md)

---

## 7. History

| Date | Event |
| :--- | :--- |
| 2026-11-15 | SPEC-001 approved for both services; decisions D01–D04 |
| 2026-11-16 | SPEC-001 executed and verified: admin 15/15 tests, client 8/8, OWASP audit passed; plan records archived |
| 2026-11-20 | Repos merged into `backend/`; Cloudflare deploy prep (Makefile, CI, deploy workflow, runbook) |
| 2026-11-21 | SPEC-002 approved after 3 Spectre rounds; D05–D10; contracts v0.2.0; `TODO-010`, `TODO-011` |
| 2026-11-25 | Local run of the admin Worker found two bugs the host tests could not see: wasm PBKDF2 failed (`WorkerGlobalScope` cast) so login never worked on Workers, and refresh rotation inserted an empty `user_id` (FK failure). Both fixed, regression test added (24 tests). 5xx details now logged server-side. `make create-user` fixed to run from `admin/`. First staging deploy |
| 2026-11-25 | SPEC-002 split into SPEC-002a (read) and SPEC-002b (write), D11; both approved after a Spectre split audit (one gap resolved: uncategorized order) |
| 2026-11-26 | SPEC-002a executed (15 tasks, commits `9a8bb03`..`fc3458e`) and verified: 98 tests + 11 D1 tests, fmt, both clippy runs, `make check`, `make smoke-local` (70 checks) clean; OWASP audit passed for both plans; plans archived to `docs/plan-records/`; `TODO-021`, `TODO-022` logged. Deviations recorded during execution: p1/03 broken code fence in the plan, p1/04 SQL header comment reworded (it contained the token `audit_events` a test forbids) and rustfmt needed two passes, p2/04 red showed 7 failing tests not 9 |
| 2026-11-29 | SPEC-002b plan p5 (integration, smoke, docs) executed: trait defaults removed, `spec_002b_integration` (14 tests), `make smoke-admin-local` (375 ok, 0 FAIL), `make test-d1` 65 admin SQL tests passed (d1_write 65, client 1, seed-build 10). Evidence: `docs/plans/SPEC-002b-p5-integration-docs/verification-evidence.md`. Deviations: none in the gate (see the evidence file) |
| 2026-11-24 | Friend stopped; owner maintains alone. Phase 0: HANDOFF and TODO merged into one set each, docs updated, Rust 1.100 installed, 23/23 tests, fmt + clippy clean, CI lint steps blocking |
