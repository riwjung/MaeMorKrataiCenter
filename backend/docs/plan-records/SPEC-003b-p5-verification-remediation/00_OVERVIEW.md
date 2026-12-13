# SPEC-003b p5 verification remediation

The owner approved one six-task remediation plan. The original four plans are complete. The approved behavior, contract and findings are recorded in the [spec](../../specs/SPEC-003b-customer-reading-api.md), [estimate](../SPEC-003b/SPEC-003b-REMEDIATION-ESTIMATE.md) and [verification report](../SPEC-003b/SPEC-003b-VERIFICATION-REPORT.md).

## Tasks

| Task | Executor |
| --- | --- |
| [x] [01 Separate the bounded expiry passes](01_RETENTION_STORAGE.md) | Sonnet / medium |
| [x] [02 Drain expired data and report progress](02_RETENTION_SCHEDULER.md) | Sonnet / medium |
| [x] [03 Normalize saved-reading path errors](03_READING_ERROR_CONTRACT.md) | Sonnet / medium |
| [x] [04 Guard Siteverify and record bounded intake events](04_TURNSTILE_AND_INTAKE_EVENTS.md) | Sonnet / medium |
| [x] [05 Verify scheduled catch-up in the local Worker](05_REVERIFICATION_EVIDENCE.md) | Sonnet / medium |
| [x] [06 Document retention and the reading boundary](06_DOCUMENTATION.md) | Haiku / low |

## Applying patches

Each diff is relative to `backend/`. Extract each fenced diff with a final newline. From `backend/`, run `git -C .. apply --directory=backend --whitespace=error --check /path/to/task.patch` then repeat without `--check`. Apply test patches before their red checks. Use a Cargo target bound to this checkout because D1 test harness paths are embedded at compile time. Run each local D1 check sequentially. Use the installed pinned Wrangler and synthetic providers. Run Rustfmt, both Clippy commands, the type check, and the whitespace check after green.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown -- -D warnings
make check
git diff --check
```

## Interface ledger

| Task | Owned changes | Contract |
| --- | --- | --- |
| 01 | Store, lifecycle, transitional cleanup adapter, scripted lifecycle and D1 tests | `ReadingStore::purge_stream(PurgeStream) -> Result<u32, StoreError>` and `ReadingService::cleanup(PurgeStream) -> Result<u32, LifecycleError>`. `Pending` deletes up to 100 and `Readings` up to 25 per primary batch with count. |
| 02 | Retention module and tests, scheduled Worker entry point and adapter, Wrangler cron and reading event | Separate streams every five minutes. Each has at most eight passes, with a soft 10-second elapsed budget checked between calls in each stream. Report committed removals, pass count and the fixed outcome. The event module exposes `emit_http(ReadingEvent, &RequestId)`. |
| 03 | Saved-reading handlers and HTTP tests | Route matched decode failures through the same shared `404 NOT_FOUND` envelope. Use the middleware request ID. Emit `Inaccessible` once at denial. |
| 04 | Intake service, intake branch of HTTP router, Turnstile transport and local smoke provider fixture | `screen_with_events` reports typed events without changing public outcomes. Keep the deployed transport restricted to the exact official URL, with manual redirect handling. Temporary smoke bundle intercepts fetch for synthetic tests. |
| 05 | Local smoke scheduler fixture | Extend the script from Task 04. Reopen existing D1 through a fresh local Worker, create successive aged cohorts and inject a local failure to check independent progress and catch-up. |
| 06 | Feature guides, deployment, architecture, standards | Document the new cleanup behavior, the bounded capacity evidence and the production measurement requirements. |

## Cross-plan assumptions

- Apply Tasks 02, 03 and 04 on top of Task 01, in order. Task 02 replaces the temporary scheduled adapter introduced by Task 01. Task 04 edits the intake handler in the router already edited by Task 03. Task 05 extends the smoke script last modified by Task 04.
- Existing migrations, authority and staging policy gates still define the lifecycle. The tests use synthetic content, an isolated runtime and a separate workspace build target.
- Keep production-equivalent measurements of sustained cleanup and shared D1 headroom in the launch gate. The local fixture establishes functional catch-up and retry inside its tested envelope.

## Proto-spec candidates

No new candidates. Existing [TODO-006](../../../TODO.md) covers remaining hardening outside the reading Turnstile path.
