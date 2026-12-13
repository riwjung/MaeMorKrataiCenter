# Battleground Debate Record

- **Plan**: `SPEC-003c-p2-knowledge-local-repoint`
- **Task**: `01_BRIDGE_AND_STORAGE`
- **Date**: 2026-12-12
- **Status**: RESOLVED

## 1. The decision point

Every shared write planner in `backend-knowledge-store` takes a mandatory `audit: &Audit` and appends `INSERT INTO audit_events` as the last statement of the batch (Shared Contract 3.1, guard and audit anchoring). `knowledge-local` applies only `migrations/0003_reading_knowledge.sql`, so its local D1 has no `audit_events` table and every re-pointed write would fail. How does the local CLI run the shared batches?

## 2. Competing options

### Option A: create `audit_events` locally and pass a real `Audit`
- **Advocate**: Contender A (sonnet/medium)
- **Security (#1)**: Local and cloud run the same guard, change and audit batch. No unaudited write path exists in the shared API. The audit row is last, so a failed batch leaves no audit row. Weaknesses: the actor is the constant `knowledge-local`, not a person; local D1 is not tamper-evident (it is a host-only development store); applying `0001_init_auth.sql` also creates empty `users`, `sessions` and `jwks_keys` tables locally. `audit_events` has no foreign key (checked in `0001_init_auth.sql` lines 43-50), so the constant actor needs no user row.
- **Technical Debt (#2)**: One code path and one batch shape. The local schema follows `0001` through `include_str!`, and every statement in it is `IF NOT EXISTS`, so repeated `migrate` stays idempotent.
- **Speed (#3)**: About 30 lines in `knowledge-local`, no change to p1.

### Option B: shared planners take `Option<&Audit>` (or a feature-gated `AuditMode`)
- **Advocate**: Contender B (sonnet/medium)
- **Security (#1)**: Keeps the local schema at 0003 and records no invented actor. It adds a way to skip the audit row to the API that the cloud Worker uses. A bare `Option` is guarded only by review; the hardened variant needs a cargo feature, a private token type and a CI check that `admin` never enables the feature.
- **Technical Debt (#2)**: One enum and one branch in every planner, a feature gate, extra tests per planner, and a cross-plan change to a contract p1 and p3 code against.
- **Speed (#3)**: Blocks on p1 (about 10-15k extra p1 tokens) and adds a CI check.

### Option C: `knowledge-local` filters the audit statement out of the batch
- Rejected by both contenders. It couples the CLI to statement order and SQL text, breaks silently when p1 changes the audit builder, and the CLI would run a batch that differs from the one the cloud runs.

## 3. Outcome and winning rationale
- **Winner**: Option A.
- **Justification**: Security first: the shared API keeps audit mandatory, so no cloud caller can write a release without an audit row, and local writes are audited by the same statements. Option B's hardened form closes most of its gap but adds a feature gate and a CI check to protect a hole that Option A never opens. Technical debt: one batch shape and no p1 change. Speed: smallest change, no cross-plan wait.
- **Consequences recorded in the plan**: `Db::migrate` runs `0001_init_auth.sql` then `0003_reading_knowledge.sql` in one script; the local actor is the constant `knowledge-local`; audit IDs are `knowledge-local-<pid>-<unix nanos>-<counter>`; local audit rows are documented as non-authoritative and never synced.
