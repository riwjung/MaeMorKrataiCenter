# SPEC-003b p4 verification feedback

- **Verified on** 2026-12-11
- **Result** FAIL. The scheduler, saved-reading error boundary, security events and Turnstile configuration need planning corrections.

## V003B-01 scheduler does not drain a retention backlog

Every configured scheduler invocation calls one bounded purge and drops its result counts. Coordinate the cleanup plan and tests with [p1 retention feedback](../SPEC-003b-p1-release-session-store/failure-feedback.md). Exercise catch-up through the actual scheduled Worker entry point with isolated local D1. Record saturation and retry using bounded, privacy-safe signals.

## V003B-02 malformed saved-reading path skips the shared response

The three saved-reading handlers extract `Path<String>` before handling the reading ID and bearer. Axum 0.8.9 rejects decoded non-UTF-8 captures before the handler and returns its own 400. This bypasses the shared error envelope in D12 and D49 and the uniform inaccessible response required by D40, D45 and AC47. The existing tests cover ordinary unknown IDs, missing or incorrect bearer, expiry and deletion. Normalize path-extraction failures at the reading-route boundary and extend those contract tests. [Reading handlers](../../../client/src/routes/readings.rs#L284) · [Axum Path documentation](https://docs.rs/axum/0.8.9/axum/extract/struct.Path.html)

## V003B-03 security event visibility

Reading handlers return sanitized outcomes, and the scheduled handler reports a generic failure. The application emits no structured event for reading bearer denial, Turnstile denial, admission limits or provider failures. Several materially different intake outcomes are HTTP 200. The guardrail calls for authorization and boundary event visibility. Add bounded event codes and the server-generated request ID where useful. Keep question content, IP, proof, bearer and customer identifiers out of this application telemetry. Verify a representative event of each type and the continued absence of synthetic private markers. [OWASP guardrail](../../../.gb-sdlc/guardrails/security-owasp.md) · [Reading errors](../../../client/src/routes/readings.rs#L44) · [Intake outcomes](../../../client/src/readings/intake/service.rs#L157)

## V003B-04 secret-bearing Turnstile destination has no runtime guard

Reading intake activates the existing Turnstile transport. The adapter accepts `TURNSTILE_VERIFY_URL` from configuration and the transport sends the token, server secret and client IP without validating the destination or explicitly rejecting redirects. Checked-in staging and production settings use the official HTTPS endpoint. No caller-controlled destination was identified. Enforce the approved endpoint at the runtime boundary for deployed environments, keep loopback in the isolated test adapter, and test rejection before any outbound attempt. This is the Turnstile part of the existing hardening item. [TODO-006](../../../TODO.md#todo-006-hardening-clippyrustfmt-https-url-guard-audit-logs-timing-parity-cargo-audit) · [Environment config](../../../client/src/adapters/worker_env.rs#L45) · [Transport](../../../client/src/security/turnstile.rs#L37)
