# Project Roadmap & Proto-Spec Incubator (`TODO.md`)

> **The Proto-Spec Concept**:
> In `gb-sdlc`, task files strictly require full code and forbid in-code `// TODO: implement later` placeholders.
> However, during planning, execution, and code review, developers and agents frequently uncover insights, edge cases, refactorings, or architectural enhancements that are **worth not doing right now, but valuable to add later**.
>
> Rather than letting these ideas get lost or polluting active tasks, capture them here as **Proto-Specs** (Candidate Specs).
> When the project is ready for its next cycle, **Spectre** reviews this file and graduates high-value proto-specs into formal specifications (`docs/specs/<spec-name>.md`).

One register for both Workers (`client`, `admin`). Each item names the service(s) it touches. New items take the next free ID (`TODO-071`).

---

## 0. Former IDs (read this before following an ID in older docs)

Until 2026-11-24 `client` and `admin` kept separate registers and some IDs collided. Older specs, decisions and plan records still use the old IDs. Map them like this:

| Old ID | Where it appears | Meaning there | Now |
| :--- | :--- | :--- | :--- |
| `TODO-001` | both registers | empty placeholder | removed |
| `TODO-002` | both | AI chat, RAG, agentic tools | `TODO-002` |
| `TODO-003` | `docs/client/*` / `docs/admin/*` | reading engine runtime / knowledge curation and eval | `TODO-003` (merged) |
| `TODO-004` | `docs/client/*` / `docs/admin/*` | orders and credits / payment reconciliation admin | `TODO-004` (merged) |
| `TODO-005` | `docs/client/*` | customer accounts | `TODO-005` |
| `TODO-005` | `docs/admin/*` | Content Studio job queue, Social Center | `TODO-012` |
| `TODO-006` | `docs/client/*`, CI comments | infra hardening, clippy | `TODO-006` |
| `TODO-006` | `docs/admin/*` | Cloudflare Access, key rotation automation | `TODO-013` |
| `TODO-007` | `docs/admin/*` (D03, SPEC-001) | Argon2id upgrade | `TODO-007` |
| `TODO-007` | deployment notes (2026-11-20) | ingestion pipeline | `TODO-014` |
| `TODO-008` | `docs/admin/*` | session / JWK cleanup cron | `TODO-008` |
| `TODO-009` | `docs/admin/*` | clippy, login timing parity, cargo-audit | merged into `TODO-006` |
| `TODO-010`, `TODO-011` | SPEC-002, D05, client OpenAPI | pagination, cache invalidation | unchanged |

---

## 1. Proto-Spec Register

| ID | Title | Service | Priority | Status | Discovered During | Graduated Spec |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `TODO-002` | AI-Native LLM Chat, RAG Database & Agentic Tools | both | High | PROPOSED | SPEC-001 Scoping | - |
| `TODO-003` | 3+1 Reading Engine: Sessions, Knowledge Releases & Eval | both | High | GRADUATED_TO_SPEC (partial; 003a, 003b and 003c complete) | SPEC-001 Scoping | [SPEC-003](docs/specs/SPEC-003-reading-engine.md), [003a](docs/specs/SPEC-003a-engine-a-knowledge-data.md), [003b](docs/specs/SPEC-003b-customer-reading-api.md), [003c](docs/specs/SPEC-003c-knowledge-admin-api.md) |
| `TODO-004` | Orders, Credits Ledger, Payment Webhooks & Reconciliation | both | Medium | PROPOSED | SPEC-001 Scoping | - |
| `TODO-005` | Customer Accounts, Auth & Saved Reading History | client | Medium | IN_PROGRESS | SPEC-001 Scoping | SPEC-005 |
| `TODO-006` | Hardening: Clippy/Rustfmt, HTTPS URL Guard, Audit Logs, Timing Parity, `cargo-audit` | both | Low | IN_PROGRESS | SPEC-001 Security Audit | - |
| `TODO-007` | Argon2id Password Hashing Upgrade (Workers Paid Tier) | admin | Low | PROPOSED | SPEC-001 Spectre Audit | - |
| `TODO-008` | Scheduled D1 Session & Retiring-JWK Cleanup Cron | admin | Low | PROPOSED | SPEC-001 Planning | - |
| `TODO-010` | Pagination for Public Master-Data List Endpoints | client | Low | PROPOSED | SPEC-002 Scoping | - |
| `TODO-011` | Cache Invalidation on Admin Edit for Public Master Data | both | Medium | PROPOSED | SPEC-002 Scoping | - |
| `TODO-012` | Content Studio Job Queue (Mac Pull Worker) & Social Center | admin | Medium | PROPOSED | SPEC-001 Scoping | - |
| `TODO-013` | Cloudflare Access Zero Trust Migration & Key Rotation Automation | admin | Medium | PROPOSED | SPEC-001 Auth Design | - |
| `TODO-014` | Cloudflare Ingestion Pipeline (needs spec) | admin | Medium | PROPOSED | Cloudflare deploy prep | - |
| `TODO-015` | Apply SPEC-002 §4.5 limits to seed data in `seed-build` (`PROTO-SEED-LIMITS`) | admin | Low | PROPOSED | SPEC-002a plan audit | - |
| `TODO-016` | Enforce art consistency (D09 item 5) in the database (`PROTO-ART-FK`) | both | Low | PROPOSED | SPEC-002a plan audit | - |
| `TODO-017` | Pin CI wrangler with a committed lockfile (`PROTO-NPM-LOCK`) | both | Low | PROPOSED | SPEC-002a plan audit | - |
| `TODO-018` | Pre-rendered body for hot master-data endpoints if CPU on a miss is too high (`P2-PS1`) | client | Medium | PROPOSED | SPEC-002a plan audit | - |
| `TODO-019` | Contract conformance test generated from `openapi.yaml` (`P2-PS2`) | client | Low | PROPOSED | SPEC-002a plan audit | - |
| `TODO-020` | Cache hit-ratio and miss-CPU observability (`P2-PS3`) | client | Low | PROPOSED | SPEC-002a plan audit | - |
| `TODO-021` | Cross-origin write to a master-data path answers 403, not 405: document and test it | client | Low | PROPOSED | SPEC-002a verification | - |
| `TODO-022` | Replace every `unsafe` no-op waker with `Waker::noop()` (client and admin, extended in SPEC-002b verification) | both | Low | PROPOSED | SPEC-002a verification | - |
| `TODO-023` | DB-level guard against `category = 'love'` situations (`PS-P2-01`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-024` | Single-row reads on the update paths of taxonomy writes (`PS-P2-02`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-025` | Hoist the repeated write shapes of entity files (`PS-P2-03 and P4-PS-1`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-026` | Limits on record counts and on the ignored `missing_fields` size (`PS-P2-04 and P4-PS-3`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-027` | Public view check of scenario 22 (`PS-P2-05`) | both | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-028` | Retry on a concurrent change instead of 503 (`P3-PS1`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-029` | Normalized write responses (`P3-PS2`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-030` | Card rename helper (`P3-PS3`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-031` | Compute changed fields in SQL (`P4-PS-2`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-032` | Formatting D1 errors with `{e}` in the SPEC-001 admin adapter (`PS-p1-1`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-033` | Per-key order of admin love-status maps (`PS-p1-2`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-034` | Wrangler statement splitting in the `d1_write` harness (`PS-p1-3`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-035` | Smoke coverage of 403 and 503 (`P5-PS1`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-036` | Explicit 405 responses in `openapi.yaml` (`P5-PS2`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-037` | `--persist-to` and a password environment variable in `tools/create-user` (`P5-PS3`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-038` | A CI job for the admin smoke (`P5-PS4`) | both | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-039` | Generate the `ROUTES` table of `surface.rs` from the contract (`P5-PS5`) | admin | Low | PROPOSED | SPEC-002b plan audit | - |
| `TODO-040` | Resolve the `#[allow(clippy::result_large_err)]` in `admin/src/middleware/auth.rs` (`V2B-PS1`) | admin | Low | PROPOSED | SPEC-002b verification | - |
| `TODO-041` | One path-key check helper for master-data routes and adapters (`V2B-PS2`) | admin | Low | PROPOSED | SPEC-002b verification | - |
| `TODO-042` | Convention for step checkboxes inside plan task files (`V2B-PS3`) | both | Low | PROPOSED | SPEC-002b verification | - |
| `TODO-043` | 413 coverage for PUT and for a chunked body without `Content-Length` (`V2B-PS4`) | admin | Low | PROPOSED | SPEC-002b verification | - |
| `TODO-044` | Shorten `make test-d1` (about 21 minutes) (`V2B-PS5`) | both | Low | PROPOSED | SPEC-002b verification | - |
| `TODO-045` | Smoke scripts stop Workers with `pkill -f`: document the port caveat (`V2B-PS6`) | both | Low | PROPOSED | SPEC-002b verification | - |
| `TODO-046` | Cache verified immutable reading releases when measurements justify it | client | Medium | PROPOSED | SPEC-003b p1 plan audit | - |
| `TODO-047` | Reconcile held Clef reservations with attributable provider billing | client | Medium | PROPOSED | SPEC-003b p2 plan audit | - |
| `TODO-048` | Blob type CHECKs on release digest and chunk columns | both | Low | PROPOSED | SPEC-003c p1 plan audit | - |
| `TODO-049` | Consistent and paged reads of releases above one chunk page | both | Low | PROPOSED | SPEC-003c p1, p2, p3 plan audit | - |
| `TODO-050` | `knowledge-local` verbs for review and publication | tools | Low | PROPOSED | SPEC-003c p2 plan audit | - |
| `TODO-051` | Staging smoke test of the wasm D1 binding path for release uploads | admin | Medium | PROPOSED | SPEC-003c p3 plan audit | - |
| `TODO-052` | Streaming validation of release uploads | admin | Low | PROPOSED | SPEC-003c p4 plan audit | - |
| `TODO-053` | `ETag` and `If-Match` for release revisions | admin | Low | PROPOSED | SPEC-003c p4 plan audit | - |
| `TODO-054` | Owner publish dry run against the current active release | admin | Low | PROPOSED | SPEC-003c p4 plan audit | - |
| `TODO-055` | Retention for release and trace-read audit events | admin | Medium | PROPOSED | SPEC-003c p5 plan audit | - |
| `TODO-056` | Stored `needs_owner` flag for the owner reading list | both | Low | PROPOSED | SPEC-003c p5 plan audit | - |
| `TODO-057` | Dedicated key for the reading-list cursor | admin | Low | PROPOSED | SPEC-003c p5 plan audit | - |
| `TODO-058` | Shared guarded audit planner for owner reads in `backend-knowledge-store` | admin | Low | PROPOSED | SPEC-003c p5 plan audit | - |
| `TODO-059` | Retire the CLI-only `StaleEvidence` check in `knowledge-local` | tools | Low | PROPOSED | SPEC-003c plan audit | - |
| `TODO-060` | Strengthen the HTTP cursor tamper test | admin | Low | PROPOSED | SPEC-003c verification (S1) | - |
| `TODO-061` | Reject unauthenticated oversized release uploads before buffering | admin | Low | PROPOSED | SPEC-003c verification (S2) | - |
| `TODO-062` | Owner and reading routes in the admin smoke | admin | Medium | PROPOSED | SPEC-003c verification (S3) | - |
| `TODO-063` | Run the `reading-policy-local` ignored test in `make test-d1-reading` | client | Low | PROPOSED | SPEC-003c verification (S4) | - |
| `TODO-064` | Fix the wasm32 clippy line in the gb-verify skill | both | Low | PROPOSED | SPEC-003c verification (S5) | - |
| `TODO-065` | Automated OpenAPI reference and operationId check | admin | Low | PROPOSED | SPEC-003c verification (S6) | - |
| `TODO-066` | Admin-level pin assertion for publish and rollback | admin | Low | PROPOSED | SPEC-003c verification (S7) | - |
| `TODO-067` | Bound the length of validator diagnostics in error details | admin | Low | PROPOSED | SPEC-003c verification (S8) | - |
| `TODO-068` | Dependency CVE scan before staging | both | Medium | PROPOSED | SPEC-003c verification (S9) | - |
| `TODO-069` | Rate limits, audit retention and a dedicated cursor key for the new admin routes | admin | Low | PROPOSED | SPEC-003c verification (S10) | - |
| `TODO-070` | Shorten `make test-d1` | both | Low | PROPOSED | SPEC-003c verification (S11) | - |

---

## 2. Active Proto-Specs

### [TODO-002] AI-Native LLM Chat, RAG Database & Agentic Tools
- **Status**: `PROPOSED`
- **Service**: both
- **Discovered On**: 2026-11-15
- **Discovered By / During**: SPEC-001 Scoping
- **Priority**: `P1 (High)`
- **Why Not Now?**: Deferred from `SPEC-001` so the Workers, D1, R2 and auth were built and audited first. Zero public LLM endpoints in Phase 1.
- **Context & Problem Statement**:
  LLM chat, a RAG knowledge base and agentic tool calls (knowledge proposal extraction, competitor clip analysis, evidence-grounded reading assistance), with strict evidence checks and spend/rate caps.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Cloudflare AI Gateway + Vectorize/RAG index + typed tool contracts + output evidence verifier + fallback to `needs_owner`.
  - Prompt-injection defense and per-job / per-day budget caps.
- **Graduation / Promotion Criteria**:
  - After `SPEC-002` is live and reader-approved knowledge releases exist (`TODO-003`).

### [TODO-003] 3+1 Reading Engine: Sessions, Knowledge Releases & Eval
- **Deferred from SPEC-003 v1 (D22, 2026-12-08)**: Direct A/B comparison requires reader-defined comparison rules and tests in a later spec. V1 asks the customer to reframe as a guidance question before drawing; do not silently label this as an answered A/B choice.
- **Status**: `GRADUATED_TO_SPEC` in part. [SPEC-003a](docs/specs/SPEC-003a-engine-a-knowledge-data.md) was verified on 2026-12-10. [SPEC-003b](docs/specs/SPEC-003b-customer-reading-api.md) was approved in [D51](docs/decisions/D51.md) on 2026-12-11. [SPEC-003c](docs/specs/SPEC-003c-knowledge-admin-api.md) was approved on 2026-12-12 under [D57](docs/decisions/D57.md). Per-row knowledge editing (candidate SPEC-003d), the evaluation service and manual escalation resolution remain open under [SPEC-003](docs/specs/SPEC-003-reading-engine.md).
- **Service**: both (client: sessions and answers; admin: card data, releases, evaluation)
- **Discovered On**: 2026-11-15
- **Discovered By / During**: SPEC-001 Scoping (from `../docs/context/05` and `06`)
- **Priority**: `P1 (High)`
- **Why Not Now?**: Needs `SPEC-002` card data in D1 first.
- **Context & Problem Statement**:
  - client: replace the browser shuffle and demo `createReading()` in `frontend-client/src/lib/reading.ts` with a server-authoritative 3+1 draw; the 4th card stays hidden until the follow-up.
  - admin: the reader edits card scores and texts, publishes immutable knowledge releases, resolves `needs_owner` escalations, and runs evaluations on strict `development` / `holdout` splits.
- **SPEC-003b plan candidate (p3)**: Define the owner workflow for saved `needs_owner` outcomes. Set the trace-access and knowledge-correction steps and decide whether a customer can request a separate reading.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Rules and data model are already drafted: `../docs/context/09-reading-rules-v0.md` (rules v0.2), `10-reading-master-data.md` (D1 DDL: `card_scores`, `knowledge_releases`, `reading_sessions`, `reading_outputs` with `trace_json`, `eval_runs`), `11-phase-2-plan.md` (work items).
  - Session state machine in D1, deterministic Engine A, Turnstile on session start, idempotency key.
  - Real reader answers and audio stay out of Git; rules reference them by `source_ref` only.
- **Graduation / Promotion Criteria**:
  - Originally after `SPEC-002` deployment and reader confirmation. The owner elected to start specification/build preparation before reader review returns (2026-12-08 brief, D17); the release-data approval gate is defined in SPEC-003a.

### [TODO-004] Orders, Credits Ledger, Payment Webhooks & Reconciliation
- **Status**: `PROPOSED`
- **Service**: both (client: checkout and webhooks; admin: reconciliation views)
- **Discovered On**: 2026-11-15
- **Discovered By / During**: SPEC-001 Scoping (from `../docs/context/04`)
- **Priority**: `P2 (Medium)`
- **Why Not Now?**: Phase 1 has no customer accounts or payments.
- **Context & Problem Statement**:
  Credit packs priced in integer satang, signature-verified payment webhooks, idempotent order processing, atomic credit reserve/commit/release, plus admin visibility into orders, provider events, ledger adjustments, refunds and stuck reservations.
- **Proto-Spec Sketch (Suggested Approach)**:
  - D1 `batch()` conditional ledger updates, or a Durable Object per account.
  - Admin read/reconcile endpoints over the same ledger tables.
- **Graduation / Promotion Criteria**:
  - Paired with customer accounts (`TODO-005`) before a paid beta.

### [TODO-005] Customer Accounts, Auth & Saved Reading History
- **Status**: `IN_PROGRESS` · [SPEC-005](docs/specs/SPEC-005-customer-membership.md) completed locally under D61 on 2026-12-21.
- **Service**: client
- **Discovered On**: 2026-11-15 during SPEC-001 scoping
- **Priority**: `P2 (Medium)`
- The approved design uses separate customer identities for LINE and Google. Members opt in to saving each result and may delete it. The original 30-day expiry applies.
- Before enabling on staging, obtain approval, register real provider callbacks, verify platform log redaction, configure the private binding and provider secrets, migrate and exercise both providers on real devices. Include member Node tests in CI before rollout.
- Async `needs_owner` notifications remain outside SPEC-005. Define them separately before any paid beta (TODO-004).

### [TODO-006] Hardening: Clippy/Rustfmt, HTTPS URL Guard, Audit Logs, Timing Parity, `cargo-audit`
- **Status**: `IN_PROGRESS` (item 1 done 2026-11-24; items 2–5 open)
- **Service**: both
- **Discovered On**: 2026-11-16
- **Discovered By / During**: SPEC-001 Verifier & Security Audit (client and admin)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Non-blocking; all SPEC-001 acceptance criteria and OWASP A01–A10 checks passed.
- **Context & Problem Statement**:
  1. ~~Clippy and rustfmt fail on existing code, so CI runs them as advisory only.~~ Done 2026-11-24 (Rust 1.100): `cargo fmt --all`; fixed `unnecessary_cast` (client and admin `Clock`), unused `DbSessionRow.token_hash` (dropped from the struct and the two SELECTs), `cloned_ref_to_slice_refs` (`auth/jwt.rs` test), `let_unit_value` (`auth/password.rs` test); allowed `result_large_err` on `authenticate_from_parts` (axum rejection type); moved `pbkdf2` to non-wasm dependencies. CI fmt and clippy steps are now blocking.
  2. client: enforce an `https://` scheme on `JWKS_URL` in staging and prod. SPEC-003b p5 completed the `TURNSTILE_VERIFY_URL` guard and redirect refusal.
  3. Structured, PII/token-redacted security logs for `401` / `403` / `429` / `503`. (Partly done 2026-11-25: every 5xx with an internal detail is logged server-side with its request id, in both Workers.) SPEC-003b p5 added bounded events for customer reading denial, intake and scheduled cleanup.
  4. admin: `handle_login` returns before PBKDF2 when the email is unknown, a small timing difference between unknown emails and wrong passwords. Run a dummy verification.
  5. `cargo-audit` is not in CI.
     - 2026-12-10: The SPEC-003a exact-lock OSV scan closed its `serde_json` and `ws` findings. Four existing Worker findings remain. Review `chrono` maintenance and the SDK `url` origin path. Check `crypto-bigint` against admin ES256 signing and assess an upgrade for the JWT `rsa` dependency, which the current application uses for public-key verification. Re-run the host, wasm32 and local Worker checks with any dependency changes. [Inventory and applicability](docs/plan-records/SPEC-003a/SPEC-003a-REVERIFICATION-REPORT.md#current-dependency-inventory)
- **Proto-Spec Sketch (Suggested Approach)**:
  - Items 2–5 as one small maintenance PR.
- **Graduation / Promotion Criteria**:
  - Items 2–5 before the first prod deploy.

### [TODO-007] Argon2id Password Hashing Upgrade (Workers Paid Tier)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-15
- **Discovered By / During**: SPEC-001 Spectre Audit (`D03`)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: The Workers Free tier (10 ms CPU) cannot run memory-hard Argon2id; WebCrypto PBKDF2-HMAC-SHA256 (100,000 iterations) + `PASSWORD_PEPPER` fits.
- **Context & Problem Statement**:
  If the project moves to Workers Paid before replacing password login with Cloudflare Access (`TODO-013`), upgrade hashes lazily on login from `$pbkdf2-sha256-peppered$...` to Argon2id (16 MiB, t=2, p=1).
- **Proto-Spec Sketch (Suggested Approach)**:
  - Argon2id hasher/verifier behind versioned hash-prefix dispatch.
- **Graduation / Promotion Criteria**:
  - Only if Workers Paid is active while email + password is still the primary login.

### [TODO-008] Scheduled D1 Session & Retiring-JWK Cleanup Cron
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-16
- **Discovered By / During**: SPEC-001 Planning
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Expired rows are inert because every read checks `expires_at`.
- **Context & Problem Statement**:
  Expired `sessions` rows and old `retiring` keys in `jwks_keys` accumulate.
- **Proto-Spec Sketch (Suggested Approach)**:
  - `[triggers] crons` + `#[event(scheduled)]` handler: delete expired sessions beyond a retention window; move expired `retiring` keys to `revoked`.
- **Graduation / Promotion Criteria**:
  - When auth traffic grows, or before the `TODO-013` cutover.

### [TODO-010] Pagination for Public Master-Data List Endpoints
- **Status**: `PROPOSED`
- **Service**: client
- **Discovered On**: 2026-11-20
- **Discovered By / During**: `SPEC-002` scoping (Spectre)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: `SPEC-002` mirrors today's frontend JSON shapes (78 cards) and relies on caching.
- **Context & Problem Statement**:
  Card and daily-content lists are returned whole. As content grows, the frontend may want to lazy-load pages.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Optional pagination parameters (offset or cursor, to be decided), keeping the unpaginated response backward compatible; cache keys include the parameters.
- **Graduation / Promotion Criteria**:
  - When the frontend needs lazy loading, or a list response becomes noticeably slow or large.

### [TODO-011] Cache Invalidation on Admin Edit for Public Master Data
- **Status**: `PROPOSED`
- **Service**: both
- **Discovered On**: 2026-11-21
- **Discovered By / During**: `SPEC-002` scoping (Spectre + Researcher)
- **Priority**: `P2 (Medium)`
- **Why Not Now?**: `SPEC-002` ships a plain 10-minute TTL (`Cache-Control: public, max-age=600`, D05). Edits may take up to 10 minutes to reach customers.
- **Context & Problem Statement**:
  `admin` and `client` are separate Workers on `*.workers.dev`; `caches.default` is a no-op there and per-colo anyway; KV propagates in 60 s or more. Research: [docs/researches/2026-11-20-workers-cache-invalidation.md](docs/researches/2026-11-20-workers-cache-invalidation.md).
- **Proto-Spec Sketch (Suggested Approach)**:
  - Option A: `content_version` row bumped in the same D1 `batch()` as every admin write; client returns `ETag` + `Cache-Control: no-cache` and answers `304` on match.
  - Option B: Workers Cache on `client` + admin-to-client purge over a JWT-authenticated service binding (needs a workers-rs spike).
- **Graduation / Promotion Criteria**:
  - When 10-minute staleness bothers the reader or owner, or a custom domain is attached.

### [TODO-012] Content Studio Job Queue (Mac Pull Worker) & Social Center
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-15
- **Discovered By / During**: SPEC-001 Scoping (from `../docs/context/06` and `../docs/reference/social-center.md`)
- **Priority**: `P2 (Medium)`
- **Why Not Now?**: Needs the private R2 bucket and admin auth in production first.
- **Context & Problem Statement**:
  Durable job state for Blender/ffmpeg video pipelines, pulled by the owner's Mac with a scoped token, plus Social Center Meta OAuth/analytics and competitor research.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Cloudflare Queues or D1 lease-based jobs + R2 artifact manifests + encrypted Meta OAuth token storage.
- **Graduation / Promotion Criteria**:
  - When Content Studio or Social Center work starts in `frontend-admin/`.

### [TODO-013] Cloudflare Access Zero Trust Migration & Key Rotation Automation
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-15
- **Discovered By / During**: SPEC-001 Auth Design (`D03`)
- **Priority**: `P2 (Medium)`
- **Why Not Now?**: Phase 1 uses email + password for about 3 admin users.
- **Context & Problem Statement**:
  Replace email + password with Cloudflare Access JWT verification, and/or automate scheduled JWKS rotation.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Point the JWKS verifier at the Cloudflare Access `certs` URL and validate `Cf-Access-Jwt-Assertion`, mapped to `users.email` / `role`.
- **Graduation / Promotion Criteria**:
  - When Cloudflare Access is provisioned for the admin team.

### [TODO-014] Cloudflare Ingestion Pipeline (needs spec)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-20
- **Discovered By / During**: Cloudflare deployment prep (worktree `backend-cloudflare-deploy`)
- **Priority**: `P2 (Medium)`
- **Why Not Now?**: No ingestion pipeline exists and its shape is an architecture decision. Scope is not defined.
- **Context & Problem Statement**:
  Deployment prep was requested "with ingestion". Candidates: R2 `PRIVATE_STORAGE` upload event → Queue → consumer Worker; or RAG / knowledge-release ingestion (see `TODO-002`, `TODO-003`).
- **Graduation / Promotion Criteria**:
  - The owner confirms the ingestion scope; Spectre drafts a spec and logs the decision.

### [TODO-015] Apply SPEC-002 section 4.5 limits to seed data (`PROTO-SEED-LIMITS`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-25
- **Discovered By / During**: SPEC-002a plan p1 (`tools/seed-build`), plan audit
- **Priority**: `P3 (Low)`
- **Why Not Now?**: SPEC-002 section 4.5 belongs to SPEC-002b; the same rules should be shared with the admin validators once they exist.
- **Context & Problem Statement**:
  `seed-build` rejects dropped fields, unknown fields, control characters and cross-file inconsistencies, but not the length, key-regex, card-id-regex, `art` pattern or `sha256` format limits of section 4.5.
- **Graduation / Promotion Criteria**:
  - SPEC-002b validators exist; move the limits into one shared place and call it from `seed-build`.

### [TODO-016] Enforce art consistency in the database (`PROTO-ART-FK`)
- **Status**: `PROPOSED`
- **Service**: both
- **Discovered On**: 2026-11-25
- **Discovered By / During**: SPEC-002a plan p1 (migration 0002), plan audit (owner decision: not enforced in the DDL)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Spec section 6 Schema does not list it. `seed-build` checks D09 item 5 and SPEC-002b validates it in code. A composite FK changes how SPEC-002b must order or defer card art updates.
- **Context & Problem Statement**:
  D09 item 5 (an art entry's `art` equals its card's `art`; a card with `art: null` has no art entry) is not a database constraint.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Unique index on `cards (id, art)` plus composite FK `card_art (card_id, art) REFERENCES cards (id, art)`; SPEC-002b updates both tables in one D1 batch.
- **Graduation / Promotion Criteria**:
  - A write path in SPEC-002b shows the code-level check is not enough.

### [TODO-017] Pin CI wrangler with a committed lockfile (`PROTO-NPM-LOCK`)
- **Status**: `PROPOSED`
- **Service**: both
- **Discovered On**: 2026-11-25
- **Discovered By / During**: SPEC-002a plan p1 (CI job `d1-tests`), plan audit
- **Priority**: `P3 (Low)`
- **Why Not Now?**: The deploy workflow already uses an unlocked `npm install`; changing both is a CI hardening task outside SPEC-002a.
- **Context & Problem Statement**:
  `d1-tests` pins `wrangler@4.168.0` by version only (no lockfile, transitive dependencies float).
- **Progress (2026-12-10, SPEC-003a p4/02)**: `backend-ci.yml` installs the locked Wrangler graph with `npm ci` for local D1. Both local D1 harnesses use that installed binary. The deploy workflow is the remaining part of this item.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Commit `package.json` and `package-lock.json`, use `npm ci` in `backend-ci.yml` and `backend-deploy.yml`; optionally add `cargo deny`.
- **Graduation / Promotion Criteria**:
  - Next CI hardening pass (with `TODO-006`).

### [TODO-018] Pre-rendered body for hot master-data endpoints (`P2-PS1`)
- **Status**: `PROPOSED`
- **Service**: client
- **Discovered On**: 2026-11-25
- **Discovered By / During**: SPEC-002a plan p2 (battleground B1), plan audit
- **Priority**: `P2 (Medium)`
- **Why Not Now?**: Workers Cache (D13) makes misses rare and the row-by-row assembly (Option B) is expected to fit 10 ms. The staging CPU measurement decides. It would duplicate the assembly rules.
- **Staging measurement (2026-11-26)**: miss CPU `/v1/cards` p50 9 / p90 33 / p99 45 ms, `/v1/daily-cards` p50 10 / p90 20 / p99 41 ms (50 requests each, `wrangler tail`), all `ok`, no error 1102. Above the 10 ms target at p90/p99. Owner decision 2026-11-26 (D14): accept for now and watch (`TODO-020`); revisit before the production frontend reads the API or on the first error 1102.
- **Context & Problem Statement**:
  `/v1/cards` (255 KB) and `/v1/daily-cards` (359 KB) may exceed 10 ms CPU on a miss on the Free plan.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Render the whole body in SQL (battleground Option C), or store a pre-rendered JSON blob updated by the seed and admin writes.
- **Graduation / Promotion Criteria**:
  - Staging p99 CPU of a miss is above about 8 ms (owner decides between this and the Paid plan).

### [TODO-019] Contract conformance test from `openapi.yaml` (`P2-PS2`)
- **Status**: `PROPOSED`
- **Service**: client
- **Discovered On**: 2026-11-25
- **Discovered By / During**: SPEC-002a plan p2, plan audit
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Needs YAML and JSON Schema dev-dependencies (build time on the 8 GB Mac). D12 validated the shapes and key-set tests cover dropped or extra fields.
- **Context & Problem Statement**:
  Responses are checked by hand-written key-set assertions, not against the contract schemas.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Validate each response body against the `openapi.yaml` schemas with a JSON Schema validator in CI.
- **Graduation / Promotion Criteria**:
  - The contract changes again, or a conformance bug slips through.

### [TODO-020] Cache observability for master-data endpoints (`P2-PS3`)
- **Status**: `PROPOSED`
- **Service**: client
- **Discovered On**: 2026-11-25
- **Discovered By / During**: SPEC-002a plan p2, plan audit
- **Priority**: `P3 (Low)`
- **Why Not Now?**: One manual staging check before the frontend switch is enough.
- **Context & Problem Statement**:
  No dashboard shows the Workers Cache hit ratio or the CPU of a miss per endpoint.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Use Workers Analytics or the GraphQL API to chart hit ratio and CPU time per endpoint.
- **Graduation / Promotion Criteria**:
  - The frontend reads master data from the API in production.

### [TODO-021] Cross-origin write to a master-data path answers 403, not 405 (`V-PS1`)
- **Status**: `PROPOSED`
- **Service**: client
- **Discovered On**: 2026-11-26
- **Discovered By / During**: SPEC-002a verification (OWASP A05 review of `middleware/security.rs`)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: The behavior is the stricter, safe SPEC-001 CSRF guard and no browser flow depends on it. D12 and the contract only describe same-origin and allowlisted-origin writes.
- **Context & Problem Statement**:
  A POST, PUT, PATCH or DELETE that carries an `Origin` not on the allowlist is rejected with `403 FORBIDDEN` by the security pipeline before routing, so it never reaches the 405 fallback. Scenario 6 and D12 say writes on a known path return 405. The tests cover no-Origin and allowlisted-Origin writes only.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Add one sentence to `docs/api/client/openapi.yaml` (errors section) and one test: POST `/v1/cards` with `Origin: https://evil.example.com` returns 403 with the envelope and `no-store`, and does not read D1.
- **Graduation / Promotion Criteria**:
  - The next change to the client contract or the security pipeline.

### [TODO-022] Replace every `unsafe` no-op waker with `Waker::noop()` (`V-PS2`)
- **Status**: `PROPOSED`
- **Service**: client
- **Discovered On**: 2026-11-26
- **Discovered By / During**: SPEC-002a verification (standards audit, grep for `unsafe`)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Test-only code, harmless, and outside the SPEC-002a acceptance criteria.
- **Context & Problem Statement**:
  `block_on` in `client/tests/support/mod.rs` builds a `Waker` with `unsafe { Waker::from_raw(...) }`. The workspace sets `rust-version = "1.85"`, and `Waker::noop()` is stable since 1.85, so the `unsafe` block is not needed.
  Extended 2026-11-30 (SPEC-002b verification): the same `unsafe` waker was copied into `admin/src/routes/health.rs`, `admin/src/master_data/extract.rs` (test modules) and `admin/tests/spec_002b/common.rs`, and older copies sit in `admin/src/auth/password.rs`, `admin/tests/spec_001_scenarios.rs`, `client/src/security/turnstile.rs` and `client/tests/spec_001_scenarios.rs`. `admin/tests/spec_002b_integration/surface.rs` already uses `Waker::noop()`.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Use `Context::from_waker(Waker::noop())` in every copy (or one shared test helper), rerun `cargo test --workspace` and both clippy runs.
- **Graduation / Promotion Criteria**:
  - Next time any of these test helpers is edited, or as one small cleanup commit.

### [TODO-023] DB-level guard against `category = 'love'` situations (`PS-P2-01`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `PS-P2-01` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: SPEC-002b says the schema needs no change, and a migration needs a new decision. The validator and the main-statement condition already reject it (scenario 15).
- **Context & Problem Statement**:
  A CHECK or trigger on `situations` (new migration plus a decision) so a validator bug cannot store a love situation that would shadow the derived love situations.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Add a `CHECK (category IS NOT 'love')` or an insert and update trigger in a new migration, with a D-record, and one D1 test that a direct `INSERT` fails.
- **Graduation / Promotion Criteria**:
  - The first bug or manual SQL edit that stores a love situation, or the next migration.

### [TODO-024] Single-row reads on the update paths of taxonomy writes (`PS-P2-02`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `PS-P2-02` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: The cost is small at these table sizes and the read helper is shared with the GETs.
- **Context & Problem Statement**:
  The four taxonomy updates call `read::admin_reading_config(db)` (up to 6 statements) only to find one stored row.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Add one-row `SELECT`s per entity (p4 already uses `query_rows` with `row_json`) and use them in `update_category`, `update_situation`, `update_suggestion` and `update_position`.
- **Graduation / Promotion Criteria**:
  - D1 statement budget becomes tight, or the lists grow.

### [TODO-025] Hoist the repeated write shapes of entity files (`PS-P2-03 and P4-PS-1`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `PS-P2-03 and P4-PS-1` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Each file owns its static SQL, and a macro or generic helper would hide the strings the D1 tests pin.
- **Context & Problem Statement**:
  Each entity file repeats a create, update and delete builder shape (p2) and a small path-key check in its route file; `write_ctx` itself is already shared in `routes/mod.rs`.
- **Proto-Spec Sketch (Suggested Approach)**:
  - After SPEC-002b, move the shared route helpers (`path_key`) into `routes/mod.rs`; keep SQL per entity.
- **Graduation / Promotion Criteria**:
  - A third copy of the same helper is needed, or a new entity is added.

### [TODO-026] Limits on record counts and on the ignored `missing_fields` size (`PS-P2-04 and P4-PS-3`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `PS-P2-04 and P4-PS-3` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Out of scope for SPEC-002b; the category delete is constant size and the field is harmless.
- **Context & Problem Statement**:
  Nothing bounds how many categories, situations or suggestions an admin can create, and `missing_fields` on a daily write is accepted and ignored but bounded only by the 64 KiB body cap.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Add maximum counts per collection in the validators (with a contract change) and a length bound for `missing_fields`.
- **Graduation / Promotion Criteria**:
  - A UI or script creates enough records to slow the reads, or the contract is revised.

### [TODO-027] Public view check of scenario 22 (`PS-P2-05`)
- **Status**: `PROPOSED`
- **Service**: both
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `PS-P2-05` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: The check needs the client assembly code, which `admin` cannot link (D16).
- **Context & Problem Statement**:
  Scenario 22 is asserted on the admin write side only (love situations move to the uncategorized list); the public read model is checked by SPEC-002a scenario A1.
- **Proto-Spec Sketch (Suggested Approach)**:
  - A small cross-crate test or a smoke step that deletes category `love` on a throwaway state and reads `uncategorized_situations` through the client Worker. Related to `TODO-019`.
- **Graduation / Promotion Criteria**:
  - The public read model or the category delete changes.

### [TODO-028] Retry on a concurrent change instead of 503 (`P3-PS1`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `P3-PS1` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: D06 and about 3 admins make it rare; nothing persists, so a client retry is safe.
- **Context & Problem Statement**:
  A batch that applied nothing and that no rule explains (a change between the two reads) answers 503.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Re-run the read and the check once before answering 503.
- **Graduation / Promotion Criteria**:
  - A 503 of this kind is seen in the logs.

### [TODO-029] Normalized write responses (`P3-PS2`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `P3-PS2` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: The contract allows the current shape; normalizing needs the key list on create and one more read per write.
- **Context & Problem Statement**:
  POST and PUT answer with the accepted record, while GET returns every current love-status key (with `null`).
- **Proto-Spec Sketch (Suggested Approach)**:
  - Return the stored record in the GET shape from POST and PUT of cards and daily entries.
- **Graduation / Promotion Criteria**:
  - The admin UI needs the full map after a write.

### [TODO-030] Card rename helper (`P3-PS3`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `P3-PS3` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: No admin UI exists yet and the spec defines rename as a manual sequence.
- **Context & Problem Statement**:
  Keys are immutable, so renaming a card means create, move the daily and art entries, then delete.
- **Proto-Spec Sketch (Suggested Approach)**:
  - One endpoint or a documented script that does the three steps in one batch.
- **Graduation / Promotion Criteria**:
  - The admin UI needs a rename.

### [TODO-031] Compute changed fields in SQL (`P4-PS-2`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `P4-PS-2` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Needs a second diff implementation and long SQL (battleground 01 of p4); p1 also chose the pre-read.
- **Context & Problem Statement**:
  Audit `changed_fields` come from a Rust pre-read and diff (`write::changed_fields`); a SQL diff would need no pre-read.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Compute the diff inside the audit statement from the old and new values.
- **Graduation / Promotion Criteria**:
  - The pre-read becomes a statement-budget or latency problem.

### [TODO-032] Formatting D1 errors with `{e}` in the SPEC-001 admin adapter (`PS-p1-1`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `PS-p1-1` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: No current call does it.
- **Context & Problem Statement**:
  `worker_env.rs` builds 503 details with `format!("...: {e}")` on `worker::Error`, which is safe, but a future `{}` on a bare `D1Error` throws in wasm.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Add a review rule or a helper that formats D1 errors with `Debug`.
- **Graduation / Promotion Criteria**:
  - A new adapter formats a D1 error.

### [TODO-033] Per-key order of admin love-status maps (`PS-p1-2`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `PS-p1-2` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: The contract does not fix an order for admin maps.
- **Context & Problem Statement**:
  Admin maps serialize alphabetically (`BTreeMap`) while the public maps follow love-status order.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Serialize admin maps in the daily or reading order of the statuses.
- **Graduation / Promotion Criteria**:
  - The admin UI wants screen order.

### [TODO-034] Wrangler statement splitting in the `d1_write` harness (`PS-p1-3`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `PS-p1-3` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: p1 tests use no such text; p2 to p4 keep test texts free of `;` (p4 also tests quotes, JSON and SQL text).
- **Context & Problem Statement**:
  A literal with `;` inside text relies on wrangler's SQL splitter respecting quotes in `run_stmts`.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Verify the splitter with a text that contains `;`, or run each statement through `--command`.
- **Graduation / Promotion Criteria**:
  - A test needs a text with `;`.

### [TODO-035] Smoke coverage of 403 and 503 (`P5-PS1`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `P5-PS1` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Both need a test-only hook in the Worker or a signed test token; host and `d1_write` tests cover them (scenarios 9, 10, 25).
- **Context & Problem Statement**:
  `make smoke-admin-local` cannot test 403 (login refuses `user` and inactive accounts, so no token exists) or 503 (no failure injection).
- **Proto-Spec Sketch (Suggested Approach)**:
  - A dev-only token minting route or a failure switch, behind `ENVIRONMENT = dev`.
- **Graduation / Promotion Criteria**:
  - A 403 or 503 regression slips past the host tests.

### [TODO-036] Explicit 405 responses in `openapi.yaml` (`P5-PS2`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `P5-PS2` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: About 30 contract edits for no behavior change; needs a decision.
- **Context & Problem Statement**:
  D15 states the 405 rule once in `info.description`; a shared `MethodNotAllowed` response referenced from every path would let generated clients see it.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Add the response component and reference it from every path.
- **Graduation / Promotion Criteria**:
  - A generated client is introduced.

### [TODO-037] `--persist-to` and a password environment variable in `tools/create-user` (`P5-PS3`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `P5-PS3` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: A tool change outside SPEC-002b; the snapshot approach is safe.
- **Context & Problem Statement**:
  The admin smoke could use an isolated state and drop the snapshot and restore logic.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Add both options to `tools/create-user` and use `--persist-to` in `scripts/smoke-admin-master-data.sh`.
- **Graduation / Promotion Criteria**:
  - The snapshot restore fails in practice or the smoke is run in CI.

### [TODO-038] A CI job for the admin smoke (`P5-PS4`)
- **Status**: `PROPOSED`
- **Service**: both
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `P5-PS4` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Needs `worker-build` and wrangler in CI and several minutes of build; the D1 SQL tests already run in `d1-tests`.
- **Context & Problem Statement**:
  The local smoke is the owner's pre-deploy check and is not in CI.
- **Proto-Spec Sketch (Suggested Approach)**:
  - A manual or nightly workflow that runs `make smoke-admin-local`.
- **Graduation / Promotion Criteria**:
  - A deploy breaks that the host and D1 tests did not catch.

### [TODO-039] Generate the `ROUTES` table of `surface.rs` from the contract (`P5-PS5`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-27
- **Discovered By / During**: SPEC-002b plan audit (candidate `P5-PS5` of the SPEC-002b plans)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Needs a YAML parser dependency or a build step for little gain. Related to `TODO-019`.
- **Context & Problem Statement**:
  Today the test hardcodes the route table and a drift test compares it with `openapi.yaml`.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Generate the table in a build step, or fold it into the conformance test of `TODO-019`.
- **Graduation / Promotion Criteria**:
  - `TODO-019` is graduated.

### [TODO-040] Resolve the `#[allow(clippy::result_large_err)]` in `admin/src/middleware/auth.rs` (`V2B-PS1`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-30
- **Discovered By / During**: SPEC-002b verification (gb-verify)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Pre-existing since SPEC-001; not a security issue.
- **Context & Problem Statement**:
  `admin/src/middleware/auth.rs:23` has `#[allow(clippy::result_large_err)]`. `docs/knowledges/code-standards.md` says never `#[allow]`, with `dead_code` in two test-support modules as the only documented exception.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Box the rejection (`Result<_, Box<Response>>`) and drop the attribute, or
  - add it to the documented exceptions with the reason.
- **Graduation / Promotion Criteria**:
  - Next change to `middleware/auth.rs`.

### [TODO-041] One path-key check helper for master-data routes and adapters (`V2B-PS2`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-30
- **Discovered By / During**: SPEC-002b verification (gb-verify)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: The check is duplicated, not missing; behavior is correct and tested (scenario 16).
- **Context & Problem Statement**:
  `master_data::extract::ensure_path_key` is used only by its own tests. The route handlers and both adapters repeat the body-key vs path-key comparison inline (`routes/categories.rs`, `memory_master_data/categories.rs`, D1 `update_category`, cards). Removing the route check alone keeps the tests green because the adapters repeat it, so no test proves each layer on its own.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Use `ensure_path_key` in every handler (or delete it and fix the doc comment in `store.rs`).
  - Add a route-level test that fails when only the route check is removed.
- **Graduation / Promotion Criteria**:
  - Next taxonomy or card route change, or `TODO-025`.

### [TODO-042] Convention for step checkboxes inside plan task files (`V2B-PS3`)
- **Status**: `PROPOSED`
- **Service**: both
- **Discovered On**: 2026-11-30
- **Discovered By / During**: SPEC-002b verification (gb-verify)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Process only; the overview checklists were kept.
- **Context & Problem Statement**:
  SPEC-002b executors ticked the task rows in each `00_OVERVIEW.md` but none of the 136 step checkboxes inside the task files. Archived plans therefore show unticked steps.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Decide: executors tick steps, or task templates drop step checkboxes and keep only the overview list.
  - Update `.gb-sdlc/templates/task.md` and the executor preset accordingly.
- **Graduation / Promotion Criteria**:
  - Before the next `gb-plan`.

### [TODO-043] 413 coverage for PUT and for a chunked body without `Content-Length` (`V2B-PS4`)
- **Status**: `PROPOSED`
- **Service**: admin
- **Discovered On**: 2026-11-30
- **Discovered By / During**: SPEC-002b verification (gb-verify)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: The cap is enforced for every method in middleware; only the test is narrow.
- **Context & Problem Statement**:
  Scenario 13 proves 413 only through `POST /v1/admin/cards` with a body that has `Content-Length`. The second cap path (buffered body, `axum::body::to_bytes` in `security.rs`) has no test for a chunked body without `Content-Length`, and no PUT case.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Add one PUT case and one chunked-body case to `foundation.rs`.
- **Graduation / Promotion Criteria**:
  - Next edit of `middleware/security.rs`.

### [TODO-044] Shorten `make test-d1` (about 21 minutes) (`V2B-PS5`)
- **Status**: `PROPOSED`
- **Service**: both
- **Discovered On**: 2026-11-30
- **Discovered By / During**: SPEC-002b verification (gb-verify)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Correct, only slow.
- **Context & Problem Statement**:
  `make test-d1` took about 21 minutes on 2026-11-30 (d1_write 1078 s) because each test runs its own `wrangler d1` process with `--test-threads=1`.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Batch fixtures per module, or reuse one seeded database per module with restore between tests.
  - Or add a CI timeout note. Related: `TODO-034`, `TODO-038`.
- **Graduation / Promotion Criteria**:
  - When CI time or local iteration speed becomes a problem.

### [TODO-045] Smoke scripts stop Workers with `pkill -f`: document the port caveat (`V2B-PS6`)
- **Status**: `PROPOSED`
- **Service**: both
- **Discovered On**: 2026-11-30
- **Discovered By / During**: SPEC-002b verification (gb-verify)
- **Priority**: `P3 (Low)`
- **Why Not Now?**: Fine on the owner's own machine.
- **Context & Problem Statement**:
  `scripts/smoke-admin-master-data.sh` stops Workers with `pkill -f "wrangler dev --ip 127.0.0.1 --port N"`. On a machine with an unrelated `wrangler dev` on ports 8788 or 8789 it would stop that process too.
- **Proto-Spec Sketch (Suggested Approach)**:
  - Note the caveat in `docs/deployment.md`, or track the PIDs the script starts and kill only those.
- **Graduation / Promotion Criteria**:
  - Before the smoke runs on a shared machine or in CI (`TODO-038`).

### [TODO-046] Cache verified immutable reading releases when measurements justify it
- **Status** `PROPOSED`
- **Service** client
- **Discovered on** 2026-12-11 in the [SPEC-003b p1 plan](docs/plan-records/SPEC-003b-p1-release-session-store/00_OVERVIEW.md)
- **Priority** P2 (Medium)
- Measure cold reads, query count and Worker CPU and memory with representative approved releases. If reload cost warrants a cache, key a bounded cache by verified release ID and digest. Retain the current activation check when committing a new draw.

### [TODO-047] Reconcile held Clef reservations with attributable provider billing
- **Status** `PROPOSED`
- **Service** client
- **Discovered on** 2026-12-11 in the [SPEC-003b p2 plan](docs/plan-records/SPEC-003b-p2-intake-policy-quota/00_OVERVIEW.md)
- **Priority** P2 (Medium)
- Define how an owner can close an unresolved reservation when provider usage can be attributed to the exact call and UTC billing day. Decide what evidence to retain. D41 keeps unverified reservations charged against the available budget. [D41](docs/decisions/D41.md)

### [TODO-048] Blob type CHECKs on release digest and chunk columns
- **Status** `PROPOSED`
- **Service** both
- **Discovered on** 2026-12-12 in the [SPEC-003c p1 plan](docs/plan-records/SPEC-003c-p1-release-store-core/00_OVERVIEW.md)
- **Priority** P3 (Low)
- Add `typeof(...) = 'blob'` CHECKs for `knowledge_releases.payload_digest`, `knowledge_evidence.value_digest` and `knowledge_chunks.payload`. It is a schema change outside SPEC-003c. The planner tests and the p3 real-D1 tests check the stored type today.

### [TODO-049] Consistent and paged reads of releases above one chunk page
- **Status** `PROPOSED`
- **Service** both (admin Worker, `knowledge-local`)
- **Discovered on** 2026-12-12 in the SPEC-003c p1, p2 and p3 plans
- **Priority** P3 (Low)
- A release above 64 chunks (2 MiB) is read in several batches, so a concurrent replace can make one read return `Corrupt` (500 once). The CLI needs one Wrangler process per extra page, and a full launch release has a few thousand evidence rows read in one statement. Options: one automatic re-read on `Corrupt`, a single-batch read, paged evidence reads, a one-script multi-page read in the CLI. Revisit after the upload measurement gate gives real release sizes.

### [TODO-050] `knowledge-local` verbs for review and publication
- **Status** `PROPOSED`
- **Service** tools
- **Discovered on** 2026-12-12 in the [SPEC-003c p2 plan](docs/plan-records/SPEC-003c-p2-knowledge-local-repoint/00_OVERVIEW.md)
- **Priority** P3 (Low)
- `Store` has submit, reopen, edit, confirm, copy, publish and rollback, but the binary exposes only `import` and `preview`. D55 keeps the CLI a local preview tool and sends staging and production work to the admin API, so add verbs only if local rehearsal of the review flow proves useful.

### [TODO-051] Staging smoke test of the wasm D1 binding path for release uploads
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-12 in the [SPEC-003c p3 plan](docs/plan-records/SPEC-003c-p3-admin-release-store/00_OVERVIEW.md)
- **Priority** P2 (Medium)
- The `Uint8Array` blob binding is covered by a planning spike and by local D1 through literal SQL, not through the wasm `worker::D1` path. Run it on staging together with the 2 MB CPU and D1 write measurement that the runbook gate requires. Needs the owner's authorization (cloud state).

### [TODO-052] Streaming validation of release uploads
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-12 in the [SPEC-003c p4 plan](docs/plan-records/SPEC-003c-p4-admin-release-routes/00_OVERVIEW.md)
- **Priority** P3 (Low)
- The middleware buffers up to 2 MiB before the handler. A streaming parser would cut peak memory. 2 MiB fits the Worker's memory, and the CPU measurement (D53) comes first.

### [TODO-053] `ETag` and `If-Match` for release revisions
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-12 in the SPEC-003c p4 plan
- **Priority** P3 (Low)
- Standard HTTP preconditions could replace the `revision` query and body fields. D58 fixed the current shape; revisit when an admin UI exists.

### [TODO-054] Owner publish dry run against the current active release
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-12 in the SPEC-003c p4 plan
- **Priority** P3 (Low)
- A dry-run endpoint would return the readiness report against the current active pointer. The release read already returns the same report, so add this only if the admin UI needs a single call.

### [TODO-055] Retention for release and trace-read audit events
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-12 in the [SPEC-003c p5 plan](docs/plan-records/SPEC-003c-p5-owner-trace-contract/00_OVERVIEW.md)
- **Priority** P2 (Medium)
- `knowledge.reading.trace_read` rows grow with every owner view, and release write events grow with every upload. Spec section 6 excludes a retention job. Define the period, the job and any export before the audit table grows large.

### [TODO-056] Stored `needs_owner` flag for the owner reading list
- **Status** `PROPOSED`
- **Service** both
- **Discovered on** 2026-12-12 in the SPEC-003c p5 plan
- **Priority** P3 (Low)
- A column or partial index written by the client would make the `needs_owner` filter an index lookup. The current probe is bounded by the 30-day window, and a flag needs a migration and a client write-path change.

### [TODO-057] Dedicated key for the reading-list cursor
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-12 in the SPEC-003c p5 plan
- **Priority** P3 (Low)
- The cursor key derives from `KEY_ENCRYPTION_KEY`, so rotating that key invalidates open cursors (the list restarts at page one). A separate secret would remove the coupling.

### [TODO-058] Shared guarded audit planner for owner reads in `backend-knowledge-store`
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-12 in the SPEC-003c p5 plan and plan audit
- **Priority** P3 (Low)
- The trace-read audit insert is guarded by the reading's existence and lives in the admin Worker, because the shared crate's unconditional builder was removed. If a second reader of owner-only data appears, move one guarded builder into the shared crate.

### [TODO-059] Retire the CLI-only `StaleEvidence` check in `knowledge-local`
- **Status** `PROPOSED`
- **Service** tools
- **Discovered on** 2026-12-12 in the SPEC-003c plan audit
- **Priority** P3 (Low)
- The shared guards do not compare the evidence generation (p1 Battleground), so `Publication::commit` carries a CLI-only pre-check to keep the existing `StaleEvidence` behavior and test. If the CLI stays a single-operator preview tool, drop the check, the error variant and the workflow assertion together.


### [TODO-060] Strengthen the HTTP cursor tamper test
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S1)
- **Priority** P3 (Low)
- In `admin/tests/spec_003c_readings.rs::scenario_33_tampered_or_foreign_cursor_is_rejected`, flip a character inside the tag and one inside the `started_at` region, so the test fails if `verify_slice` is dropped. Removing the HMAC check kept this test green during verification; only the two `cursor` unit tests failed.

### [TODO-061] Reject unauthenticated oversized release uploads before buffering
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S2)
- **Priority** P3 (Low)
- The request-size middleware buffers up to 2 MiB on `PUT /v1/admin/knowledge/releases/{id}` before the auth extractor runs, so an anonymous caller gets 413 before 401. Check for a bearer token first, or move the 2 MiB read behind auth (OWASP A04); weigh against the "413 before parsing" rule.

### [TODO-062] Owner and reading routes in the admin smoke
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S3)
- **Priority** P2 (Medium)
- Extend `scripts/smoke-admin-master-data.sh` with an owner user, a rules-only synthetic release with confirmation, owner 403 and 409 paths, seeded synthetic readings (list, cursor, `needs_owner`, trace, uniform 404, audit counts) and a complete synthetic 312-row release for owner publish and rollback success on the Worker runtime. The ad hoc script used in SPEC-003c verification is a starting point.

### [TODO-063] Run the `reading-policy-local` ignored test in `make test-d1-reading`
- **Status** `PROPOSED`
- **Service** client
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S4)
- **Priority** P3 (Low)
- Add `cargo test --locked -p backend-client --bin reading-policy-local -- --ignored` to `make test-d1-reading`. Today `make test` ignores 160 tests and `make test-d1` runs 159; this is the one left to a manual step.

### [TODO-064] Fix the wasm32 clippy line in the gb-verify skill
- **Status** `PROPOSED`
- **Service** both
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S5)
- **Priority** P3 (Low)
- `.claude/skills/gb-verify/SKILL.md` lists `--exclude create-user` only, which fails on `knowledge-local`. Use the CI set: `--exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local`.

### [TODO-065] Automated OpenAPI reference and operationId check
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S6)
- **Priority** P3 (Low)
- `route_table_matches_contract_v0_4_0` compares paths and methods only. Add a test or script step that resolves every internal `$ref` and rejects duplicate `operationId`s, so SPEC-003c scenario 40 is machine-checked.

### [TODO-066] Admin-level pin assertion for publish and rollback
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S7)
- **Priority** P3 (Low)
- Add a D1 or memory test that creates a reading pinned to release B, rolls back to A (and publishes over it) and asserts the reading row and its release are unchanged (SPEC-003c scenarios 23 and 26), instead of relying on the SPEC-003b client test.

### [TODO-067] Bound the length of validator diagnostics in error details
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S8)
- **Priority** P3 (Low)
- Cap `record` and `field` in validator diagnostics returned in `details`, and test a nested unknown key, so an uploader cannot get large submitted key names reflected.

### [TODO-068] Dependency CVE scan before staging
- **Status** `PROPOSED`
- **Service** both
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S9)
- **Priority** P2 (Medium)
- Install `cargo audit` or `cargo deny`, run it, and run `npm audit` for `admin/package-lock.json`; record the result before the SPEC-003c staging deploy. Neither tool was available during verification.

### [TODO-069] Rate limits, audit retention and a dedicated cursor key for the new admin routes
- **Status** `PROPOSED`
- **Service** admin
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S10)
- **Priority** P3 (Low)
- Consider a per-user rate limit on the release and reading routes, the audit retention job (P5-PS1, see D54) and a dedicated cursor key instead of deriving from `KEY_ENCRYPTION_KEY` (P5-PS3).

### [TODO-070] Shorten `make test-d1`
- **Status** `PROPOSED`
- **Service** both
- **Discovered on** 2026-12-13 in the SPEC-003c verification (suggestion S11)
- **Priority** P3 (Low)
- `make test-d1` takes about 29 minutes serially (the 65-test `d1_write` suite alone about 10 minutes). Use parallel databases per test or add a quick subset target for CI feedback.

---

## 3. Graduated & Archived Proto-Specs

| ID | Title | Outcome |
| :--- | :--- | :--- |
| `TODO-001` (both) | Initial Feature Enhancements | Removed 2026-11-24: empty placeholder |
| `TODO-009` (admin) | Code Quality & Auth Hardening Follow-Ups | Merged into `TODO-006` on 2026-11-24 |
