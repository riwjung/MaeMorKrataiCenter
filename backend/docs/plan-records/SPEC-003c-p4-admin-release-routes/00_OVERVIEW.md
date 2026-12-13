# Plan 00: Overview & Task Manifest

- **Plan**: `SPEC-003c-p4-admin-release-routes` (estimate row 4)
- **Spec**: [SPEC-003c](../../specs/SPEC-003c-knowledge-admin-api.md) (APPROVED, `complex`), decisions D52 to D58
- **Estimate**: [SPEC-003c-ESTIMATE.md](../SPEC-003c-ESTIMATE.md) (Shared Contract section 3)
- **Created**: 2026-12-12
- **Status**: READY (plan audit ALIGNED 2026-12-12; global positions 21 to 26 in [SPEC-003c-PLAN-AUDIT.md](../SPEC-003c-PLAN-AUDIT.md))
- **Depends on (execution)**: p1 (`backend-knowledge-store`, engine-a `PublicationReport` and confirmation groups) and p3 (`KnowledgeAdminStore`, `AppPorts.knowledge`, memory and D1 adapters). p5 tasks 4 to 7 run after this plan.

## 1. Objective & Architecture Impact
The HTTP surface of the ten knowledge release operations on the admin Worker:

| Operation | Method and path | Role | Success |
| :--- | :--- | :--- | :--- |
| List | `GET /v1/admin/knowledge/releases` | admin, owner | 200 `{releases:[{release_id,state,revision,payload_bytes,digest}],active:{release_id\|null,generation}}` |
| Read | `GET /v1/admin/knowledge/releases/{id}` | admin, owner | 200 `{release_id,state,revision,readiness:{complete,missing,unconfirmed,issues}}` |
| Download | `GET .../{id}/content` | admin, owner | 200 `{release_id,state,revision,release}` |
| Upload | `PUT .../{id}?revision=n` or `?source=S` | admin, owner | 201 new, 200 replaced, `{release_id,state,revision}` |
| Delete draft | `DELETE .../{id}?revision=n` | admin, owner | 204 |
| Submit / reopen | `POST .../{id}/submit`, `/reopen` `{revision}` | admin, owner | 200 `{release_id,state,revision}` |
| Confirm | `POST .../{id}/confirmations` `{revision,review_ref,records?,groups?}` | admin, owner | 200 `{release_id,revision,confirmed}` |
| Publish | `POST .../{id}/publish` `{revision,active}` | owner | 200 `{active}` |
| Roll back | `POST .../{id}/rollback` `{active}` | owner | 200 `{active}` |

Changes:
- `ErrorEnvelope` and `AppError` gain an optional typed `details` (omitted when `None`, so every existing response is byte-identical); new 409 code `RELEASE_NOT_READY` (D58).
- `middleware::security::body_cap`: 2,097,152 bytes for `PUT /v1/admin/knowledge/releases/{id}` only, 65,536 bytes elsewhere (D54), checked before routing with CORS and security headers on the 413.
- `admin/src/knowledge/http_error.rs`: the one exhaustive mapping from p3's `KnowledgeError` to `AppError`.
- `admin/src/knowledge/dto.rs`: path, query and body parsing and validation, response projections.
- `admin/src/knowledge/release_routes.rs`: ten handlers, merged in `lib.rs` after the master-data routes.
- New host test binary `admin/tests/spec_003c_releases/` (44 tests) and a knowledge block in `scripts/smoke-admin-master-data.sh`.

No migration, no new crate, binding, secret or environment variable. p4 adds no Cargo dependency (A1).

## 2. Battleground Summary
- **Debate Record**: [01_ENVELOPE_CAP_ERRORS](../../battlegrounds/SPEC-003c-p4-admin-release-routes/01_ENVELOPE_CAP_ERRORS/debate.md) (two `sonnet` / `medium` contenders).
- **Winning Approach**: Option B. The port returns `Result<T, KnowledgeError>` with `KnowledgeError { Store(StoreError), Infra(AppError) }` (owned by p3, request R1, accepted); p4 owns one exhaustive `impl From<KnowledgeError> for AppError` with allow-listed `details`. Rejected: option A (port returns `AppError`), which would make p3 edit `error.rs` before p4, its contract owner, and lose typed failures in p3's tests.
- No other battleground: the cap mechanism (`body_cap(&Method, path)` in the existing middleware) and the route table are fixed by the Shared Contract; the remaining choices (query parsing through `Query::try_from_uri`, reuse of `MasterJson` and `respond`) follow existing repo patterns with no real alternative worth debating.

## 3. Interface Ledger
> Exact. Paths are under `backend/`. R* are requests to other plans (section 3c), A* are assumptions (section 3b).

| Task | Creates / modifies | Exports (name, signature) | Consumes (and where it comes from) |
| :--- | :--- | :--- | :--- |
| `01_ENVELOPE_CAP_ERRORS` | `admin/src/error.rs` (edits + tests); `admin/src/config.rs`; `admin/src/adapters/memory.rs` and `admin/src/adapters/worker_env.rs` (one `AppConfig` field line each); `admin/src/middleware/security.rs` (`body_cap`, tests); new `admin/src/knowledge/http_error.rs`; `admin/src/knowledge/mod.rs` (+`pub mod http_error;`) | `ErrorEnvelope.details: Option<serde_json::Value>` (`skip_serializing_if = "Option::is_none"`); `AppError.details: Option<Box<Value>>` (boxed, see Deviations); `AppError::with_details(self, Value) -> Self`; `AppError::release_not_ready(details: Value) -> Self` (409 `RELEASE_NOT_READY`); `config::MAX_UPLOAD_BYTES: usize = 2_097_152`; `AppConfig.max_upload_bytes: usize`; `middleware::security::body_cap(&AppConfig, &Method, &str) -> usize`; `knowledge::http_error::{state_str(&ReleaseState) -> &'static str, diagnostic_code(DiagnosticCode) -> &'static str, diagnostics_json(&[Diagnostic]) -> Value, readiness_json(&PublicationReport) -> Value, active_json(&Active) -> Value}`; `impl From<KnowledgeError> for AppError` | `KnowledgeError` (p3, R1); `StoreError` (p1, Shared Contract 3.1, A4); `Active`, `ReleaseState` (p1, A4); `PublicationReport` (p1, A5); `Diagnostic`, `DiagnosticCode` (repo engine-a) |
| `02_REQUEST_RESPONSE_DTOS` | new `admin/src/knowledge/dto.rs`; knowledge module file (+`pub mod dto;`) | `MAX_SAFE_INTEGER`, `REVIEW_REF_MAX_BYTES = 128`, `RECORD_KEY_MAX_BYTES = 256`; `parse_release_id(&str) -> Result<ReleaseId, AppError>`; `parse_query<T: DeserializeOwned>(&Uri) -> Result<T, AppError>`; `UploadQuery`, `UploadParams { expected_revision: Option<u64>, source: Option<ReleaseId> }`, `parse_upload_query(&Uri) -> Result<UploadParams, AppError>`; `DeleteQuery`, `parse_delete_query(&Uri) -> Result<u64, AppError>`; `RevisionInput { revision }`, `ActiveInput { release_id: Option<String>, generation: u64 }` + `to_active(&self) -> Result<Active, AppError>`, `PublishInput { revision, active }`, `RollbackInput { active }`, `ConfirmInput { revision, review_ref, records, groups }` + `selections(&self) -> Vec<ConfirmSelection>` (each `impl Validate`); outputs `ActiveOutput`, `ActiveResponse` (`From<Active>`), `ReleaseSummaryOutput`, `ReleaseListOutput` (`From<ReleaseList>`), `ReleaseReadOutput` (`From<ReleaseView>`), `ReleaseContentOutput` (`TryFrom<ReleaseContent>`, 500 on non-JSON), `ReleaseRefOutput` (`From<ReleaseRef>`), `ConfirmOutput` (`From<ConfirmOutcome>`) | task 01 (`state_str`, `readiness_json`); `Validate`, `Violation` (repo `master_data/validate/mod.rs`); `ReleaseList`, `ReleaseSummary`, `ReleaseView`, `ReleaseContent`, `ReleaseRef`, `ConfirmOutcome` (p3, R2); `ConfirmSelection`, `ConfirmGroup`, `Category`, `ReleaseId` (engine-a, A5); `axum::extract::Query::try_from_uri` |
| `03_RELEASE_ROUTES` | new `admin/src/knowledge/release_routes.rs`; knowledge module file (+`pub mod release_routes;`); `admin/src/lib.rs` (+1 `.merge` line after the master-data merge); new `admin/tests/spec_003c_releases/{main.rs, common.rs, access.rs, surface.rs}` | `knowledge::release_routes::routes() -> Router<AppPorts>` (ten operations); test helpers `common::{app() -> TestApp, TestApp::{owner, admin, user, send, call, upload, list}, Reply, minimal_release, padded_release, assert_no_store, assert_error, ORIGIN, RELEASES}` | tasks 01 and 02; `KnowledgeAdminStore` methods via `AppPorts.knowledge` (p3, R3); `RequireAdmin`, `RequireOwner`, `RequestId`, `MasterJson`, `routes::{respond, respond_no_content, write_ctx}` (repo); `MemoryStore::into_ports` with an empty in-memory knowledge store (p3, A2) |
| `04_SCENARIO_TESTS` | `admin/tests/spec_003c_releases/main.rs` (3 `mod` lines); new `fixture.rs`, `upload.rs`, `review.rs`, `publication.rs` | 30 tests; `fixture::{launch_release, bytes, single_records, work_records_without_the_fool_score, publishable, ALL_GROUPS}` | task 03 helpers; `backend_engine_a::knowledge::parse_release_json`; `seed/cards.json`; p3 memory adapter behavior (A6 to A8) |
| `05_LOCAL_SMOKE` | `scripts/smoke-admin-master-data.sh` (two inserted blocks, header comment) | none | tasks 01 and 03; local D1 with migration 0003 applied by `make migrate-local`; p3 D1 adapter |
| `06_DOCUMENTATION` | new `docs/knowledges/features/knowledge-release-admin-routes.md`; `docs/architectures/admin-master-data.md` (module map); `docs/knowledges/code-standards.md` (3 learned rules) | none | all tasks |

Files p4 edits that another plan also edits: `admin/src/lib.rs` (p3 adds `pub mod knowledge;`, p4 adds one merge line, p5 adds its own merge line after p4's), `admin/src/knowledge/mod.rs` (p3 creates it, p4 adds three `pub mod` lines, p5 adds its own), `admin/src/adapters/memory.rs` and `worker_env.rs` (p3 wires `AppPorts` fields; p4 touches only the `AppConfig` literal line). Each p4 edit is anchored on a line p3 does not change.

## 3b. Cross-Plan Assumptions
- **A1. Dependencies (p3).** `admin/Cargo.toml` lists `backend-engine-a` and `backend-knowledge-store` under `[dependencies]` (p3 needs both for its port types). p4 adds none. The test binary uses `backend_engine_a::knowledge::parse_release_json` through that dependency.
- **A2. Ports (p3).** `AppPorts.knowledge: Arc<dyn KnowledgeAdminStore>`; `MemoryStore::into_ports(env)` wires an in-memory `KnowledgeAdminStore` that starts with no release and active `{release_id: None, generation: 0}`, reached only through the port (p4 tests touch no memory internals). The knowledge module is `admin/src/knowledge/mod.rs` with `pub mod store;` and `lib.rs` declares `pub mod knowledge;`.
- **A3. Store semantics as seen over HTTP (p1, p3).** Upload: a new ID creates `draft` revision 1 (`created: true`); a replace bumps the revision by 1; an upload without `revision` to an existing release returns `StaleRevision { current }`; an upload with `revision` to an absent ID returns `MissingRelease`; an upload to `in_review` or `published` returns `WrongState(state)`; a body ID different from the path returns `ReleaseIdMismatch`; an unknown `source` returns `MissingSource`. Submit and reopen bump the revision by 1; on the wrong state they return `WrongState`; a stale revision returns `StaleRevision` (revision is checked before state). Confirmation keeps the revision, returns `confirmed` = number of fields that gained evidence, `WrongState(Draft)` on a draft, `InvalidConfirmation` for an empty selection or an invalid review reference, `UnconfirmableField` (409 `CONFLICT`, Shared Contract) for a record or group the release does not contain. Delete: `StaleRevision` before `WrongState`, `MissingRelease` for an absent ID.
- **A4. `backend-knowledge-store` (p1).** Public modules `error` (`StoreError` with exactly the Shared Contract variants, derives `Debug`) and `release` (`Active { release_id: Option<ReleaseId>, generation: u64 }`, `ReleaseState { Draft, InReview, Published }`).
- **A5. engine-a (p1).** `backend_engine_a::knowledge` re-exports `PublicationReport { complete: u32, missing: u32, unconfirmed: u32, issues: Vec<Diagnostic> }`, `ConfirmSelection { Record(String), Group(ConfirmGroup) }` and `ConfirmGroup { Category(Category), Rules }`, both deriving `Debug` and `PartialEq`.
- **A6. Publication (p1, p3).** Readiness of a read uses `first_publication = (active.generation == 0)`, the same check as publish. Publish of a ready `in_review` release naming the current active pair returns the new `Active` with `generation + 1` and marks it `published`; a stale active pair returns `StaleActive { active: current, current_revision }` (`current_revision` is the revision of the release being published or rolled back to; the active pair is checked before the revision); a stale revision returns `StaleRevision`; not ready returns `NotReady(report)` whose report equals the read's readiness. Rollback to a published release returns `Active` with `generation + 1`; to a draft or `in_review` release returns `NeverPublished` or `WrongState` (both 409 `CONFLICT`); to an absent ID returns `MissingRelease`; a published release rejects upload, delete, submit and reopen with `WrongState(Published)`.
- **A7. Group resolution (p1, D58).** `fields_of(Record(r))` selects every field of record `r` (for example `base_rows/the-fool/work` selects its `score`); the `rules` group selects exactly three fields; groups plus `cards/*`, `statuses/*` and `templates/*` records cover every field of the launch fixture, so it publishes with `first_publication` (as in `engine-a/tests/readiness.rs` scenario 42).
- **A8. Stored content (p3).** Download returns bytes that parse to a release whose canonical JSON equals the upload's (raw or canonical bytes both satisfy the test).
- **A9. OpenAPI and surface test (p5).** p5 merges these ten operations, `details` and `RELEASE_NOT_READY` into `docs/api/admin/openapi.yaml` 0.4.0 and updates `admin/tests/spec_002b_integration/surface.rs`; p4 does not touch either.

## 3c. Interface Ledger requests (to p3, and p1 where noted)
- **R1 (p3). Port error type (accepted).** Defined in `admin/src/knowledge/model.rs` and re-exported from `admin/src/knowledge/store.rs`, so `crate::knowledge::store::KnowledgeError` resolves: `#[derive(Debug)] pub enum KnowledgeError { Store(backend_knowledge_store::error::StoreError), Infra(crate::error::AppError) }` with `impl From<StoreError> for KnowledgeError` and `impl From<AppError> for KnowledgeError`. `Infra` is only for transport and decode failures already classified as 500 or 503; every rule failure is `Store(..)` on both adapters. p4 owns `impl From<KnowledgeError> for AppError` (task 01); p3 must not add an `AppError` conversion for `StoreError`.
- **R2 (p3). Port value types (accepted)** defined in `admin/src/knowledge/model.rs`, re-exported from `admin/src/knowledge/store.rs`, all with `pub` fields: `ReleaseSummary { release_id: ReleaseId, state: ReleaseState, revision: u64, payload_bytes: usize, digest: [u8; 32] }`; `ReleaseList { releases: Vec<ReleaseSummary>, active: Active }`; `ReleaseView { release_id: ReleaseId, state: ReleaseState, revision: u64, readiness: PublicationReport }`; `ReleaseContent { release_id: ReleaseId, state: ReleaseState, revision: u64, bytes: Vec<u8> }`; `ReleaseRef { release_id: ReleaseId, state: ReleaseState, revision: u64 }`; `UploadOutcome { created: bool, release: ReleaseRef }`; `ConfirmOutcome { release_id: ReleaseId, revision: u64, confirmed: u32 }`.
- **R3 (p3). Port methods** (`#[async_trait] pub trait KnowledgeAdminStore: Send + Sync`):
  - `async fn list_releases(&self) -> Result<ReleaseList, KnowledgeError>;`
  - `async fn read_release(&self, id: &ReleaseId) -> Result<ReleaseView, KnowledgeError>;`
  - `async fn read_content(&self, id: &ReleaseId) -> Result<ReleaseContent, KnowledgeError>;`
  - `async fn upload(&self, ctx: &WriteCtx, id: &ReleaseId, body: Vec<u8>, expected_revision: Option<u64>, source: Option<ReleaseId>) -> Result<UploadOutcome, KnowledgeError>;`
  - `async fn delete_draft(&self, ctx: &WriteCtx, id: &ReleaseId, revision: u64) -> Result<(), KnowledgeError>;`
  - `async fn submit(&self, ctx: &WriteCtx, id: &ReleaseId, revision: u64) -> Result<ReleaseRef, KnowledgeError>;`
  - `async fn reopen(&self, ctx: &WriteCtx, id: &ReleaseId, revision: u64) -> Result<ReleaseRef, KnowledgeError>;`
  - `async fn confirm(&self, ctx: &WriteCtx, id: &ReleaseId, revision: u64, selections: Vec<ConfirmSelection>, review_ref: String) -> Result<ConfirmOutcome, KnowledgeError>;` (the store builds `Confirmation { actor_id: ctx.actor_user_id, confirmed_at_unix_ms: ctx.now_secs * 1000, review_ref }`; the route already validated `review_ref`)
  - `async fn publish(&self, ctx: &WriteCtx, id: &ReleaseId, revision: u64, expected: Active) -> Result<Active, KnowledgeError>;`
  - `async fn rollback(&self, ctx: &WriteCtx, id: &ReleaseId, expected: Active) -> Result<Active, KnowledgeError>;`
  `WriteCtx` is `crate::master_data::write::WriteCtx` (Shared Contract 3.1). If p3 names a type or method differently, the Plan Auditor renames the uses in tasks 02 and 03; the shapes must stay.
- **R4 (p1, p3). Upload revision rules** as in A3: no `revision` on an existing release is `StaleRevision { current }`, a `revision` on an absent ID is `MissingRelease`. The route rejects `revision` together with `source` before the store.
- **R5 (p1). Stale active with revision: accepted and applied.** `StoreError::StaleActive { active: Active, current_revision: u64 }`; task 01's arm is `json!({"current_revision": current_revision, "active": active_json(&active)})` (Shared Contract 3.1 shape).

## 3d. Shared Contract deviations
- `body_cap` takes `&AppConfig` as its first argument (`body_cap(&AppConfig, &Method, &str)`), because the cap values live in the config; the contract wrote `fn body_cap(&Method, &str path)`.
- `MissingSource` maps to 400 `VALIDATION_FAILED` and `NeverPublished` to 409 `CONFLICT` (the path resource exists in both cases); the contract listed only the code families.
- Extra `details` shapes beyond the contract: `{"state": "draft" | "in_review" | "published"}` for `WrongState` and `{"diagnostics":[{code, record, field}]}` for an invalid release (the contract names `record` and `field` in `details.diagnostics`).

## 3e. Proto-Spec Candidates
- **P4-PS1. Streaming upload validation.** The middleware buffers up to 2 MiB before the handler; a streaming parser would cut peak memory. Why not now: 2 MiB fits the Worker's 128 MB, and the CPU measurement gate (D53) comes first.
- **P4-PS2. `ETag` / `If-Match` for release revisions.** Standard HTTP preconditions could replace the `revision` query and body fields. Why not now: the contract (D58) fixed query parameters and body fields; no admin UI exists yet.
- **P4-PS3. Owner-side publish preview.** A dry-run endpoint returning the readiness report against the current active pointer. Why not now: the read operation already returns the same report.

## 4. Preflight (every executor, before its task)
From `backend/`:

```bash
grep -n "pub enum KnowledgeError" admin/src/knowledge/model.rs
grep -n "KnowledgeError" admin/src/knowledge/store.rs
grep -n "pub trait KnowledgeAdminStore\|async fn upload\|async fn confirm\|async fn publish\|async fn rollback" admin/src/knowledge/store.rs
grep -n "pub struct ReleaseList\|pub struct ReleaseView\|pub struct ReleaseContent\|pub struct ReleaseRef\|pub struct UploadOutcome\|pub struct ConfirmOutcome" admin/src/knowledge/model.rs
grep -n "pub knowledge:" admin/src/ports.rs
ls admin/src/knowledge/mod.rs admin/src/knowledge.rs 2>/dev/null
grep -n "pub mod knowledge" admin/src/lib.rs
grep -n "backend-engine-a\|backend-knowledge-store" admin/Cargo.toml
grep -n "pub enum StoreError" knowledge-store/src/error.rs
grep -n "pub mod error\|pub mod release" knowledge-store/src/lib.rs
grep -rn "pub struct PublicationReport\|pub enum ConfirmSelection\|pub enum ConfirmGroup" engine-a/src
grep -n "PublicationReport\|ConfirmSelection" engine-a/src/knowledge.rs
```

Expected: every grep finds its line and exactly one of the two knowledge module files exists. A missing line means p1 or p3 is not merged or differs from R1 to R3 and A1 to A5 as corrected by the Plan Audit: stop and report. Tasks after 01 also expect the previous task's files (`http_error.rs`, `dto.rs`, `release_routes.rs`).

## 5. Task Manifest
> **Execution Policy**: Each task below MUST be executed by a dedicated, fresh **Executor / Coder** agent. Before execution, each agent must read this `00_OVERVIEW.md` file first. Strictly 1 agent per 1 task.
> Each line ends with the executor tier: `[model/effort]`. Tasks run in order; each is read together with this file.

- [x] `01_ENVELOPE_CAP_ERRORS.md`: `details` and `RELEASE_NOT_READY` in the error envelope, the 2 MiB upload cap in `body_cap`, the exhaustive `KnowledgeError` to `AppError` mapping, unit tests. `[sonnet/medium]`
- [x] `02_REQUEST_RESPONSE_DTOS.md`: path, query and body parsing and validation (revision, active pair, review reference, groups), response projections, unit tests. `[sonnet/medium]`
- [x] `03_RELEASE_ROUTES.md`: test binary harness with access (scenarios 1 to 3) and surface tests (scenarios 5, 6, cap boundary, CORS, 405, `no-store`, query rules), then the ten handlers and the router merge. `[sonnet/medium]`
- [x] `04_SCENARIO_TESTS.md`: HTTP-boundary tests for upload, review and confirmation, readiness, publication and rollback scenarios over p3's memory adapter. `[sonnet/medium]`
- [x] `05_LOCAL_SMOKE.md`: knowledge block and audit check in `make smoke-admin-local`. `[sonnet/medium]`
- [x] `06_DOCUMENTATION.md`: `docs/knowledges/features/knowledge-release-admin-routes.md`, admin architecture module map, code-standards learned rules. `[sonnet/medium]`

## 6. Open questions

All three are closed by the Plan Audit.
- **O1 (closed).** p1 extended the variant to `StaleActive { active, current_revision }`; task 01 maps both keys.
- **O2 (closed).** `MissingSource` is 400 `VALIDATION_FAILED` and `NeverPublished` is 409 `CONFLICT`; p5 documents both in OpenAPI 0.4.0 with `details.state` and `details.diagnostics` (p5 A4).
- **O3 (closed).** p1's `guard::check` compares the revision first and the state second for upload, delete, submit, reopen, confirm and publish; for publish and rollback the active pair is compared before both (`check_active`). p3 relies on the same order (its tests assert it).

## Deviations

- 2026-12-13, task 01: `AppError.details: Option<Value>` grew `AppError` from 96 to 128 bytes on 64-bit hosts, so host `cargo clippy --all-targets -D warnings` failed with `clippy::result_large_err` on every `Result<_, AppError>` (the wasm32 build is 32-bit and passed). Fix: `AppError.details: Option<Box<Value>>` (back to 104 bytes); `with_details` boxes, `into_response_with_request_id` unboxes into `ErrorEnvelope.details`, which stays `Option<Value>`, so the wire format (plain `details` object, omitted when `None`, D58) is unchanged. Task 01 snippets were updated; tasks p4 02-06 and p5 01-07 only use `with_details(Value)` or the JSON body and needed no change.
- 2026-12-13, task 05: under `wrangler dev` (workerd) the 2,097,153-byte PUT gets its 413 from the Content-Length check, but workerd often closes the connection while curl is still streaming, so the status or body is lost. The smoke script retries that one call up to 8 times until a full 413 with body arrives, and `send()` sends `Expect:` empty to stop 100-continue. The cap itself behaves as specified.
