---
model: sonnet
effort: medium
reason: "Exact code for publish, rollback and the port impl, plus local-D1 publication scenarios."
---

# Task 05: Publish, rollback and the `KnowledgeAdminStore` impl

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Paths are relative to `backend/`; lean environment from task 01.

The shared planners compare the reviewed active pointer with the one the store just read (`StaleActive { active: current, current_revision }`, where `current_revision` is the revision of the release being published or rolled back to), then revision, state and readiness (`NotReady(PublicationReport)`, computed with `current.generation == 0` like the read), and the guard re-checks state, revision, digest and pointer inside the batch.

## 1. Action Items
- [ ] Create `admin/src/knowledge/sql_store/activation.rs`; edit `sql_store/mod.rs` (module line and trait impl)
- [ ] Edit `admin/tests/d1_knowledge/support.rs` (owner context, confirm-all, ready release); create `activation.rs`; edit `main.rs`
- [ ] Red, implement, green, standards check

## 2. Harness

### Edit: `admin/tests/d1_knowledge/support.rs`

Add to the import block:

```rust
use backend_engine_a::knowledge::ConfirmSelection;
use std::collections::BTreeSet;
```

Append at the end of the file:

```rust
pub fn owner() -> WriteCtx {
    WriteCtx::new("owner-1", "req-9", 1_700_000_600)
}

/// Confirms every record the readiness report lists, except `skip`. Returns the number of
/// fields confirmed.
pub fn confirm_all_except(store: &Store, id: &str, revision: u64, skip: Option<&str>) -> u32 {
    let view = block_on(store.view(&rid(id))).expect("release view");
    let records: BTreeSet<String> = view
        .readiness
        .issues
        .into_iter()
        .map(|issue| issue.record)
        .filter(|record| Some(record.as_str()) != skip)
        .collect();
    let selections = records.into_iter().map(ConfirmSelection::Record).collect();
    block_on(store.confirm(
        &staff(),
        &rid(id),
        revision,
        selections,
        "session-3".to_string(),
    ))
    .expect("confirm all")
    .confirmed
}

/// Uploads `body` as a new draft, submits it and confirms everything: `in_review` at
/// revision 2 and ready.
pub fn ready_in_review(store: &Store, id: &str, body: &[u8]) {
    block_on(store.upload(&staff(), &rid(id), body.to_vec(), None, None)).expect("upload");
    block_on(store.submit(&staff(), &rid(id), 1)).expect("submit");
    confirm_all_except(store, id, 2, None);
}
```

### Edit: `admin/tests/d1_knowledge/main.rs`

Add `mod activation;` as the first module line (the list is `activation`, `fixtures`, `reads`, `spike`, `support`, `writes`).

## 3. Tests

### File: `admin/tests/d1_knowledge/activation.rs`

```rust
//! Readiness, publication and rollback on real local D1 through the production store
//! (SPEC-003c Readiness, publication and rollback scenarios).

use crate::fixtures::{base_record, launch, rules_release};
use crate::support::{
    audits, block_on, confirm_all_except, owner, ready_in_review, rid, staff, store, tables,
    Store,
};
use backend_admin::knowledge::model::KnowledgeError;
use backend_engine_a::knowledge::ConfirmSelection;
use backend_knowledge_store::{Active, ReleaseState, StoreError};

fn none() -> Active {
    Active::NONE
}

fn active(id: &str, generation: u64) -> Active {
    Active {
        release_id: Some(rid(id)),
        generation,
    }
}

fn store_error(result: Result<impl std::fmt::Debug, KnowledgeError>) -> StoreError {
    match result {
        Err(KnowledgeError::Store(error)) => error,
        other => panic!("expected a store error, got {other:?}"),
    }
}

fn state_of(store: &Store, id: &str) -> ReleaseState {
    block_on(store.content(&rid(id))).unwrap().state
}

/// Publishes a fresh ready release `id` over `expected`.
fn publish_new(store: &Store, id: &str, expected: &Active) -> Active {
    ready_in_review(store, id, &launch(id, 8, 7));
    block_on(store.publish(&owner(), &rid(id), 2, expected.clone())).unwrap()
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn first_publication_becomes_active_at_generation_one() {
    let store = store("knowledge_admin_activation_first");
    ready_in_review(&store, "r", &launch("r", 8, 7));
    let view = block_on(store.view(&rid("r"))).unwrap();
    assert!(view.readiness.issues.is_empty());
    assert_eq!(view.readiness.missing + view.readiness.unconfirmed, 0);
    let now = block_on(store.publish(&owner(), &rid("r"), 2, none())).unwrap();
    assert_eq!(now, active("r", 1));
    let list = block_on(store.list()).unwrap();
    assert_eq!(list.active, active("r", 1));
    assert_eq!(list.releases[0].state, ReleaseState::Published);
    let last = audits(&store).pop().unwrap();
    assert_eq!(last.0, "knowledge.release.publish");
    assert_eq!(last.1, "owner-1");
    let metadata: serde_json::Value = serde_json::from_str(&last.3).unwrap();
    assert_eq!(metadata["revision"], 2);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn publishing_over_an_active_release_switches_and_keeps_the_old_one_readable() {
    let store = store("knowledge_admin_activation_switch");
    let a = publish_new(&store, "a", &none());
    let r = publish_new(&store, "r", &a);
    assert_eq!(r, active("r", 2));
    assert_eq!(state_of(&store, "a"), ReleaseState::Published);
    assert_eq!(
        block_on(store.content(&rid("a"))).unwrap().bytes,
        launch("a", 8, 7)
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn one_unconfirmed_base_row_blocks_publication_with_the_same_report() {
    let store = store("knowledge_admin_activation_not_ready");
    let a = publish_new(&store, "a", &none());
    block_on(store.upload(&staff(), &rid("r"), launch("r", 8, 7), None, None)).unwrap();
    block_on(store.submit(&staff(), &rid("r"), 1)).unwrap();
    let missing = base_record(5, "work");
    confirm_all_except(&store, "r", 2, Some(&missing));
    let view = block_on(store.view(&rid("r"))).unwrap();
    assert_eq!(view.readiness.issues.len(), 1);
    assert_eq!(view.readiness.issues[0].record, missing);
    assert_eq!(view.readiness.issues[0].field, "score");
    let before = tables(&store);
    match block_on(store.publish(&owner(), &rid("r"), 2, a.clone())) {
        Err(KnowledgeError::Store(StoreError::NotReady(report))) => {
            assert_eq!(report, view.readiness);
        }
        other => panic!("expected NotReady, got {other:?}"),
    }
    assert_eq!(tables(&store), before);
    assert_eq!(block_on(store.list()).unwrap().active, a);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn the_second_owner_tab_is_rejected_with_the_new_active_release() {
    let store = store("knowledge_admin_activation_two_tabs");
    let a = publish_new(&store, "a", &none());
    ready_in_review(&store, "r", &launch("r", 8, 7));
    ready_in_review(&store, "q", &launch("q", 8, 6));
    let seen = a.clone();
    let tab_one = block_on(store.publish(&owner(), &rid("r"), 2, seen.clone())).unwrap();
    assert_eq!(tab_one, active("r", 2));
    let before = tables(&store);
    assert_eq!(
        store_error(block_on(store.publish(&owner(), &rid("q"), 2, seen.clone()))),
        StoreError::StaleActive {
            active: active("r", 2),
            current_revision: 2
        }
    );
    assert_eq!(tables(&store), before);
    assert_eq!(state_of(&store, "q"), ReleaseState::InReview);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn publish_rejects_a_stale_revision_and_a_draft() {
    let store = store("knowledge_admin_activation_publish_rejected");
    ready_in_review(&store, "r", &launch("r", 8, 7));
    assert_eq!(
        store_error(block_on(store.publish(&owner(), &rid("r"), 1, none()))),
        StoreError::StaleRevision { current: 2 }
    );
    block_on(store.upload(&staff(), &rid("d"), rules_release("d", 4), None, None)).unwrap();
    assert_eq!(
        store_error(block_on(store.publish(&owner(), &rid("d"), 1, none()))),
        StoreError::WrongState(ReleaseState::Draft)
    );
    assert_eq!(block_on(store.list()).unwrap().active, none());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn rollback_reactivates_an_earlier_published_release() {
    let store = store("knowledge_admin_activation_rollback");
    let a = publish_new(&store, "a", &none());
    let b = publish_new(&store, "b", &a);
    let back = block_on(store.rollback(&owner(), &rid("a"), b.clone())).unwrap();
    assert_eq!(back, active("a", 3));
    assert_eq!(state_of(&store, "b"), ReleaseState::Published);
    assert_eq!(block_on(store.list()).unwrap().active, active("a", 3));
    assert_eq!(audits(&store).pop().unwrap().0, "knowledge.release.rollback");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn rollback_rejects_an_unpublished_target_and_a_stale_view() {
    let store = store("knowledge_admin_activation_rollback_rejected");
    let a = publish_new(&store, "a", &none());
    let b = publish_new(&store, "b", &a);
    block_on(store.upload(&staff(), &rid("d"), rules_release("d", 4), None, None)).unwrap();
    let before = tables(&store);
    assert_eq!(
        store_error(block_on(store.rollback(&owner(), &rid("d"), b.clone()))),
        StoreError::NeverPublished
    );
    assert_eq!(
        store_error(block_on(store.rollback(&owner(), &rid("a"), a.clone()))),
        StoreError::StaleActive {
            active: b.clone(),
            current_revision: 2
        }
    );
    assert_eq!(
        store_error(block_on(store.rollback(&owner(), &rid("nope"), b.clone()))),
        StoreError::MissingRelease
    );
    assert_eq!(tables(&store), before);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_failed_switch_leaves_the_previous_release_active_and_r_in_review() {
    let store = store("knowledge_admin_activation_failed_switch");
    let a = publish_new(&store, "a", &none());
    ready_in_review(&store, "r", &launch("r", 8, 7));
    store.sql().db.query(
        "CREATE TRIGGER fail_switch BEFORE UPDATE ON knowledge_active BEGIN SELECT RAISE(ABORT, 'synthetic switch failure'); END",
    );
    let before = tables(&store);
    match block_on(store.publish(&owner(), &rid("r"), 2, a.clone())) {
        Err(KnowledgeError::Infra(error)) => {
            assert_eq!(error.code, "SERVICE_UNAVAILABLE");
            assert!(error
                .internal_detail
                .unwrap_or_default()
                .contains("synthetic switch failure"));
        }
        other => panic!("expected an unavailable database, got {other:?}"),
    }
    assert_eq!(tables(&store), before);
    assert_eq!(block_on(store.list()).unwrap().active, a);
    assert_eq!(state_of(&store, "r"), ReleaseState::InReview);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_published_release_cannot_be_edited_reviewed_or_deleted() {
    let store = store("knowledge_admin_activation_immutable");
    publish_new(&store, "a", &none());
    let before = tables(&store);
    let published = StoreError::WrongState(ReleaseState::Published);
    assert_eq!(
        store_error(block_on(store.upload(
            &staff(),
            &rid("a"),
            launch("a", 8, 6),
            Some(2),
            None
        ))),
        published
    );
    assert_eq!(
        store_error(block_on(store.delete_draft(&staff(), &rid("a"), 2))),
        published
    );
    assert_eq!(
        store_error(block_on(store.submit(&staff(), &rid("a"), 2))),
        published
    );
    assert_eq!(
        store_error(block_on(store.reopen(&staff(), &rid("a"), 2))),
        published
    );
    assert_eq!(
        store_error(block_on(store.confirm(
            &staff(),
            &rid("a"),
            2,
            vec![ConfirmSelection::Record("rules".to_string())],
            "session-3".to_string()
        ))),
        published
    );
    assert_eq!(tables(&store), before);
}
```

## 4. Red

```bash
cargo test -p backend-admin --test d1_knowledge --no-run
```

Expected: FAIL to compile with `no method named `publish` found` (and `rollback`).

## 5. Implementation

### Edit: `admin/src/knowledge/sql_store/mod.rs`

1. Replace `mod write;` with:

```rust
mod activation;
mod write;
```

2. Replace the line `use crate::knowledge::model::{KnowledgeError, ReleaseContent, ReleaseList, ReleaseView};` with:

```rust
use crate::knowledge::model::{
    ConfirmOutcome, KnowledgeError, ReleaseContent, ReleaseList, ReleaseRef, ReleaseView,
    UploadOutcome,
};
use crate::knowledge::store::KnowledgeAdminStore;
use crate::master_data::write::WriteCtx;
use async_trait::async_trait;
use backend_engine_a::knowledge::ConfirmSelection;
```

and merge `ConfirmSelection` into the existing `use backend_engine_a::knowledge::{...}` line so the module imports it once.

3. Insert this block directly before the `#[cfg(test)]` module at the end of the file:

```rust
#[async_trait]
impl<P: KnowledgeSql> KnowledgeAdminStore for SqlKnowledgeStore<P> {
    async fn list_releases(&self) -> Result<ReleaseList, KnowledgeError> {
        self.list().await
    }

    async fn read_release(&self, id: &ReleaseId) -> Result<ReleaseView, KnowledgeError> {
        self.view(id).await
    }

    async fn read_content(&self, id: &ReleaseId) -> Result<ReleaseContent, KnowledgeError> {
        self.content(id).await
    }

    async fn upload(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        body: Vec<u8>,
        expected_revision: Option<u64>,
        source: Option<ReleaseId>,
    ) -> Result<UploadOutcome, KnowledgeError> {
        SqlKnowledgeStore::upload(self, ctx, id, body, expected_revision, source).await
    }

    async fn delete_draft(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<(), KnowledgeError> {
        SqlKnowledgeStore::delete_draft(self, ctx, id, revision).await
    }

    async fn submit(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        SqlKnowledgeStore::submit(self, ctx, id, revision).await
    }

    async fn reopen(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        SqlKnowledgeStore::reopen(self, ctx, id, revision).await
    }

    async fn confirm(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        selections: Vec<ConfirmSelection>,
        review_ref: String,
    ) -> Result<ConfirmOutcome, KnowledgeError> {
        SqlKnowledgeStore::confirm(self, ctx, id, revision, selections, review_ref).await
    }

    async fn publish(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        SqlKnowledgeStore::publish(self, ctx, id, revision, expected).await
    }

    async fn rollback(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        SqlKnowledgeStore::rollback(self, ctx, id, expected).await
    }
}
```

Inherent methods take precedence over trait methods with the same name, so the fully qualified calls above reach the inherent implementations and never recurse.

### File: `admin/src/knowledge/sql_store/activation.rs`

```rust
//! Publish and rollback: the atomic active-pointer switch (D23, D28). The shared planners
//! check the owner's reviewed pointer against the one just read, then revision, state and
//! readiness; the guard re-checks state, revision, digest and pointer inside the batch.

use super::{SqlKnowledgeStore, WRITE_ATTEMPTS};
use crate::knowledge::model::KnowledgeError;
use crate::knowledge::rules::actor;
use crate::knowledge::sql::KnowledgeSql;
use crate::master_data::write::WriteCtx;
use backend_engine_a::knowledge::ReleaseId;
use backend_knowledge_store::{plan_publish, plan_rollback, switched_active, Active};

impl<P: KnowledgeSql> SqlKnowledgeStore<P> {
    pub async fn publish(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let (loaded, current) = self.load(id).await?;
            let stmts = plan_publish(
                id,
                (&loaded.header, &loaded.snapshot, &loaded.evidence),
                revision,
                &current,
                &expected,
                Some(&actor(ctx)),
            )?;
            if self.commit(stmts).await? {
                return Ok(switched_active(id, &current));
            }
        }
        Err(KnowledgeError::busy())
    }

    pub async fn rollback(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        expected: Active,
    ) -> Result<Active, KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let (header, current) = self.header_and_active(id).await?;
            let stmts = plan_rollback(id, &header, &current, &expected, Some(&actor(ctx)))?;
            if self.commit(stmts).await? {
                return Ok(switched_active(id, &current));
            }
        }
        Err(KnowledgeError::busy())
    }
}
```

## 6. Green + Standards Check

```bash
cargo test -p backend-admin --lib knowledge
make test-d1-knowledge-admin
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expected: `make test-d1-knowledge-admin` reports `34 passed; 0 failed` (3 spike + 6 reads + 16 writes + 9 activation); fmt, clippy and `make check` clean.
