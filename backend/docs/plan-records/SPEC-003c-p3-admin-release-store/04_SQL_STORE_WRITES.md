---
model: sonnet
effort: medium
reason: "Exact code for five guarded writes and their local-D1 scenario tests; every branch is written out."
---

# Task 04: Upload, delete, submit, reopen and confirm

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Paths are relative to `backend/`; lean environment from task 01.

Write rule (from `sql_store/mod.rs`): read, plan with the shared crate, send one guarded batch. `SqlFailure::Rejected` means the state changed after the read; loop and read again. The shared planner reports the specific error on the re-read. After `WRITE_ATTEMPTS` rejected batches the write is `KnowledgeError::busy()` (409 `CONFLICT`). Each committed batch contains exactly one audit insert (the shared crate puts it last).

## 1. Action Items
- [ ] Create `admin/src/knowledge/sql_store/write.rs`; edit `sql_store/mod.rs`
- [ ] Edit `admin/tests/d1_knowledge/support.rs` (race hook, table snapshot, audit rows) and `fixtures.rs` (`base_record`); create `writes.rs`; edit `main.rs`
- [ ] Red, implement, green, standards check

## 2. Harness

### Edit: `admin/tests/d1_knowledge/support.rs`

1. Replace the `LocalSql` struct, its `impl LocalSql` block and its `impl KnowledgeSql for LocalSql` block with:

```rust
/// `KnowledgeSql` over an isolated local D1. Each batch is written to `batch.sql` in the
/// database's state directory and run with `wrangler d1 execute --file`, so large blob
/// literals never pass through the command line. `races` holds SQL scripts; before each
/// guarded batch (one that writes `knowledge_write_guard`) the first queued script runs as
/// its own statement, simulating a concurrent writer between the store's read and write.
pub struct LocalSql {
    pub db: D1Local,
    pub races: Mutex<VecDeque<String>>,
}

impl LocalSql {
    /// A fresh database under `target/tmp/d1/<name>` with every migration applied.
    pub fn migrated(name: &str) -> Self {
        Self {
            db: D1Local::migrated(name),
            races: Mutex::new(VecDeque::new()),
        }
    }
}

#[async_trait]
impl KnowledgeSql for LocalSql {
    async fn batch(&self, stmts: Vec<Stmt>) -> Result<Vec<Vec<String>>, SqlFailure> {
        if stmts
            .iter()
            .any(|stmt| stmt.sql.contains("knowledge_write_guard"))
        {
            let race = self.races.lock().expect("race queue").pop_front();
            if let Some(race) = race {
                self.db.query(&race);
            }
        }
        let script: String = stmts
            .iter()
            .map(|stmt| format!("{};\n", stmt.to_literal_sql()))
            .collect();
        let path = self.db.state_dir().join("batch.sql");
        std::fs::write(&path, script).expect("write the batch script");
        match self.db.exec_file(&path) {
            Ok(sets) => Ok(sets
                .iter()
                .map(|rows| {
                    rows.iter()
                        .filter_map(|row| row.get("row_json"))
                        .filter_map(|value| value.as_str().map(str::to_string))
                        .collect()
                })
                .collect()),
            Err(cause) => Err(classify_failure(&cause)),
        }
    }
}
```

2. Add to the import block at the top:

```rust
use d1_local::Row;
use std::collections::VecDeque;
use std::sync::Mutex;
```

3. Append at the end of the file:

```rust
/// Every knowledge table plus `audit_events`, for "nothing changed" comparisons.
pub const KNOWLEDGE_TABLES: [&str; 5] = [
    "knowledge_releases",
    "knowledge_chunks",
    "knowledge_evidence",
    "knowledge_active",
    "audit_events",
];

pub fn tables(store: &Store) -> Vec<Vec<Row>> {
    store.sql().db.snapshot(&KNOWLEDGE_TABLES)
}

/// `(event_type, actor_user_id, target_id, metadata_json)` of every audit row in order.
pub fn audits(store: &Store) -> Vec<(String, String, String, String)> {
    store
        .sql()
        .db
        .query("SELECT event_type, actor_user_id, target_id, metadata_json FROM audit_events ORDER BY rowid")
        .iter()
        .map(|row| {
            let text = |key: &str| row[key].as_str().expect("text column").to_string();
            (
                text("event_type"),
                text("actor_user_id"),
                text("target_id"),
                text("metadata_json"),
            )
        })
        .collect()
}

/// `(record, field, actor_id, confirmed_at_unix_ms, review_ref)` of a release's evidence,
/// ordered by record and field.
pub fn evidence_rows(store: &Store, id: &str) -> Vec<(String, String, String, i64, String)> {
    store
        .sql()
        .db
        .query(&format!(
            "SELECT record, field, actor_id, confirmed_at_unix_ms, review_ref FROM knowledge_evidence WHERE release_id = '{id}' ORDER BY record, field"
        ))
        .iter()
        .map(|row| {
            let text = |key: &str| row[key].as_str().expect("text column").to_string();
            (
                text("record"),
                text("field"),
                text("actor_id"),
                row["confirmed_at_unix_ms"].as_i64().expect("integer"),
                text("review_ref"),
            )
        })
        .collect()
}

pub fn count(store: &Store, table: &str) -> i64 {
    store.sql().db.count(table)
}
```

### Edit: `admin/tests/d1_knowledge/fixtures.rs`

Append:

```rust
/// The evidence record of the base row of seed card `index` in `category`, for example
/// `base_rows/<card>/love`.
pub fn base_record(index: usize, category: &str) -> String {
    let catalog: Value =
        serde_json::from_str(include_str!("../../../seed/cards.json")).expect("seed cards");
    let card = catalog[index]["id"].as_str().expect("card id");
    format!("base_rows/{card}/{category}")
}
```

### Edit: `admin/tests/d1_knowledge/main.rs`

Replace `mod support;` with:

```rust
mod support;
mod writes;
```

Keep the other lines. The list is then `fixtures`, `reads`, `spike`, `support`, `writes`, which is the sorted order rustfmt requires.

## 3. Tests

### File: `admin/tests/d1_knowledge/writes.rs`

```rust
//! Upload, delete, submit, reopen and confirm on real local D1 through the production
//! store (SPEC-003c Upload, Review and confirmation, Audit scenarios).

use crate::fixtures::{base_record, launch, rules_release};
use crate::support::{
    audits, block_on, count, evidence_rows, rid, staff, store, tables, Store,
};
use backend_admin::knowledge::model::KnowledgeError;
use backend_engine_a::knowledge::{parse_release_json, Category, ConfirmGroup, ConfirmSelection};
use backend_knowledge_store::{ReleaseState, StoreError};
use std::collections::BTreeSet;

const STAFF_MS: i64 = 1_700_000_000_000;

fn upload_new(store: &Store, id: &str, body: &[u8]) {
    let outcome = block_on(store.upload(&staff(), &rid(id), body.to_vec(), None, None)).unwrap();
    assert!(outcome.created);
    assert_eq!(outcome.release.revision, 1);
}

fn record(name: String) -> ConfirmSelection {
    ConfirmSelection::Record(name)
}

fn confirm(store: &Store, id: &str, revision: u64, selections: Vec<ConfirmSelection>) -> u32 {
    block_on(store.confirm(
        &staff(),
        &rid(id),
        revision,
        selections,
        "session-3".to_string(),
    ))
    .unwrap()
    .confirmed
}

fn store_error(result: Result<impl std::fmt::Debug, KnowledgeError>) -> StoreError {
    match result {
        Err(KnowledgeError::Store(error)) => error,
        other => panic!("expected a store error, got {other:?}"),
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn upload_creates_a_draft_at_revision_one_with_one_audit_event() {
    let store = store("knowledge_admin_writes_create");
    let body = launch("r", 8, 7);
    upload_new(&store, "r", &body);
    let content = block_on(store.content(&rid("r"))).unwrap();
    assert_eq!(content.bytes, body);
    assert_eq!(content.state, ReleaseState::Draft);
    assert_eq!(content.revision, 1);
    let rows = audits(&store);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, "knowledge.release.upload");
    assert_eq!(rows[0].1, "staff-1");
    assert_eq!(rows[0].2, "r");
    let metadata: serde_json::Value = serde_json::from_str(&rows[0].3).unwrap();
    assert_eq!(metadata["release_id"], "r");
    assert_eq!(metadata["revision"], 1);
    assert!(!rows[0].3.contains("Synthetic"));
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn an_invalid_score_names_the_record_and_field_and_writes_nothing() {
    let store = store("knowledge_admin_writes_invalid");
    let before = tables(&store);
    let error = store_error(block_on(store.upload(
        &staff(),
        &rid("r"),
        launch("r", 8, 11),
        None,
        None,
    )));
    let StoreError::InvalidKnowledge(diagnostics) = error else {
        panic!("expected InvalidKnowledge, got {error:?}");
    };
    assert!(diagnostics
        .iter()
        .any(|d| d.record == "input/base_rows/0/score" && d.field == "score"));
    assert_eq!(tables(&store), before);
    assert_eq!(count(&store, "knowledge_chunks"), 0);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_body_for_another_release_id_is_rejected() {
    let store = store("knowledge_admin_writes_mismatch");
    let before = tables(&store);
    assert_eq!(
        store_error(block_on(store.upload(
            &staff(),
            &rid("r"),
            rules_release("other", 4),
            None,
            None
        ))),
        StoreError::ReleaseIdMismatch
    );
    assert_eq!(tables(&store), before);
}

/// Draft `r` at revision 3 whose fields A (base row 1 score) and B (base row 0 score) are
/// confirmed: upload (1), submit (2), confirm A and B, reopen (3).
fn draft_at_three_with_a_and_b(store: &Store) {
    upload_new(store, "r", &launch("r", 8, 7));
    block_on(store.submit(&staff(), &rid("r"), 1)).unwrap();
    assert_eq!(
        confirm(
            store,
            "r",
            2,
            vec![record(base_record(1, "love")), record(base_record(0, "love"))]
        ),
        2
    );
    block_on(store.reopen(&staff(), &rid("r"), 2)).unwrap();
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn replacing_a_draft_keeps_evidence_of_unchanged_fields_only() {
    let store = store("knowledge_admin_writes_replace");
    draft_at_three_with_a_and_b(&store);
    let outcome =
        block_on(store.upload(&staff(), &rid("r"), launch("r", 8, 6), Some(3), None)).unwrap();
    assert!(!outcome.created);
    assert_eq!(outcome.release.revision, 4);
    let kept: Vec<String> = evidence_rows(&store, "r")
        .into_iter()
        .map(|row| row.0)
        .collect();
    assert_eq!(kept, vec![base_record(1, "love")]);
    let content = block_on(store.content(&rid("r"))).unwrap();
    assert_eq!(content.bytes, launch("r", 8, 6));
    assert_eq!(content.revision, 4);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_second_tab_with_a_stale_revision_gets_the_current_revision() {
    let store = store("knowledge_admin_writes_stale_upload");
    draft_at_three_with_a_and_b(&store);
    block_on(store.upload(&staff(), &rid("r"), launch("r", 8, 6), Some(3), None)).unwrap();
    let before = tables(&store);
    assert_eq!(
        store_error(block_on(store.upload(
            &staff(),
            &rid("r"),
            launch("r", 8, 5),
            Some(3),
            None
        ))),
        StoreError::StaleRevision { current: 4 }
    );
    assert_eq!(tables(&store), before);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_new_draft_carries_source_evidence_for_identical_fields_only() {
    let store = store("knowledge_admin_writes_source");
    upload_new(&store, "s", &launch("s", 8, 7));
    block_on(store.submit(&staff(), &rid("s"), 1)).unwrap();
    confirm(
        &store,
        "s",
        2,
        vec![record(base_record(1, "love")), record(base_record(0, "love"))],
    );
    let outcome = block_on(store.upload(
        &staff(),
        &rid("t"),
        launch("t", 8, 6),
        None,
        Some(rid("s")),
    ))
    .unwrap();
    assert!(outcome.created);
    assert_eq!(
        evidence_rows(&store, "t"),
        vec![(
            base_record(1, "love"),
            "score".to_string(),
            "staff-1".to_string(),
            STAFF_MS,
            "session-3".to_string()
        )]
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn an_unknown_source_is_rejected_and_nothing_changes() {
    let store = store("knowledge_admin_writes_no_source");
    let before = tables(&store);
    assert_eq!(
        store_error(block_on(store.upload(
            &staff(),
            &rid("t"),
            rules_release("t", 4),
            None,
            Some(rid("x"))
        ))),
        StoreError::MissingSource
    );
    assert_eq!(tables(&store), before);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn upload_to_a_release_under_review_is_rejected() {
    let store = store("knowledge_admin_writes_locked");
    upload_new(&store, "r", &rules_release("r", 4));
    block_on(store.submit(&staff(), &rid("r"), 1)).unwrap();
    let before = tables(&store);
    assert_eq!(
        store_error(block_on(store.upload(
            &staff(),
            &rid("r"),
            rules_release("r", 5),
            Some(2),
            None
        ))),
        StoreError::WrongState(ReleaseState::InReview)
    );
    assert_eq!(tables(&store), before);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn submit_and_reopen_each_increment_the_revision_and_audit_once() {
    let store = store("knowledge_admin_writes_review");
    upload_new(&store, "r", &rules_release("r", 4));
    let submitted = block_on(store.submit(&staff(), &rid("r"), 1)).unwrap();
    assert_eq!(submitted.state, ReleaseState::InReview);
    assert_eq!(submitted.revision, 2);
    let reopened = block_on(store.reopen(&staff(), &rid("r"), 2)).unwrap();
    assert_eq!(reopened.state, ReleaseState::Draft);
    assert_eq!(reopened.revision, 3);
    let events: Vec<String> = audits(&store).into_iter().map(|row| row.0).collect();
    assert_eq!(
        events,
        vec![
            "knowledge.release.upload",
            "knowledge.release.submit",
            "knowledge.release.reopen"
        ]
    );
    let last: serde_json::Value = serde_json::from_str(&audits(&store)[2].3).unwrap();
    assert_eq!(last["revision"], 3);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn confirming_the_love_group_records_exactly_its_fields_with_provenance() {
    let store = store("knowledge_admin_writes_love");
    let body = launch("r", 8, 7);
    upload_new(&store, "r", &body);
    block_on(store.submit(&staff(), &rid("r"), 1)).unwrap();
    let love = ConfirmSelection::Group(ConfirmGroup::Category(Category::Love));
    let expected: BTreeSet<(String, String)> = parse_release_json(&body)
        .unwrap()
        .fields_of(&love)
        .unwrap()
        .into_iter()
        .map(|key| (key.record, key.field))
        .collect();
    let confirmed = confirm(&store, "r", 2, vec![love]);
    let rows = evidence_rows(&store, "r");
    assert_eq!(confirmed as usize, expected.len());
    let recorded: BTreeSet<(String, String)> =
        rows.iter().map(|row| (row.0.clone(), row.1.clone())).collect();
    assert_eq!(recorded, expected);
    assert!(rows
        .iter()
        .all(|row| row.2 == "staff-1" && row.3 == STAFF_MS && row.4 == "session-3"));
    assert!(rows.iter().all(|row| !row.0.contains("/work")));
    assert_eq!(audits(&store).last().unwrap().0, "knowledge.release.confirm");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn confirming_the_rules_group_touches_only_the_three_rules() {
    let store = store("knowledge_admin_writes_rules");
    upload_new(&store, "r", &launch("r", 8, 7));
    block_on(store.submit(&staff(), &rid("r"), 1)).unwrap();
    confirm(&store, "r", 2, vec![ConfirmSelection::Group(ConfirmGroup::Rules)]);
    let fields: Vec<(String, String)> = evidence_rows(&store, "r")
        .into_iter()
        .map(|row| (row.0, row.1))
        .collect();
    assert_eq!(
        fields,
        vec![
            ("rules".to_string(), "bounds".to_string()),
            ("rules".to_string(), "four_weights".to_string()),
            ("rules".to_string(), "turn_weights".to_string()),
        ]
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn rejected_confirmations_record_no_evidence() {
    let store = store("knowledge_admin_writes_confirm_rejected");
    upload_new(&store, "r", &rules_release("r", 4));
    let rules = || vec![ConfirmSelection::Group(ConfirmGroup::Rules)];
    let attempt = |revision: u64, review_ref: String, selections| {
        block_on(store.confirm(&staff(), &rid("r"), revision, selections, review_ref))
    };
    let before = tables(&store);
    // Draft: not under review.
    assert_eq!(
        store_error(attempt(1, "session-3".to_string(), rules())),
        StoreError::WrongState(ReleaseState::Draft)
    );
    block_on(store.submit(&staff(), &rid("r"), 1)).unwrap();
    block_on(store.reopen(&staff(), &rid("r"), 2)).unwrap();
    block_on(store.submit(&staff(), &rid("r"), 3)).unwrap();
    let under_review = tables(&store);
    // Stale revision: reopen and submit moved it to 4.
    assert_eq!(
        store_error(attempt(2, "session-3".to_string(), rules())),
        StoreError::StaleRevision { current: 4 }
    );
    // 129-byte review reference.
    assert_eq!(
        store_error(attempt(4, "x".repeat(129), rules())),
        StoreError::InvalidConfirmation
    );
    // Unknown record.
    assert_eq!(
        store_error(attempt(
            4,
            "session-3".to_string(),
            vec![record("cards/no_such_card".to_string())]
        )),
        StoreError::UnconfirmableField
    );
    // Empty selection.
    assert_eq!(
        store_error(attempt(4, "session-3".to_string(), Vec::new())),
        StoreError::InvalidConfirmation
    );
    assert_ne!(before, under_review);
    assert_eq!(tables(&store), under_review);
    assert_eq!(count(&store, "knowledge_evidence"), 0);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn deleting_a_draft_removes_content_and_evidence_and_audits_once() {
    let store = store("knowledge_admin_writes_delete");
    draft_at_three_with_a_and_b(&store);
    block_on(store.delete_draft(&staff(), &rid("r"), 3)).unwrap();
    for table in ["knowledge_releases", "knowledge_chunks", "knowledge_evidence"] {
        assert_eq!(count(&store, table), 0, "{table}");
    }
    assert!(block_on(store.list()).unwrap().releases.is_empty());
    assert_eq!(audits(&store).last().unwrap().0, "knowledge.release.delete");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn delete_rejects_review_state_stale_revision_and_missing_release() {
    let store = store("knowledge_admin_writes_delete_rejected");
    upload_new(&store, "r", &rules_release("r", 4));
    let before = tables(&store);
    assert_eq!(
        store_error(block_on(store.delete_draft(&staff(), &rid("r"), 7))),
        StoreError::StaleRevision { current: 1 }
    );
    assert_eq!(tables(&store), before);
    block_on(store.submit(&staff(), &rid("r"), 1)).unwrap();
    let under_review = tables(&store);
    assert_eq!(
        store_error(block_on(store.delete_draft(&staff(), &rid("r"), 2))),
        StoreError::WrongState(ReleaseState::InReview)
    );
    assert_eq!(
        store_error(block_on(store.delete_draft(&staff(), &rid("nope"), 1))),
        StoreError::MissingRelease
    );
    assert_eq!(tables(&store), under_review);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_change_between_read_and_write_is_reported_after_a_re_read() {
    let store = store("knowledge_admin_writes_race");
    upload_new(&store, "r", &rules_release("r", 4));
    store.sql().races.lock().unwrap().push_back(
        "UPDATE knowledge_releases SET revision = 2 WHERE release_id = 'r'".to_string(),
    );
    assert_eq!(
        store_error(block_on(store.submit(&staff(), &rid("r"), 1))),
        StoreError::StaleRevision { current: 2 }
    );
    assert_eq!(audits(&store).len(), 1);
    let content = block_on(store.content(&rid("r"))).unwrap();
    assert_eq!(content.state, ReleaseState::Draft);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_write_that_loses_every_race_is_busy_and_changes_nothing_else() {
    let store = store("knowledge_admin_writes_busy");
    upload_new(&store, "r", &rules_release("r", 4));
    for _ in 0..2 {
        store.sql().races.lock().unwrap().push_back(
            "UPDATE knowledge_releases SET payload_digest = randomblob(32) WHERE release_id = 'r'"
                .to_string(),
        );
    }
    assert!(matches!(
        block_on(store.submit(&staff(), &rid("r"), 1)),
        Err(KnowledgeError::Infra(ref error)) if error.code == "CONFLICT"
    ));
    assert_eq!(audits(&store).len(), 1);
    let list = block_on(store.list()).unwrap();
    assert_eq!(list.releases[0].state, ReleaseState::Draft);
    assert_eq!(list.releases[0].revision, 1);
}
```

The last test changes the stored digest before each guarded batch. p1's release guard compares state, revision and the digest (as upper-case hex), so each batch is rejected while each re-read (header only, no payload decode) still allows the submit. If it fails because the transition commits, report it to the Plan Auditor (cross-plan assumption A3); do not change the test.

## 4. Red

```bash
cargo test -p backend-admin --test d1_knowledge --no-run
```

Expected: FAIL to compile with `no method named `upload` found for struct `SqlKnowledgeStore`` (and `submit`, `reopen`, `confirm`, `delete_draft`).

## 5. Implementation

### Edit: `admin/src/knowledge/sql_store/mod.rs`

Directly after the module doc comment and before the first `use`, add:

```rust
mod write;
```

### File: `admin/src/knowledge/sql_store/write.rs`

```rust
//! Upload, delete, submit, reopen and confirm: read, plan with the shared crate, one
//! guarded batch, re-read on rejection (see the module doc of `sql_store`).

use super::{SqlKnowledgeStore, WRITE_ATTEMPTS};
use crate::knowledge::model::{ConfirmOutcome, KnowledgeError, ReleaseRef, UploadOutcome};
use crate::knowledge::rules::{actor, confirmation};
use crate::knowledge::sql::{KnowledgeSql, SqlFailure};
use crate::master_data::write::WriteCtx;
use backend_engine_a::knowledge::{ConfirmSelection, ReleaseId};
use backend_knowledge_store::{
    plan_confirm, plan_delete, plan_transition, plan_upload, resolve_selection, ReleaseState,
    Stmt, StoreError,
};

impl<P: KnowledgeSql> SqlKnowledgeStore<P> {
    /// Sends one guarded batch. `Ok(true)`: committed with its audit row. `Ok(false)`: the
    /// guard rejected it and nothing was written.
    pub(super) async fn commit(&self, stmts: Vec<Stmt>) -> Result<bool, KnowledgeError> {
        match self.sql.batch(stmts).await {
            Ok(_) => Ok(true),
            Err(SqlFailure::Rejected) => Ok(false),
            Err(other) => Err(other.into()),
        }
    }

    pub async fn upload(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        body: Vec<u8>,
        expected_revision: Option<u64>,
        source: Option<ReleaseId>,
    ) -> Result<UploadOutcome, KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let target = self.target(id).await?;
            let origin = match &source {
                Some(source_id) => match self.load(source_id).await {
                    Ok((loaded, _)) => Some(loaded),
                    Err(KnowledgeError::Store(StoreError::MissingRelease)) => {
                        return Err(StoreError::MissingSource.into())
                    }
                    Err(error) => return Err(error),
                },
                None => None,
            };
            let stmts = plan_upload(
                id,
                &body,
                target
                    .as_ref()
                    .map(|(header, evidence)| (header, evidence.as_slice())),
                origin.as_ref().map(|loaded| {
                    (
                        &loaded.header,
                        &loaded.snapshot,
                        loaded.evidence.as_slice(),
                    )
                }),
                expected_revision,
                Some(&actor(ctx)),
            )?;
            if self.commit(stmts).await? {
                let revision = target
                    .as_ref()
                    .map_or(1, |(header, _)| header.revision.saturating_add(1));
                return Ok(UploadOutcome {
                    created: target.is_none(),
                    release: ReleaseRef {
                        release_id: id.clone(),
                        state: ReleaseState::Draft,
                        revision,
                    },
                });
            }
        }
        Err(KnowledgeError::busy())
    }

    pub async fn delete_draft(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<(), KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let (header, _) = self.header_and_active(id).await?;
            let stmts = plan_delete(id, &header, revision, Some(&actor(ctx)))?;
            if self.commit(stmts).await? {
                return Ok(());
            }
        }
        Err(KnowledgeError::busy())
    }

    async fn transition(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        to: ReleaseState,
    ) -> Result<ReleaseRef, KnowledgeError> {
        for _ in 0..WRITE_ATTEMPTS {
            let (header, _) = self.header_and_active(id).await?;
            let stmts = plan_transition(id, &header, revision, to, Some(&actor(ctx)))?;
            if self.commit(stmts).await? {
                return Ok(ReleaseRef {
                    release_id: id.clone(),
                    state: to,
                    revision: revision.saturating_add(1),
                });
            }
        }
        Err(KnowledgeError::busy())
    }

    pub async fn submit(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        self.transition(ctx, id, revision, ReleaseState::InReview)
            .await
    }

    pub async fn reopen(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
    ) -> Result<ReleaseRef, KnowledgeError> {
        self.transition(ctx, id, revision, ReleaseState::Draft).await
    }

    pub async fn confirm(
        &self,
        ctx: &WriteCtx,
        id: &ReleaseId,
        revision: u64,
        selections: Vec<ConfirmSelection>,
        review_ref: String,
    ) -> Result<ConfirmOutcome, KnowledgeError> {
        let made = confirmation(ctx, review_ref);
        for _ in 0..WRITE_ATTEMPTS {
            let (loaded, _) = self.load(id).await?;
            let fields = resolve_selection(&loaded.snapshot, &selections)?;
            let stmts = plan_confirm(
                id,
                &loaded.header,
                &loaded.snapshot,
                revision,
                &fields,
                &made,
                Some(&actor(ctx)),
            )?;
            if self.commit(stmts).await? {
                return Ok(ConfirmOutcome {
                    release_id: id.clone(),
                    revision,
                    confirmed: u32::try_from(fields.len()).unwrap_or(u32::MAX),
                });
            }
        }
        Err(KnowledgeError::busy())
    }
}
```

Note on `rejected_confirmations_record_no_evidence`: the selection of a draft is resolved before the state check, so the rules selection must resolve (the fixture has rules); `plan_confirm` then reports `WrongState(Draft)` (it checks revision before state: p1 `check`).

## 6. Green + Standards Check

```bash
cargo test -p backend-admin --lib knowledge
make test-d1-knowledge-admin
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
```

Expected: host tests pass; `make test-d1-knowledge-admin` reports `25 passed; 0 failed` (3 spike + 6 reads + 16 writes); fmt and clippy clean.
