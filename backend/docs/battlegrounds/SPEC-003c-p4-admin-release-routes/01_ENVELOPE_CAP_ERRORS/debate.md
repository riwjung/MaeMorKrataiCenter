# Battleground Debate Record

- **Plan**: `SPEC-003c-p4-admin-release-routes`
- **Task**: `01_ENVELOPE_CAP_ERRORS`
- **Date**: 2026-12-12
- **Status**: RESOLVED

## 1. The Conflict / Decision Point
Which error type do the `KnowledgeAdminStore` port methods (plan p3) return, and where does a store failure (`backend_knowledge_store::error::StoreError`) become the HTTP status, code and typed `details` of the admin error envelope? p3 executes before p4, while the Shared Contract makes p4 the owner of `ErrorEnvelope.details`, `RELEASE_NOT_READY` and the status mapping.

## 2. Competing Options

### Option A: the port returns `Result<T, AppError>`
- **Advocate**: Contender Agent A (sonnet / medium)
- **Security (#1)**: One mapping function is the only place store failures become wire data. `AppError` already keeps 5xx detail out of the body. `details` must be built from an allow list, never by serializing `StoreError`.
- **Technical Debt (#2)**: Same shape as `MasterDataStore` and `AuthRepo`. The conversion is lossy: handlers and later non-HTTP callers only see status, code and JSON. p3 must edit `error.rs` (add `details`, `RELEASE_NOT_READY`) before p4, the contract owner, runs, so p3 and p4 share a file and the p4 plan must be amended.
- **Speed (#3)**: Handlers use `?`. About 110 lines move into p3, plus a plan amendment.

### Option B: the port returns `Result<T, KnowledgeError>`
- **Advocate**: Contender Agent B (sonnet / medium)
- **Security (#1)**: p3 never shapes a client body. p4 owns one exhaustive `impl From<KnowledgeError> for AppError` with no wildcard arm, so a new `StoreError` variant fails the build instead of reaching clients with an unreviewed shape. `Infra` holds an `AppError` already classified as 500 or 503 by the adapter, whose detail stays in the log.
- **Technical Debt (#2)**: Deviates from the existing ports, which have no typed domain failures. The port stays free of HTTP types for domain errors; p3's tests assert exact `StoreError` variants; p3 and p4 touch disjoint files. Weakness: an adapter could wrap a rule failure in `Infra` and bypass `details`. Mitigation: p3's contract tests assert the exact variant on both adapters, and `Infra` is reserved for transport and decode failures.
- **Speed (#3)**: About 15 lines in p3 (enum and two `From` impls). p4 has one pure function and a table test.

## 3. Outcome & Winning Rationale
- **Winner**: Option B.
- **Justification**: Security is equal at the wire, but B puts the allow-listed, exhaustive mapping in the plan that owns the envelope and keeps the compiler as the gate for new variants. On technical debt B removes the p3/p4 shared-file edit to `error.rs` and keeps typed failures for p3's tests; the convention deviation is justified by the typed domain errors. Speed is close. p4 records the `KnowledgeError` shape as an Interface Ledger request to p3 (`00_OVERVIEW.md` R1).
- **Mapping chosen** (applied in task 01): `MissingRelease` 404 `NOT_FOUND`; `ReleaseIdMismatch`, `MissingSource`, `InvalidKnowledge` (with `details.diagnostics`), `InvalidConfirmation` 400 `VALIDATION_FAILED`; `StaleRevision` (with `details.current_revision`), `StaleActive` (with `details.active`), `WrongState` (with `details.state`), `UnconfirmableField`, `NeverPublished` 409 `CONFLICT`; `NotReady` 409 `RELEASE_NOT_READY` with `details.readiness`; `Corrupt` 500 `INTERNAL_ERROR`. Contender B proposed 404 for `MissingSource` and `NeverPublished`; the planner chose 400 and 409 because the path resource exists in both cases and a 404 would read as "target release not found".
