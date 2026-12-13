# SPEC-003b p4 customer API and verification

This plan composes the customer reading services and verifies the six operations in the client Worker. The approved spec and Shared Contract govern status, reading authority, provider usage and rollout. The [HTTP composition debate](../../battlegrounds/SPEC-003b-p4-client-api-verification/http-composition/debate.md) explains the selected wiring. [SPEC-003b](../../specs/SPEC-003b-customer-reading-api.md) · [Estimate and Shared Contract](../SPEC-003b/SPEC-003b-ESTIMATE.md)

## Task manifest

| Task | Work | Executor | Evidence |
| --- | --- | --- | --- |
| [x] [01 HTTP and middleware](01_HTTP_AND_MIDDLEWARE.md) | Route registration, JSON mapping, bearer extraction and reading-path middleware | sonnet / medium | Six route methods, unauthorized and unavailable responses, malformed JSON, 413, no-store, 404/405, CORS and existing cache |
| [x] [02 Worker composition](02_WORKER_COMPOSITION.md) | Production D1, direct Clef and existing Turnstile; scheduled retention | sonnet / medium | Worker binding build and local scheduled event |
| [x] [03 Client OpenAPI](03_CLIENT_OPENAPI.md) | Extend shared client contract to v0.3.0 | sonnet / medium | Parse contract, verify operations and preserve original schema paths |
| [x] [04 Local verification](04_LOCAL_VERIFICATION.md) | Wire D1 tests and synthetic Worker smoke | sonnet / medium | 201/200 atomic replay, stable baseline and fourth card, typed result and deadline, SQL and log privacy, last-slot admission races, shared 404, restart, deletion and scheduled cleanup |
| [x] [05 Documentation](05_DOCUMENTATION.md) | API guide, operational prerequisites and Worker architecture | haiku / low | Link check and standards |

## Interface ledger

| Task | Files | Contract |
| --- | --- | --- |
| 01 | `client/src/lib.rs`, `client/src/routes/{mod,readings}.rs`, `client/src/middleware/security.rs`, `client/tests/spec_003b_http.rs` | `build_router(ports: ClientPorts) -> Router` delegates to `build_router_with_readings(ports, ReadingServices)` with disabled services. `ReadingServices` carries `Option<Arc<IntakeService>>` and `Option<Arc<ReadingService>>`. Host tests can inject services. Register all routes before Axum's method fallback. The middleware applies `no-store`, allowed-origin policy, bearer-aware CORS and server-generated request IDs to the reading paths. |
| 02 | `client/src/lib.rs`, `client/src/adapters/{mod,reading_services}.rs`, `client/wrangler.toml` | `reading_services::from_env(&Env, &ClientPorts) -> ReadingServices` uses `DB`, optional `AI`, `READING_LIMITER_KEY` and the existing Turnstile transport. `reading_services::cleanup(&Env) -> worker::Result<()>` invokes the bounded pass from a scheduled handler. Missing model or limiter selects the corresponding unavailable port. |
| 03 | `../docs/api/client/openapi.yaml` | Shared v0.3.0 contract adds the six operations, `ReadingBearer`, typed actions, and customer-safe reading shapes. |
| 04 | `Makefile`, `scripts/smoke-reading-local.py` | `test-d1-reading` runs the two new SQL suites and is a prerequisite of `test-d1`. `smoke-reading-local` uses loopback Turnstile, temporary local D1, a synthetic AI stub, and the production `reading-policy-local` installer. |
| 05 | `docs/knowledges/features/customer-reading-api.md`, `docs/architectures/customer-reading-api.md`, `docs/deployment.md` | Paths, wire flow, operational gate and local verification commands. |

## Cross-plan assumptions

- P1 exports the `SqlReadingStore`, ID and bearer parsers, authorized saved stage records, and the two maintenance operations through the store. The protected verifier and trace remain outside response DTOs.
- P2 exports `IntakeService`, `IntakeOutcome`, `ReadingOptions`, `ScreenRequest`, the direct Worker providers, the admission adapter and policy installer. The smoke starts with a predefined approval without billing evidence. It then installs a synthetic typed policy and invokes the direct adapter with a temporary local JavaScript stub.
- P3 exports `ReadingService`, `ConfirmCommand`, `ConfirmOutcome`, `ExpandOutcome` and `SelectionProblem`. Start and expansion anchor their responses to the authorized committed result. Only P4 owns the HTTP mappings.
- The client OpenAPI patch is relative to the repository root. Apply it after Task 02. Preserve the master-data methods and cache policy. D12 allows existing OPTIONS behavior and requires known-path `405` with `Allow` and unknown-path `404`.
- Actual rollout requires the evidence in D48 and D50. Independent cold-load measurements and provider billing evidence remain relevant to the operator. The local suite does not provide production performance or safety evidence.

## Applying patches and standards

Extract each exact `diff` block and run `git apply --check` and `git apply` from the repository root. Apply tests first under each task's red instructions. Commands after green run from `backend/`.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

## Proto-spec candidates

None. Owner trace access remains in SPEC-003c. Evaluation and manual resolution remain under TODO-003.
