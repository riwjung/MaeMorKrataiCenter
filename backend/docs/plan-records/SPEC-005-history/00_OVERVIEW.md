---
model: haiku
effort: low
reason: Review history dependencies before one assigned task.
---

# Member reading history

Read this file before either task. Execute the bash blocks from backend after plan alignment. Use Node 24. No deployment or remote database commands.

## Interface Ledger

- [x] 01_HISTORY (sonnet, medium) creates migrations/0008_member_history.sql with member_readings and member_readings_page, client/members/history.mjs exporting async history(request, env, path, member) returning Response, and client/members/history.test.mjs. Tests use node:sqlite, migrations 0003 and 0004, identity migration 0007, synthetic member sessions and Engine A's Rust fixtures. The module uses env.DB.prepare, bind, first and all.
- [x] NN_DOCUMENTATION (haiku, low) creates docs/knowledges/features/member-history.md and docs/architectures/member-history.md after the tests pass.

## Cross-Plan Assumptions

Migration 0007 creates members(id TEXT PRIMARY KEY). The orchestrator bounds incoming JSON before dispatch, checks mutation Origin and method, rate limits, resolves current(request, env) and passes the verified member plus pathname suffix starting at /history. It forwards Authorization for save. Guest routes keep their original Rust behavior. History imports current and sessionDigest from ./identity.mjs to recheck authorization on mutations.

See [storage decision](../../battlegrounds/SPEC-005-history/01_HISTORY/debate.md). SPEC-005 cases 4 through 6 and response privacy in case 7 apply here. Identity, gateway and browser verification belong to the corresponding integration tasks.

## Proto-Spec Candidates

None.
