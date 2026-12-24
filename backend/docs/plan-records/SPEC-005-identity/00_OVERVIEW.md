# Customer identity

[Approved SPEC-005](../../specs/SPEC-005-customer-membership.md), [D61](../../decisions/D61.md) and [estimate](../SPEC-005-ESTIMATE.md). Local work only. Read this file first. After the auditor records ALIGNED, use one fresh executor per task and run each task's sh blocks in order with bash from backend.

[Flow decision](../../battlegrounds/SPEC-005-identity/01_IDENTITY/debate.md) uses a D1 conditional delete before provider access. Member records and sessions remain separate from staff and guest readings. Acceptance cases 1 to 3 cover this slice.

## Interface Ledger

| Task | Creates | Exports | Consumes |
|---|---|---|---|
| 01 | client/members/identity.mjs, client/members/identity.test.mjs, migrations/0007_member_identity.sql | async identity(request, env, path) returns Response, async current(request, env) returns null or {id,provider,display_name}. sessionDigest(request) for guarded mutations. Tables members(id TEXT PRIMARY KEY,provider,subject,display_name,revoked_at), member_sessions, member_flows | DB, MEMBER_ORIGIN, GOOGLE_CLIENT_ID, GOOGLE_CLIENT_SECRET, LINE_CHANNEL_ID, LINE_CHANNEL_SECRET, Web Crypto, fetch, Node 24 test and sqlite |
| NN | docs/knowledges/features/member-identity.md, docs/architectures/member-identity.md | Documentation | Task 01 |

## Cross-Plan Assumptions

The Worker passes the suffix beginning with / after /v1/member. It enforces allowed methods, request limits, Origin checks, no-store and throttling, and maps D1 failures to 503. The gateway preserves Origin, the callback query, __Host-mmk-session and __Host-mmk-flow cookies, each Set-Cookie header and the redirect without following it. Task 01 also creates client/members/biome.json, adds test:members and check:members to client/package.json and exports async sessionDigest(request) from identity.mjs. NN appends the Node commands to docs/knowledges/code-standards.md and docs/architectures/tech-stack.md. Migration 0007 precedes history migration 0008. History receives only the object from current. No live provider registration or cloud writes.

## Proto-Spec Candidates

None.

## Task manifest

- [x] 01_IDENTITY.md, synthetic provider tests, SQLite migration and Worker module [sonnet/medium]
- [x] NN_DOCUMENTATION.md, permanent identity and architecture references [haiku/low]
