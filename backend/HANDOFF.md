# Project Handoff & Session State (`HANDOFF.md`)

> **Role & Purpose**: This document preserves cross-session continuity between human developers and autonomous AI agents.
> **Rule for Incoming Agents**: Always read this file at the start of a session to understand current status, what has been completed, in-flight work, and immediate next steps. Update this file before concluding your session.

One handoff for the whole `backend/` workspace (`client` and `admin` Workers). Until 2026-11-24 each service kept its own file; that history is condensed in section 7.

---

## 1. Executive Summary & Progress

- **Project Status**: `IDLE (Verified)` · SPEC-002b admin write verified 2026-11-30 (`/gb-verify` PASS, OWASP A01–A10 PASS, plans archived), pushed (`ff6e2fd`, CI green on `20935ac`) and deployed to staging 2026-11-30 (client `b5cf161f`); staging owner checks pass · SPEC-002a verified and deployed to staging 2026-11-26 (admin `7de18622`, client `691103c7`); D13 checks pass; miss CPU above the 10 ms target, accepted for now (D14)
- **Last Updated**: 2026-11-30
- **Owner**: the project owner, alone since 2026-11-24 (frontend and backend). The scaffold was built by a friend who has stopped.
- **Active Session Agent**: Developer + Claude Code
- **Progress Snapshot**: Both Workers exist; 344 tests pass (76 more D1 tests behind `make test-d1`) and both build for wasm32 on the owner's Mac (2026-11-30). `admin` has complete auth (SPEC-001) and now the master-data admin read and write API (SPEC-002b, 29 operations, local only until the owner deploys). `client` serves the four public master-data GETs from D1 (SPEC-002a, on staging). Staging runs on `*.workers.dev` with D1 (no R2 yet) and still holds the pre-SPEC-002a code, schema and no seed; prod is not deployed and there is no custom domain.

### Milestone Checklist
- [x] SPEC-001 infra scaffold, both services, verified and OWASP-audited (2026-11-16)
- [x] `backend-client` + `backend-admin` merged into one `backend/` workspace (2026-11-20)
- [x] Cloudflare deploy prep: Makefile targets, `backend-ci` and manual `backend-deploy` workflows, `docs/deployment.md` (2026-11-20)
- [x] SPEC-002 master data approved, Spectre audit passed in 3 rounds; API contracts v0.2.0 drafted (2026-11-21)
- [x] Phase 0: local toolchain, `make test` / `make check`, rustfmt + clippy clean (CI now blocking), docs updated for solo ownership, one HANDOFF/TODO (2026-11-24, awaiting commit)
- [x] First staging deploy on `*.workers.dev` (2026-11-25): login, `/v1/me`, JWKS and refresh rotation verified live; `/health` 503 until R2 is enabled
- [x] SPEC-002a master data schema, seed and public read API implemented, verified and OWASP-audited (2026-11-26); staging migrate, seed and deploy pending (owner steps below)
- [x] SPEC-002b master data admin read and write API implemented (38 tasks), verified and OWASP-audited (2026-11-30); push and staging deploy pending (owner steps below)
- [ ] `frontend-admin` using the admin API; Vercel production frontend reading master data from the API
- [ ] 3+1 reading engine (`TODO-003`)

---

## 2. What We Have in Current (Current State)

- **Working Components**:
  - `admin/`: email + password login (PBKDF2-SHA256 100k + pepper), ES256 access JWT (15 min), HttpOnly refresh cookie (7 days) with rotation and replay detection (family revoke), RBAC `owner > admin > user`, `/v1/me`, owner-only key rotation, `/.well-known/jwks.json`, audit events, CORS/CSRF/rate-limit/body-cap middleware, error envelope.
  - `client/`: security pipeline (request id, CORS, 60 req/min per path+IP, 32 KB body cap), `GET /health`, and four public master-data GETs (`/v1/cards`, `/v1/daily-cards`, `/v1/card-art`, `/v1/reading-config`; contract `../docs/api/client/openapi.yaml` v0.2.1) read from D1 through a read-only `MasterDataPort` and static `SELECT` statements; `Cache-Control: public, max-age=600` only on 200 (D05); `405` with `Allow` on a known path, `404` on an unknown path, errors `no-store` (D12); Workers Cache enabled in `client/wrangler.toml` for dev, staging and prod (D13, no purge). Turnstile guard and JWKS verifier exist but no route uses them yet.
  - `migrations/0001_init_auth.sql`: `users`, `sessions`, `jwks_keys`, `audit_events`. Applied through the admin Worker's D1 binding.
  - `migrations/0002_master_data.sql`: 12 master-data tables (DDL only, foreign keys without cascade, nullable `category`).
  - `seed/*.json` + `tools/seed-build` (validates, renders 1,669 upserts) + `make seed-local` / `seed-staging` / `seed-prod` ([CLOUD], confirm first). `tools/d1-local` is the dev-only local-D1 test harness behind `make test-d1`.
  - `master-data/` (`backend-master-data`): shared master-data rows, SQL consts, parse and order helpers used by `client` and `admin`.
  - `admin/` master data (SPEC-002b, contract `../docs/api/admin/openapi.yaml` v0.3.0): 4 admin GETs and 25 writes (cards, card art, daily cards and metadata, categories, situations, suggestions, positions, love statuses) behind `RequireAdmin` (`admin` or `owner`), `MasterJson<T>` validation, `MasterDataStore` port with D1 (`D1MasterData`, one anchored atomic batch per write: main statement, audit `WHERE changes() = 1`, child rows / D10 moves, daily bump on the Bangkok date) and memory adapters; one audit row per change (field names only); CORS allows PUT/DELETE (D16). Docs: [master-data-admin-write.md](docs/knowledges/features/master-data-admin-write.md), [admin-master-data.md](docs/architectures/admin-master-data.md).
  - `tools/create-user`: creates a user via `wrangler d1 execute` (password prompted, min 12 chars).
- **Architecture & Tech Stack**:
  - Core Stack: Rust (workers-rs 0.8.5 + axum 0.8) compiled to `wasm32-unknown-unknown`, one crate per Worker.
  - Database / Storage: Cloudflare D1 shared by both Workers (one per env); R2 `PUBLIC_ASSETS` (both) and `PRIVATE_STORAGE` (admin only).
  - Pattern: ports (`ports.rs` traits) + adapters (`adapters/worker_env.rs` real, `adapters/memory.rs` for tests).
- **Verification Status**:
  - Tests (2026-11-30, `/gb-verify` of SPEC-002b): `cargo test --workspace --locked` 344 passed, 0 failed, 76 ignored (D1 tests); fmt, host clippy, wasm32 clippy and `make check` clean; `make test-d1` green (admin d1_write 65, client 1, seed-build 10, about 21 minutes); `make smoke-local` 70 ok; `make smoke-admin-local` 375 ok on the real admin and client Workers under local `wrangler dev`. Earlier (2026-11-26, Rust 1.100): `cargo test --workspace --locked` 98 passed, 0 failed, 11 ignored (D1 tests): admin 7 lib + 6 scenarios, client 20 lib + 5 SPEC-001 + 13 SPEC-002a + 6 seed scenarios (+1 ignored D1 SQL), create-user 3, seed-build 5 lib + 3 main + 3 migrations + 7 seed files + 20 validation (+10 ignored D1). `make test-d1` 11 passed on real local D1. `make smoke-local` 70 checks ok on the real client Worker under `wrangler dev`. `make check` (wasm32) clean.
  - Host tests use the pure-Rust PBKDF2 path and the in-memory store, so they cannot catch wasm-only or D1-only bugs. Run the local Worker (`make dev-admin`) and the login/refresh smoke test before deploying.
  - Security Audit: `PASSED` (OWASP A01–A10, both services, 2026-11-16; SPEC-002a plans p1 and p2, 2026-11-26: [`docs/plan-records/SPEC-002a-p1-schema-seed/security-audit.md`](docs/plan-records/SPEC-002a-p1-schema-seed/security-audit.md), [`docs/plan-records/SPEC-002a-p2-public-read/security-audit.md`](docs/plan-records/SPEC-002a-p2-public-read/security-audit.md); SPEC-002b plans p1 to p5, 2026-11-30: `docs/plan-records/SPEC-002b-p*/security-audit.md`, full report [`SPEC-002b-VERIFICATION-REPORT.md`](docs/plan-records/SPEC-002b/SPEC-002b-VERIFICATION-REPORT.md)).
  - Rustfmt / clippy: clean on host (`--all-targets`) and wasm32 (`--exclude create-user --exclude seed-build --exclude d1-local`) with `-D warnings`; blocking in CI since 2026-11-24.

---

## 3. Active In-Flight Work

- **Active Spec**: None. SPEC-002b is `COMPLETED` (2026-11-30); SPEC-002a `COMPLETED` (2026-11-26).
- **Active Plan**: None. SPEC-002b plans p1 to p5 (38 tasks: 9 + 8 + 9 + 6 + 6, including the corrective p3 `04b`) executed 2026-11-29 and archived 2026-11-30 to `docs/plan-records/SPEC-002b-p*/` with their `security-audit.md`; estimate, plan audit and verification report in [`docs/plan-records/SPEC-002b/`](docs/plan-records/SPEC-002b/). Per-task progress and test counts are in each plan's `00_OVERVIEW.md` and in git history (`fc3458e..ab6582b`). Proto-spec candidates: `TODO-023` to `TODO-039` (plans), `TODO-040` to `TODO-045` and the extended `TODO-022` (verification).
- **Deviations (SPEC-002b execution, kept for the record)**: 2026-11-29 p2 task 02 stopped at red (plan defect: step 1 replaced the D1 `categories.rs` with only tests, deleting p1's stubs that `mod.rs` still calls; step 2 had no `delete_category`). Resolution agent fixed the plan: entity files keep p1's stubs at red, `delete_category` stubs stay until p2 task 06; the same defect was fixed in p2 03/04/05, p3 02/03/04, and p4 02 (duplicate stubs). Plan-only change, no owner decision. Re-run then stopped at clippy: the memory `categories.rs` and `positions.rs` blocks imported `MasterState` without using it; plan lines changed to `use super::MemoryMasterData;` (scan of p2 to p4 found no other unused `super` import). Third run stopped at clippy again: the p2 test `Harness.mem` field is dead code until task 07; removed from task 02's harness and task 07 now uses `h.store.master_data` for the fault hooks. p2 task 06 stopped at D1 green: the scenario 21 D1 test checked every audit id for UUID shape although the category's own row uses the passed `"audit-1"`; the test now checks the six moved-item ids for UUID shape and the seventh equals `audit-1` (test-only). p2 task 08 (docs) stopped before writing: its doc text said audit `changed_fields` are in declaration order; the code (p1 `all_fields`, serde_json without `preserve_order`) and tests use alphabetical order; sentence corrected. p3 task 05 stopped at red: p1's `GET /v1/admin/card-art` returned a bare array, but contract v0.3.0 (D15) says `CardArtManifest` `{"cards": [...]}`; the other three admin GETs match. Resolution: new corrective task p3 `04b_ADMIN_READ_CONTRACT_FIX` (route wraps the Vec, p1 test and doc fixed), inserted before p3 05; total now 38 tasks (37 planned + 04b). p3 task 07 stopped at compile: `db.snapshot(MASTER_TABLES)` passed the `[&str; 13]` const where `&[&str]` is expected; changed to `&MASTER_TABLES` in p3 07 and p4 05. p4 task 02 stopped at clippy (`int_plus_one` on a test assertion `2 + worst + 1 <= 12`); rewritten as the equivalent `2 + worst < 12`. p4 task 04 stopped after red: 8 daily tests set the store clock to 2026/2027 while p1's test tokens expire at 1_700_000_900, so they got 401; resolution (test-only): `TestApp::admin_token_until(exp)` in `common.rs`, the daily tests use a token valid until 1_900_000_000; production auth unchanged.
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
6. [x] SPEC-002b executed (2026-11-29) and verified (2026-11-30). The frontend switch (outside the spec, D11) is live on the staging frontend since 2026-11-26 (`7b65334`): `https://mmk-frontend-client.maemorkratai.workers.dev` reads master data from the staging API with the bundled JSON as fallback; Vercel production still uses the bundled JSON; its 3-card result box that reads `source_message` / `source_line` must be removed or hidden (D12).
   Staging for SPEC-002b, done 2026-11-30 by the owner: push (`ff6e2fd`); `d1-tests` was cancelled at its 20-minute limit (no test failed; `make test-d1` grew from 11 to 76 D1 tests), so its `timeout-minutes` went to 45 (`20935ac`), then CI green (`check-and-test` about 1 min, `d1-tests` about 28 min); `make deploy-staging` (client version `b5cf161f`). Checks on staging: without a token `GET /v1/admin/cards` and `PUT /v1/admin/categories/x` are 401 `no-store`; `DELETE /v1/admin/reading-config` 405 `Allow: GET,HEAD`; `/v1/admin/nope` 404; preflight from `https://admin-staging.maemorkratai.com` 204 with `GET, POST, PUT, DELETE, OPTIONS`, other origins 403. As owner: the four admin GETs 200 `no-store`; `POST /v1/admin/positions` (`smoke_pos`) 201, visible on the public `/v1/reading-config` after 1 s (cache was empty), `DELETE` 204, gone after 21 s; public GET then `cf-cache-status: HIT` with a rising `age`. Both lags are within D05's 10 minutes (the bound, not a typical value). The two writes left two audit rows on staging.
   Staging accounts (2026-11-30): the owner no longer had the password of `riwjomza@hotmail.com` nor the staging pepper, so the admin staging secret `PASSWORD_PEPPER` was rotated (`make cf-secret`) and a new owner `riwjomza2@gmail.com` was created with `make create-user`. The new pepper and password are in the owner's password store. The hotmail owner still exists (active) but cannot log in; deactivate or delete it when convenient.
6b. [ ] `frontend-admin` v1 (SPEC-FA01, outside the backend specs) is built and passes its local e2e (2026-11-30). Backend side: staging `ALLOWED_ORIGINS` in `admin/wrangler.toml` now also lists `https://mmk-frontend-admin.maemorkratai.workers.dev`; the owner deploys it (`make deploy-staging`), then deploys the app (`cd ../frontend-admin && npm run deploy:staging`). The refresh endpoint's 10 calls per minute per IP is spent by every full page load of the admin app; watch it once the app is in daily use.
7. [ ] Then the 3+1 reading engine (`TODO-003`).

### Leftovers & Technical Nuances
- **Leftover Tasks**: `TODO-006` items 2–5 (HTTPS URL guard, redacted security logs, login timing parity, `cargo-audit`). SPEC-002a follow-ups: `TODO-015` to `TODO-022`; SPEC-002b plan candidates: `TODO-023` to `TODO-039`; SPEC-002b verification: `TODO-040` to `TODO-045` and the extended `TODO-022` (see TODO.md).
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
- **Completed Plan Records**: [docs/admin/plan-records/](docs/admin/plan-records/), [docs/client/plan-records/](docs/client/plan-records/); SPEC-002a: [docs/plan-records/SPEC-002a-p1-schema-seed/](docs/plan-records/SPEC-002a-p1-schema-seed/), [docs/plan-records/SPEC-002a-p2-public-read/](docs/plan-records/SPEC-002a-p2-public-read/), estimate and plan audit in [docs/plan-records/SPEC-002a/](docs/plan-records/SPEC-002a/); SPEC-002b: `docs/plan-records/SPEC-002b-p1-foundation-read/` to `-p5-integration-docs/`, estimate, plan audit and verification report in [docs/plan-records/SPEC-002b/](docs/plan-records/SPEC-002b/)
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
| 2026-11-29 | SPEC-002b plan p5 (integration, smoke, docs) executed: trait defaults removed, `spec_002b_integration` (14 tests), `make smoke-admin-local` (375 ok, 0 FAIL), `make test-d1` 65 admin SQL tests passed (d1_write 65, client 1, seed-build 10). Evidence: `docs/plan-records/SPEC-002b-p5-integration-docs/verification-evidence.md`. Deviations: none in the gate (see the evidence file) |
| 2026-11-30 | SPEC-002b verified (`/gb-verify`, verifier on Sonnet): 344 tests, fmt, both clippy runs, `make check`, `make test-d1` (76 D1 tests), `make smoke-local` (70), `make smoke-admin-local` (375) green; all 22 scenarios map to non-vacuous tests (3 mutation checks went red); D05–D16 respected (D11 public re-check after a real category delete still `TODO-027`); OWASP A01–A10 PASS (`cargo audit` not installed, `TODO-006`). Plans archived to `docs/plan-records/`; spec `COMPLETED`; `TODO-022` extended, `TODO-040` to `TODO-045` logged |
| 2026-11-30 | SPEC-002b on staging: pushed, CI `d1-tests` timeout raised 20 to 45 min (`20935ac`), deployed (client `b5cf161f`); 401/405/404/CORS and owner read/write checks pass; public lag 1 s / 21 s (D05). Staging `PASSWORD_PEPPER` rotated; new owner `riwjomza2@gmail.com` |
| 2026-11-24 | Friend stopped; owner maintains alone. Phase 0: HANDOFF and TODO merged into one set each, docs updated, Rust 1.100 installed, 23/23 tests, fmt + clippy clean, CI lint steps blocking |
