---
model: sonnet
effort: medium
reason: "Documentation from the implemented code; facts are listed below, the executor checks each against the code."
---

# Task 06: Documentation & Architecture Update

- **Plan Overview**: [00_OVERVIEW.md](./00_OVERVIEW.md)
- **Target Knowledge File**: `docs/knowledges/features/knowledge-release-admin-routes.md` (new)
- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before executing.
  2. Execute ONLY this documentation task as a fresh agent. When complete, hand off to Verifier.
  3. Follow the `deslop` skill (`.gb-sdlc/skills/deslop/SKILL.md`): plain sentences, sentence-case headings, no em dashes, no inline-header lists.
  4. Do not write `HANDOFF.md` or `TODO.md`. Plan p5 owns the operator guide, the OpenAPI 0.4.0 merge, the runbook gate and the acceptance traceability table; link to them by path, do not write them.

## 1. Objective
Document the HTTP surface plan p4 built over p3's `KnowledgeAdminStore`: routes, roles, request and response shapes, error codes and `details`, the route-specific upload cap, and the tests that prove them.

## 2. Feature documentation content
Write `docs/knowledges/features/knowledge-release-admin-routes.md` with these sections. Read `admin/src/knowledge/release_routes.rs`, `dto.rs`, `http_error.rs`, `admin/src/middleware/security.rs` and `admin/src/error.rs` first and state only what the code does.

1. **Overview.** Ten release operations on the admin Worker (SPEC-003c, D52 to D58). Handler order: role extractor, path ID, query, body, then one `KnowledgeAdminStore` call; the store validates the whole release and owns every state, revision and active-pointer rule. Handlers set no `Cache-Control`; the middleware adds `no-store`.
2. **Routes table.** Method, path, role (`admin` or `owner` / `owner` only for publish and rollback), request, success status and body. Copy from Shared Contract 3.2 of `docs/plan-records/SPEC-003c/SPEC-003c-ESTIMATE.md` as implemented: upload 201 new / 200 replaced, delete 204 empty body, the rest 200.
3. **Request rules.** Release ID rule (1 to 64 of `a-z 0-9 _ -`); `revision` 1 to 9,007,199,254,740,991; upload `revision` and `source` cannot be combined, unknown query parameters are rejected; `active` pair rule (`release_id` null exactly when `generation` is 0); `review_ref` 1 to 128 bytes, not blank, no control characters; confirmation needs at least one record or group; groups `love`, `work`, `money`, `life`, `rules`; actor and time come from the token and the `Clock` port (unknown body members are rejected).
4. **Errors table.** Each `StoreError` variant with status, code and `details` exactly as in `http_error.rs` (the table in `docs/battlegrounds/SPEC-003c-p4-admin-release-routes/01_ENVELOPE_CAP_ERRORS/debate.md` section 3). Note that `details` is omitted when absent, carries only revisions, the active pointer, the release state, readiness counts and diagnostic locations, and never release content or values. Infra failures keep the adapter's 500 or 503.
5. **Upload cap.** `body_cap`: 2,097,152 bytes only for `PUT /v1/admin/knowledge/releases/{id}` with exactly one segment after `releases/`, 65,536 bytes for every other route; enforced on `Content-Length` and on the buffered body before routing, with CORS and security headers on the 413. The cap is a constant (`config::MAX_UPLOAD_BYTES`), not an environment variable.
6. **Tests.** `admin/tests/spec_003c_releases/` (host, memory adapters; test names `scenario_<N>_...` follow SPEC-003c section 5), unit tests in `error.rs`, `security.rs`, `knowledge/dto.rs`, `knowledge/http_error.rs`, and the knowledge block of `make smoke-admin-local`. State which scenarios p4 proves at the HTTP boundary (1 to 8, 10 to 27 and 29) and that p3's real-D1 suite proves the store side (9, 28, audit 38 and 39).
7. **Linked decisions.** D12, D16, D23, D25, D28, D29, D34, D52, D53, D54, D55, D56, D58.

## 3. Architecture update
- `docs/architectures/admin-master-data.md`, module map row for `admin/src/middleware/security.rs`: replace `body cap` with `body cap (64 KiB; 2 MiB for the release upload route, \`body_cap\`)`. Add two rows to the module map table after that row:
  - `| \`admin/src/knowledge/release_routes.rs\` | The ten knowledge release routes (SPEC-003c p4); role extractor first, one \`KnowledgeAdminStore\` call per request. |`
  - `| \`admin/src/knowledge/http_error.rs\` | The one mapping from \`KnowledgeError\` to \`AppError\` with typed \`details\`. |`
- `docs/architectures/tech-stack.md`: no change (no new crate, binding, secret or environment variable in p4).

## 4. Code standards
Append to section 4 "Learned Rules" of `docs/knowledges/code-standards.md`:

```markdown
- 2026-12-12 SPEC-003c-p4-admin-release-routes: A port with typed domain failures returns its own error enum (`KnowledgeError { Store, Infra }`); one exhaustive `From` impl without a wildcard arm turns it into `AppError`, so a new store variant fails the build until it has a status, code and allow-listed `details` (enforced by: the compiler, `knowledge::http_error` tests).
- 2026-12-12 SPEC-003c-p4-admin-release-routes: A route that needs a larger body cap is matched in `middleware::security::body_cap` by method and exact path shape; every other route keeps `max_body_bytes` (enforced by: `security.rs` unit tests, `spec_003c_releases` surface tests).
- 2026-12-12 SPEC-003c-p4-admin-release-routes: Query parameters are parsed with `Query::try_from_uri` into `deny_unknown_fields` structs inside the handler, so a bad query is the admin envelope's 400 `VALIDATION_FAILED`, never axum's plain-text rejection (enforced by: `knowledge::dto` tests).
```

## 5. Check

```bash
cd backend && grep -c "scenario_" docs/knowledges/features/knowledge-release-admin-routes.md
grep -n "2,097,152\|65,536\|RELEASE_NOT_READY" docs/knowledges/features/knowledge-release-admin-routes.md
grep -n "—" docs/knowledges/features/knowledge-release-admin-routes.md || echo "no em dash"
```

Expected: the routes, cap values and `RELEASE_NOT_READY` are present, and `no em dash`.
