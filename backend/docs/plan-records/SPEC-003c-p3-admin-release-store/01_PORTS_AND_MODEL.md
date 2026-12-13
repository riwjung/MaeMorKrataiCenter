---
model: sonnet
effort: medium
reason: "Exact code supplied for new port, model and rule files plus two small edits; no design choices left."
---

# Task 01: Knowledge port traits, model and shared rules

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Prerequisite: plan SPEC-003c-p1 is executed (crate `backend-knowledge-store` exists and builds, engine-a exports `PublicationReport`, `publication_report`, `ConfirmSelection`, `ConfirmGroup`, `ReleaseSnapshot::fields_of`). If `cargo check -p backend-knowledge-store` fails, stop and report.

All paths are relative to `backend/`. Run commands from `backend/` with the lean environment:

```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Edit `admin/Cargo.toml` (dependency on the shared crate and engine-a)
- [ ] Edit `admin/src/lib.rs` (declare `pub mod knowledge;`)
- [ ] Create `admin/src/knowledge/mod.rs`, `model.rs`, `reading_model.rs`, `store.rs`, `rules.rs`, `test_support.rs`
- [ ] Run tests (red), implement, run tests (green), run the standards check

## 2. Harness

### Edit: `admin/Cargo.toml`

In `[dependencies]`, directly after the line `backend-master-data = { path = "../master-data" }`, add:

```toml
backend-engine-a = { path = "../engine-a" }
backend-knowledge-store = { path = "../knowledge-store" }
```

If plan p1 already added `backend-engine-a` to `admin/Cargo.toml`, add only the second line. Then refresh the lock file once:

```bash
cargo metadata --format-version 1 > /dev/null
```

`Cargo.lock` gains the two path dependencies of `backend-admin` and nothing else.

### Edit: `admin/src/lib.rs`

Replace

```rust
pub mod error;
pub mod master_data;
```

with

```rust
pub mod error;
pub mod knowledge;
pub mod master_data;
```

Nothing else in `lib.rs` changes (plan p4 owns the router).

### File: `admin/src/knowledge/mod.rs`

```rust
//! Knowledge release admin (SPEC-003c): the store ports, their values, the rules shared by
//! every adapter and the SQL-port release store. Release logic lives in the shared crate
//! `backend_knowledge_store`; this module only orchestrates reads, plans and batches.

pub mod model;
pub mod reading_model;
pub mod rules;
pub mod store;

#[cfg(test)]
pub mod test_support;
```

### File: `admin/src/knowledge/test_support.rs`

```rust
//! Unit-test helpers of the knowledge module: a waker-free executor, a fixed write context
//! and a minimal valid release document.

use crate::master_data::write::WriteCtx;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

pub fn block_on<F: Future>(fut: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    let mut fut = pin!(fut);
    loop {
        if let Poll::Ready(value) = fut.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

pub const NOW_SECS: u64 = 1_700_000_000;

pub fn ctx() -> WriteCtx {
    WriteCtx::new("staff-1", "req-1", NOW_SECS)
}

pub fn owner_ctx() -> WriteCtx {
    WriteCtx::new("owner-1", "req-2", NOW_SECS + 60)
}

const RULES: &str = r#"{"four_weights":{"numerators":{"past":1,"present":2,"future":3,"expansion":4},"denominator":10},"turn_weights":{"numerators":{"past":2,"present":3,"future":5},"denominator":10},"bounds":{"low":{"numerator":4,"denominator":1},"middle":{"numerator":11,"denominator":2},"high":{"numerator":7,"denominator":1}}}"#;

/// A valid release with only the shared rules. `bounds_low` changes one field.
pub fn rules_release(id: &str, bounds_low: u32) -> Vec<u8> {
    let rules = RULES.replace(
        r#""low":{"numerator":4,"#,
        &format!(r#""low":{{"numerator":{bounds_low},"#),
    );
    format!(r#"{{"schema_version":1,"release_id":"{id}","rules":{rules}}}"#).into_bytes()
}
```

## 3. Tests

### File: `admin/src/knowledge/rules.rs` (test module at the end of the file; the full file is in section 5)

For the red run, create `rules.rs` with only the `use` lines of section 5 and this test module.

The module `test_support` is `pub` inside `#[cfg(test)]`, so helpers that later tasks use first (`block_on`, `owner_ctx`, `rules_release`) raise no dead-code warning.

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;
    use crate::knowledge::model::KnowledgeError;
    use crate::knowledge::test_support::{ctx, NOW_SECS};
    use backend_engine_a::knowledge::ReleaseId;
    use backend_knowledge_store::audit::EVENT_UPLOAD;
    use backend_knowledge_store::StoreError;

    #[test]
    fn actor_takes_user_and_time_from_the_context_with_a_fresh_id() {
        let first = actor(&ctx());
        let second = actor(&ctx());
        assert_eq!(first.actor_user_id, "staff-1");
        assert_eq!(first.created_at, NOW_SECS);
        assert_eq!(first.id.len(), 36);
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn confirmation_takes_actor_and_time_from_the_context() {
        let made = confirmation(&ctx(), "session-3".to_string());
        assert_eq!(made.actor_id, "staff-1");
        assert_eq!(
            made.confirmed_at_unix_ms,
            i64::try_from(NOW_SECS).unwrap() * 1000
        );
        assert_eq!(made.review_ref, "session-3");
    }

    #[test]
    fn audit_event_row_carries_ids_and_never_content() {
        let id: ReleaseId = "a".parse().unwrap();
        let audit = Audit::new(&actor(&ctx()), EVENT_UPLOAD, &id, Some(1));
        let row = audit_event(&audit);
        assert_eq!(row.id, audit.id);
        assert_eq!(row.actor_user_id.as_deref(), Some("staff-1"));
        assert_eq!(row.event_type, "knowledge.release.upload");
        assert_eq!(row.target_id.as_deref(), Some("a"));
        assert_eq!(row.created_at, NOW_SECS);
        let metadata: serde_json::Value = serde_json::from_str(&row.metadata_json).unwrap();
        assert_eq!(metadata["release_id"], "a");
        assert_eq!(metadata["revision"], 1);
    }

    #[test]
    fn busy_is_a_conflict_and_infra_keeps_its_status() {
        let KnowledgeError::Infra(busy) = KnowledgeError::busy() else {
            panic!("busy must be Infra");
        };
        assert_eq!(busy.code, "CONFLICT");
        let wrapped = KnowledgeError::from(AppError::service_unavailable("down"));
        assert!(matches!(wrapped, KnowledgeError::Infra(ref e) if e.code == "SERVICE_UNAVAILABLE"));
        assert!(matches!(
            KnowledgeError::from(StoreError::MissingRelease),
            KnowledgeError::Store(StoreError::MissingRelease)
        ));
    }
}
```


## 4. Red (run before implementing)

```bash
cargo test -p backend-admin --lib knowledge::rules
```

Expected: FAIL to compile with `cannot find function `resolve_fields` in this scope` (and the same for `actor`, `confirmation`, `audit_event`, `KnowledgeError`).

## 5. Implementation

### File: `admin/src/knowledge/model.rs`

```rust
//! Values of the knowledge release admin port (p4 request R2). Only `ReleaseContent::bytes`
//! carries release content; every other value holds identifiers, states, counts and digests.

use crate::error::AppError;
use backend_engine_a::knowledge::{PublicationReport, ReleaseId};
use backend_knowledge_store::{Active, ReleaseState, StoreError};

/// One row of the release list, as the shared crate decodes it.
pub use backend_knowledge_store::ReleaseSummary;

/// Every stored release ordered by release ID, and the active pointer
/// (`release_id: None, generation: 0` before the first publication).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseList {
    pub releases: Vec<ReleaseSummary>,
    pub active: Active,
}

/// One release with the readiness report of the same check publication enforces.
#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseView {
    pub release_id: ReleaseId,
    pub state: ReleaseState,
    pub revision: u64,
    pub readiness: PublicationReport,
}

/// The stored release JSON exactly as uploaded, verified against its size and digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseContent {
    pub release_id: ReleaseId,
    pub state: ReleaseState,
    pub revision: u64,
    pub bytes: Vec<u8>,
}

/// A release's identity after a write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseRef {
    pub release_id: ReleaseId,
    pub state: ReleaseState,
    pub revision: u64,
}

/// `created` is true for a new draft at revision 1 (HTTP 201) and false for a replaced
/// draft (HTTP 200).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadOutcome {
    pub created: bool,
    pub release: ReleaseRef,
}

/// `confirmed` counts the distinct fields that received evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmOutcome {
    pub release_id: ReleaseId,
    pub revision: u64,
    pub confirmed: u32,
}

/// The port error (p4 request R1). Every rule failure is `Store`; `Infra` is a transport,
/// decode or contention failure already classified as an `AppError`. p4 owns the one
/// `From<KnowledgeError> for AppError`; this plan never maps `StoreError` to `AppError`.
#[derive(Debug, Clone)]
pub enum KnowledgeError {
    Store(StoreError),
    Infra(AppError),
}

impl KnowledgeError {
    /// Every guarded batch was rejected although each re-read allowed the write
    /// (concurrent writers): 409 `CONFLICT`.
    pub fn busy() -> Self {
        Self::Infra(AppError::conflict(
            "The release changed while the request ran; reload it and retry.",
        ))
    }
}

impl From<StoreError> for KnowledgeError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

impl From<AppError> for KnowledgeError {
    fn from(error: AppError) -> Self {
        Self::Infra(error)
    }
}
```


### File: `admin/src/knowledge/reading_model.rs`

```rust
//! Values of the owner reading port. Plan SPEC-003c-p5 owns the contents of these types
//! after this file is created: it may replace the `serde_json::Value` fields with the typed
//! records it moves to `engine-a`. The cursor here is the decoded position; p5's
//! `knowledge::cursor` signs and encodes it.

use serde::Serialize;
use serde_json::Value;

pub type ReadingId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReadingFilter {
    pub needs_owner_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub started_at: u64,
    pub reading_id: ReadingId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReadingSummary {
    pub reading_id: ReadingId,
    pub started_at: u64,
    pub release_id: String,
    pub category: String,
    pub question_type: String,
    pub fourth_card_drawn: bool,
    pub needs_owner: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReadingPage {
    pub readings: Vec<ReadingSummary>,
    pub next: Option<Cursor>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StageTrace {
    pub stage: String,
    pub result: Value,
    pub trace: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReadingTrace {
    pub reading_id: ReadingId,
    pub release_id: String,
    pub selection: Value,
    pub cards: Value,
    pub stages: Vec<StageTrace>,
}
```

### File: `admin/src/knowledge/store.rs`

```rust
//! The two admin ports of SPEC-003c. The store, not the handler, decides missing release,
//! stale revision, stale active release, wrong state and readiness, inside the guarded
//! write. Every write takes `WriteCtx` for actor and time and commits exactly one audit
//! event in the same atomic batch. Signatures follow p4 request R3.

use crate::error::AppError;
use crate::knowledge::reading_model::{Cursor, ReadingFilter, ReadingId, ReadingPage, ReadingTrace};
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;
use backend_engine_a::knowledge::{ConfirmSelection, ReleaseId};
use backend_knowledge_store::Active;

pub use crate::knowledge::model::{
    ConfirmOutcome, KnowledgeError, ReleaseContent, ReleaseList, ReleaseRef, ReleaseSummary,
    ReleaseView, UploadOutcome,
};

#[async_trait]
pub trait KnowledgeAdminStore: Send + Sync {
    async fn list_releases(&self) -> Result<ReleaseList, KnowledgeError>;
    async fn read_release(&self, id: &ReleaseId) -> Result<ReleaseView, KnowledgeError>;
    async fn read_content(&self, id: &ReleaseId) -> Result<ReleaseContent, KnowledgeError>;
    /// Creates a draft at revision 1 (`expected_revision` must be `None`, `source` allowed)
    /// or replaces a draft at `expected_revision` (R4: no revision on an existing release is
    /// `StaleRevision { current }`, a revision on an absent ID is `MissingRelease`).
    async fn upload(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        body: Vec<u8>,
        expected_revision: Option<u64>,
        source: Option<ReleaseId>,
    ) -> Result<UploadOutcome, KnowledgeError>;
    async fn delete_draft(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<(), KnowledgeError>;
    async fn submit(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError>;
    async fn reopen(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError>;
    /// Actor and time come from `ctx`; the route validated `review_ref`, and the shared
    /// planner checks it again.
    async fn confirm(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        selections: Vec<ConfirmSelection>,
        review_ref: String,
    ) -> Result<ConfirmOutcome, KnowledgeError>;
    /// Owner only (checked by the route). Returns the new active pointer.
    async fn publish(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        expected: Active,
    ) -> Result<Active, KnowledgeError>;
    /// Owner only (checked by the route). `id` is the target and must have been published.
    async fn rollback(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        expected: Active,
    ) -> Result<Active, KnowledgeError>;
}

#[async_trait]
pub trait ReadingAdminStore: Send + Sync {
    /// Unexpired readings newest first, at most 50. Never writes an audit event.
    async fn list_readings(
        &self,
        filter: ReadingFilter,
        cursor: Option<Cursor>,
    ) -> Result<ReadingPage, AppError>;
    /// One reading and its stage traces. `Ok` only if the trace-read audit row committed in
    /// the same batch. A missing, expired or deleted reading is the same `404`.
    async fn open_reading_trace(
        &self,
        ctx: &WriteCtx,
        id: &ReadingId,
    ) -> Result<ReadingTrace, AppError>;
}
```


### File: `admin/src/knowledge/rules.rs`

```rust
//! Helpers shared by the SQL release store and the memory adapter: the audit actor and the
//! confirmation provenance come from the verified `WriteCtx`, and the memory adapter's audit
//! row has the same shape as the shared crate's audit insert. Selection resolution, state,
//! revision and active checks live in `backend_knowledge_store`.

use crate::master_data::write::{new_audit_id, WriteCtx};
use crate::ports::AuditEventInput;
use backend_knowledge_store::{Audit, AuditActor, Confirmation};

/// The audit actor of one write, with a fresh UUID audit ID.
pub fn actor(ctx: &WriteCtx) -> AuditActor {
    AuditActor {
        id: new_audit_id(),
        actor_user_id: ctx.actor_user_id.clone(),
        created_at: ctx.now_secs,
    }
}

/// Provenance of a confirmation: the verified actor and the request time in milliseconds.
pub fn confirmation(ctx: &WriteCtx, review_ref: String) -> Confirmation {
    Confirmation {
        actor_id: ctx.actor_user_id.clone(),
        confirmed_at_unix_ms: i64::try_from(ctx.now_secs.saturating_mul(1000))
            .unwrap_or(i64::MAX),
        review_ref,
    }
}

/// The `audit_events` row of a release audit; the memory adapter pushes it.
pub fn audit_event(audit: &Audit) -> AuditEventInput {
    AuditEventInput {
        id: audit.id.clone(),
        actor_user_id: Some(audit.actor_user_id.clone()),
        event_type: audit.event_type.to_string(),
        target_id: Some(audit.release_id.clone()),
        metadata_json: audit.metadata_json(),
        created_at: audit.created_at,
    }
}

// The test module from section 3 follows here, unchanged.
```

Append the `#[cfg(test)] mod tests { ... }` block from section 3 at the end of `rules.rs`, replacing the comment line.


## 6. Green + Standards Check

```bash
cargo test -p backend-admin --lib knowledge::rules
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
```

Expected: `test result: ok. 4 passed; 0 failed`; fmt and both clippy runs report no errors. If `cargo fmt --all --check` reports a diff only in files of this task, run `cargo fmt -p backend-admin` once and re-run the check; never reformat other crates.
