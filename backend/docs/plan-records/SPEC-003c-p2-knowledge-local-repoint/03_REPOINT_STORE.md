---
model: sonnet
effort: medium
reason: "Whole-file replacements for three modules plus exact edits; the error order and diagnosis logic are written out."
---

# Task 03: Re-point storage, review and activation onto the shared planners

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Precondition: tasks 01 and 02 are done (`src/bridge.rs` exists, `cargo test -p knowledge-local --lib bridge` passes).
  5. Never revert, stash, clean or reformat files outside `tools/knowledge-local/` and `Cargo.lock`.

## 1. Objective

`storage.rs`, `review.rs` and `activation.rs` stop writing SQL. Every write is one batch from the shared planners (`write::plan_upload`, `review::plan_transition`, `review::plan_confirm`, `publish::plan_publish`, `publish::plan_rollback`, each with `audit: Some(&actor)`) run through `Db::run_batch`; every read goes through the task 02 bridge. `Db::migrate` also applies `0001_init_auth.sql` so the batch's `audit_events` insert has a table (Battleground: [debate](../../battlegrounds/SPEC-003c-p2-knowledge-local-repoint/01_BRIDGE_AND_STORAGE/debate.md), Option A).

Public API, error variants and their order stay as they are. The CLI-only pre-checks stay local, before planning, in the same order as today:

| Operation | Local checks before planning (unchanged order) | Planner | Audit event, resulting revision |
| :--- | :--- | :--- | :--- |
| `import` | size and parse (`validate`) | `plan_upload(id, input, None, None, None, Some(&actor))`; batch failure falls back to load and compare | `knowledge.release.upload`, `1` |
| `edit` | `validate`, ID match, `check(Draft)` | `plan_upload(id, input, Some((header, evidence)), None, Some(revision), Some(&actor))` | `knowledge.release.upload`, `revision + 1` |
| `copy_draft` | `validate`, source readable | `plan_upload(target, input, None, Some((header, snapshot, evidence)), None, Some(&actor))` | `knowledge.release.upload`, `1` |
| `submit` / `reopen` | `check(Draft)` / `check(InReview)` | `plan_transition(id, header, revision, InReview / Draft, Some(&actor))` | `knowledge.release.submit` / `.reopen`, `revision + 1` |
| `confirm` | non-empty fields, provenance, `check(InReview)` | `plan_confirm(id, header, snapshot, revision, fields, confirmation, Some(&actor))` | `knowledge.release.confirm`, `revision` |
| `prepare_publication` | active pointer, `check(InReview)` | `plan_publish(id, (header, snapshot, evidence), revision, current, expected, Some(&actor))` (readiness lives here; `current` is the pointer the CLI just read and equals `expected`) | `knowledge.release.publish`, `revision` |
| `rollback` | active pointer, target readable, `check(Published)` | `plan_rollback(target, header, current, expected, Some(&actor))` | `knowledge.release.rollback`, target revision |

`actor` is `bridge::local_actor()?` (task 02). The planner builds the audit row from it, so the CLI names no event type; the events are the Shared Contract strings (`knowledge.release.upload`, `.submit`, `.reopen`, `.confirm`, `.publish`, `.rollback`) and the revisions in the last column come from the planners.

After a failed batch the CLI re-reads and reports, as today: `StaleActive` (switches only), then `StaleRevision` / `WrongState`, else `Database`.

**`StaleEvidence` stays a CLI-only check (Plan Audit fix).** p1's Battleground removed `evidence_generation` from every guard, so a confirmation that lands between `prepare_publication` and `commit` no longer fails the shared batch. The existing workflow test (`tests/d1/workflow.rs`, `ready.commit()` after `store.confirm(..)` returns `StoreError::StaleEvidence`) must keep passing without edits. `Publication::commit` therefore re-reads the active pointer and the release header before it runs the batch, in the old order (`StaleActive`, then `StaleRevision` / `WrongState`, then `StaleEvidence` when `evidence_generation` moved), and only then runs the batch. The same re-read diagnoses a failed batch. The local CLI is one operator on one state directory, so the pre-check needs no atomicity; the admin Worker has no such check because a later confirmation can only add evidence and never makes a prepared publication unsafe.

`Publication` carries its planned batch and the header it was planned from. `commit` runs the pre-check and then the batch, so a change between prepare and commit is reported as above (the existing workflow tests `ready.commit()` → `StaleRevision` and `StaleEvidence` cover this).

## 2. Action items
- [ ] Add `tools/knowledge-local/src/local_audit_tests.rs` and register it (tests first).
- [ ] Update the existing in-crate test `activation_failure_rolls_back_publication_state_and_pointer` (it builds `Publication` by hand, which no longer compiles) and extend `valid_import_rolls_back_after_second_chunk_write_fails`.
- [ ] Red.
- [ ] Replace `storage.rs`, `review.rs`, `activation.rs`; edit `d1.rs`, `lib.rs`, `Cargo.toml`.
- [ ] Green and standards check.

## 3. Harness

`tools/knowledge-local/` is untracked in git, so `git diff` cannot prove that the existing integration tests stay untouched. Snapshot them first, from `backend/`, before any edit:

```bash
mkdir -p /private/tmp/mmk-p2-tests-before
cp tools/knowledge-local/tests/d1/{import,preview,workflow,fixtures}.rs /private/tmp/mmk-p2-tests-before/
```

No other harness is new. The tests reuse `crate::d1::Scratch` (task 02) and the launch fixture from `tests/d1/fixtures.rs` through a `#[path]` module, so the fixture has one copy.

## 4. Tests

### 4.1 New file `tools/knowledge-local/src/local_audit_tests.rs`

```rust
//! Local writes append exactly one `audit_events` row each, written by the shared batch.

#[path = "../tests/d1/fixtures.rs"]
mod fixtures;

use crate::d1::Scratch;
use crate::{Active, Confirmation, ImportOutcome, Store, StoreError};
use backend_engine_a::knowledge::{publication_issues, FieldKey, ReleaseId};
use serde_json::Value;

fn id(text: &str) -> ReleaseId {
    text.parse().unwrap()
}

fn confirm_all(store: &Store, release: &ReleaseId, revision: u64) {
    let snapshot = store.load(release).unwrap().snapshot;
    let keys: Vec<FieldKey> = publication_issues(&snapshot, &[], false)
        .into_iter()
        .map(|issue| FieldKey {
            record: issue.record,
            field: issue.field,
        })
        .collect();
    let staff = Confirmation {
        actor_id: "staff".into(),
        confirmed_at_unix_ms: 1,
        review_ref: "synthetic-review".into(),
    };
    store.confirm(release, revision, &keys, &staff).unwrap();
}

fn audit_rows(store: &Store) -> Vec<(String, String, String, u64)> {
    store
        .db
        .run("SELECT actor_user_id, event_type, metadata_json FROM audit_events ORDER BY rowid;")
        .unwrap()
        .remove(0)
        .into_iter()
        .map(|row| {
            let metadata: Value =
                serde_json::from_str(row["metadata_json"].as_str().unwrap()).unwrap();
            assert_eq!(metadata.as_object().unwrap().len(), 2, "{metadata}");
            (
                row["actor_user_id"].as_str().unwrap().to_owned(),
                row["event_type"].as_str().unwrap().to_owned(),
                metadata["release_id"].as_str().unwrap().to_owned(),
                metadata["revision"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn every_local_write_appends_one_audit_row_and_rejected_writes_append_none() {
    let scratch = Scratch::new().unwrap();
    let store = Store::open(&scratch.0).unwrap();
    let a = id("a");
    let b = id("b");
    let launch_a = fixtures::launch("a").to_string().into_bytes();

    assert_eq!(store.import(&launch_a).unwrap(), ImportOutcome::Loaded);
    assert_eq!(
        store.import(&launch_a).unwrap(),
        ImportOutcome::AlreadyLoaded
    );
    assert_eq!(store.submit(&a, 1).unwrap(), 2);
    assert_eq!(store.reopen(&a, 2).unwrap(), 3);
    assert_eq!(store.edit(&a, 3, &launch_a).unwrap(), 4);
    assert_eq!(store.submit(&a, 4).unwrap(), 5);
    assert!(matches!(
        store.submit(&a, 4),
        Err(StoreError::StaleRevision { current: 5 })
    ));
    confirm_all(&store, &a, 5);
    let empty = Active {
        release_id: None,
        generation: 0,
    };
    let a_active = store
        .prepare_publication(&a, 5, &empty)
        .unwrap()
        .commit()
        .unwrap();
    store
        .copy_draft(&a, fixtures::launch("c").to_string().as_bytes())
        .unwrap();
    store
        .import(fixtures::launch("b").to_string().as_bytes())
        .unwrap();
    assert_eq!(store.submit(&b, 1).unwrap(), 2);
    confirm_all(&store, &b, 2);
    let b_active = store
        .prepare_publication(&b, 2, &a_active)
        .unwrap()
        .commit()
        .unwrap();
    assert!(matches!(
        store.rollback(&a, &a_active),
        Err(StoreError::StaleActive(value)) if value == b_active
    ));
    store.rollback(&a, &b_active).unwrap();

    let expected = [
        ("knowledge.release.upload", "a", 1),
        ("knowledge.release.submit", "a", 2),
        ("knowledge.release.reopen", "a", 3),
        ("knowledge.release.upload", "a", 4),
        ("knowledge.release.submit", "a", 5),
        ("knowledge.release.confirm", "a", 5),
        ("knowledge.release.publish", "a", 5),
        ("knowledge.release.upload", "c", 1),
        ("knowledge.release.upload", "b", 1),
        ("knowledge.release.submit", "b", 2),
        ("knowledge.release.confirm", "b", 2),
        ("knowledge.release.publish", "b", 2),
        ("knowledge.release.rollback", "a", 5),
    ]
    .map(|(event, release, revision)| {
        (
            "knowledge-local".to_owned(),
            event.to_owned(),
            release.to_owned(),
            revision,
        )
    });
    assert_eq!(audit_rows(&store), expected);
}
```

Register it at the end of `tools/knowledge-local/src/lib.rs` (full file in section 6.5).

### 4.2 `tools/knowledge-local/src/d1.rs`: extend the failed-import test

In `fn valid_import_rolls_back_after_second_chunk_write_fails`, replace:

```rust
        let rows = store.db.run("SELECT release_id FROM knowledge_releases; SELECT release_id FROM knowledge_chunks;").unwrap();
        assert!(rows.iter().all(Vec::is_empty));
```

with:

```rust
        let rows = store.db.run("SELECT release_id FROM knowledge_releases; SELECT release_id FROM knowledge_chunks; SELECT id FROM audit_events; SELECT singleton FROM knowledge_write_guard;").unwrap();
        assert_eq!(rows.len(), 4);
        assert!(rows.iter().all(Vec::is_empty));
```

### 4.3 `tools/knowledge-local/src/activation.rs`: rewrite the hand-built `Publication` test

The test `activation_failure_rolls_back_publication_state_and_pointer` constructs `Publication { store, id, active, header }`. `Publication` gains a `batch` field and the only way to plan a publish batch is through the readiness check, which a two-field synthetic release cannot pass. The same pointer switch statement and guard serve rollback, so the test now forces the failure on a rollback. Publication-state atomicity on a failed publish batch is proven by p1 (planner order) and p3 (real-D1 forced failure per write). The full replacement is in the `activation.rs` file in section 6.3 (`activation_failure_rolls_back_pointer_and_writes_no_audit`).

## 5. Red

Apply 4.1 (and the `lib.rs` registration line `#[cfg(test)] mod local_audit_tests;` only) and 4.2 first. Leave `activation.rs` as it is for the red run.

```bash
cd backend
export CARGO_TARGET_DIR=/private/tmp/mmk-p2-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
cargo test -p knowledge-local --lib -- --ignored --test-threads=1 every_local_write valid_import_rolls_back
```

Expected: both tests FAIL. `every_local_write_appends_one_audit_row_and_rejected_writes_append_none` panics in `audit_rows` with ``called `Result::unwrap()` on an `Err` value: Failed`` (no `audit_events` table: the old code applies only 0003 and writes no audit row). `valid_import_rolls_back_after_second_chunk_write_fails` fails the same way on its new `audit_events` select.

## 6. Implementation

### 6.1 `tools/knowledge-local/src/storage.rs` (replace the whole file)

```rust
use crate::bridge::{self, local_actor};
use crate::d1::{Db, DbError};
use backend_engine_a::knowledge::{parse_release_json, Diagnostic, ReleaseId, ReleaseSnapshot};
use backend_knowledge_store::write::plan_upload;
use std::path::Path;

pub use backend_knowledge_store::release::{Active, ReleaseState};

pub const MAX_INPUT_BYTES: usize = backend_knowledge_store::release::MAX_RELEASE_BYTES;

#[derive(Debug)]
pub enum StoreError {
    UnsafePath,
    MissingTool,
    Database,
    Corrupt,
    MissingRelease,
    ReleaseIdMismatch,
    InvalidKnowledge(Vec<Diagnostic>),
    StaleRevision { current: u64 },
    WrongState(ReleaseState),
    InvalidConfirmation,
    UnconfirmableField,
    NotReady(Vec<Diagnostic>),
    StaleEvidence,
    StaleActive(Active),
}

impl From<DbError> for StoreError {
    fn from(error: DbError) -> Self {
        match error {
            DbError::UnsafePath => Self::UnsafePath,
            DbError::MissingTool => Self::MissingTool,
            DbError::Failed => Self::Database,
        }
    }
}

pub struct StoredRelease {
    pub state: ReleaseState,
    pub revision: u64,
    pub evidence_generation: u64,
    pub snapshot: ReleaseSnapshot,
}

pub struct Store {
    pub(crate) db: Db,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportOutcome {
    Loaded,
    AlreadyLoaded,
    Conflict,
}

impl Store {
    pub fn open(state: &Path) -> Result<Self, StoreError> {
        Ok(Self {
            db: Db::open(state)?,
        })
    }

    pub fn initialize(&self) -> Result<(), StoreError> {
        self.db.migrate()?;
        Ok(())
    }

    pub fn import(&self, input: &[u8]) -> Result<ImportOutcome, StoreError> {
        let snapshot = validate(input)?;
        self.initialize()?;
        let actor = local_actor()?;
        let batch = plan_upload(snapshot.id(), input, None, None, None, Some(&actor))?;
        if self.db.run_batch(&batch).is_ok() {
            return Ok(ImportOutcome::Loaded);
        }
        match self.load(snapshot.id()) {
            Ok(existing) if existing.snapshot.canonical_json() == snapshot.canonical_json() => {
                Ok(ImportOutcome::AlreadyLoaded)
            }
            Ok(_) => Ok(ImportOutcome::Conflict),
            Err(StoreError::MissingRelease) => Err(StoreError::Database),
            Err(error) => Err(error),
        }
    }

    pub fn load(&self, id: &ReleaseId) -> Result<StoredRelease, StoreError> {
        let (header, snapshot) = bridge::read_release(&self.db, id)?;
        Ok(StoredRelease {
            state: header.state,
            revision: header.revision,
            evidence_generation: header.evidence_generation,
            snapshot,
        })
    }
}

pub(crate) fn validate(input: &[u8]) -> Result<ReleaseSnapshot, StoreError> {
    use backend_engine_a::knowledge::DiagnosticCode;
    if input.len() > MAX_INPUT_BYTES {
        return Err(StoreError::InvalidKnowledge(vec![Diagnostic {
            code: DiagnosticCode::InvalidValue,
            record: "$".into(),
            field: "input_size".into(),
        }]));
    }
    parse_release_json(input).map_err(StoreError::InvalidKnowledge)
}
```

### 6.2 `tools/knowledge-local/src/review.rs` (replace the whole file)

```rust
use crate::bridge::{self, local_actor};
use crate::storage::validate;
use crate::{ReleaseState, Store, StoreError};
use backend_engine_a::knowledge::{Evidence, FieldKey, ReleaseId, ReleaseSnapshot};
use backend_knowledge_store::release::Header;
use backend_knowledge_store::stmt::Stmt;
use backend_knowledge_store::review::{plan_confirm, plan_transition};
use backend_knowledge_store::write::plan_upload;

pub use backend_knowledge_store::review::Confirmation;

const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

pub(crate) struct ReviewData {
    pub header: Header,
    pub snapshot: ReleaseSnapshot,
    pub evidence: Vec<Evidence>,
}

impl Store {
    pub fn submit(&self, id: &ReleaseId, revision: u64) -> Result<u64, StoreError> {
        self.transition(id, revision, ReleaseState::Draft, ReleaseState::InReview)
    }

    pub fn reopen(&self, id: &ReleaseId, revision: u64) -> Result<u64, StoreError> {
        self.transition(id, revision, ReleaseState::InReview, ReleaseState::Draft)
    }

    fn transition(
        &self,
        id: &ReleaseId,
        revision: u64,
        from: ReleaseState,
        to: ReleaseState,
    ) -> Result<u64, StoreError> {
        let staged = self.header(id)?;
        check(&staged, revision, from)?;
        let actor = local_actor()?;
        let batch = plan_transition(id, &staged, revision, to, Some(&actor))?;
        self.apply_release(id, &staged, &batch)?;
        Ok(revision + 1)
    }

    pub fn edit(&self, id: &ReleaseId, revision: u64, input: &[u8]) -> Result<u64, StoreError> {
        let new_snapshot = validate(input)?;
        if new_snapshot.id() != id {
            return Err(StoreError::ReleaseIdMismatch);
        }
        let staged = self.review_data(id)?;
        check(&staged.header, revision, ReleaseState::Draft)?;
        let actor = local_actor()?;
        let batch = plan_upload(
            id,
            input,
            Some((&staged.header, &staged.evidence)),
            None,
            Some(revision),
            Some(&actor),
        )?;
        self.apply_release(id, &staged.header, &batch)?;
        Ok(revision + 1)
    }

    pub fn confirm(
        &self,
        id: &ReleaseId,
        revision: u64,
        fields: &[FieldKey],
        confirmation: &Confirmation,
    ) -> Result<(), StoreError> {
        if fields.is_empty() || !valid_provenance(confirmation) {
            return Err(StoreError::InvalidConfirmation);
        }
        let (header, snapshot) = bridge::read_release(&self.db, id)?;
        check(&header, revision, ReleaseState::InReview)?;
        let actor = local_actor()?;
        let batch = plan_confirm(
            id,
            &header,
            &snapshot,
            revision,
            fields,
            confirmation,
            Some(&actor),
        )?;
        self.apply_release(id, &header, &batch)
    }

    pub fn copy_draft(&self, source: &ReleaseId, input: &[u8]) -> Result<(), StoreError> {
        let target = validate(input)?;
        let staged = self.review_data(source)?;
        let actor = local_actor()?;
        let batch = plan_upload(
            target.id(),
            input,
            None,
            Some((&staged.header, &staged.snapshot, &staged.evidence)),
            None,
            Some(&actor),
        )?;
        self.db.run_batch(&batch)?;
        Ok(())
    }

    pub fn evidence(&self, id: &ReleaseId) -> Result<Vec<Evidence>, StoreError> {
        Ok(self.review_data(id)?.evidence)
    }

    pub(crate) fn header(&self, id: &ReleaseId) -> Result<Header, StoreError> {
        bridge::read_header(&self.db, id)
    }

    pub(crate) fn review_data(&self, id: &ReleaseId) -> Result<ReviewData, StoreError> {
        let (header, snapshot, evidence) = bridge::read_review(&self.db, id)?;
        Ok(ReviewData {
            header,
            snapshot,
            evidence,
        })
    }

    /// Runs one guarded batch planned against `header`. A failed batch commits nothing; the
    /// current header then says which precondition moved. The shared guards do not compare the
    /// evidence generation, so only a publication reports `StaleEvidence` (see `activation.rs`).
    fn apply_release(
        &self,
        id: &ReleaseId,
        header: &Header,
        batch: &[Stmt],
    ) -> Result<(), StoreError> {
        if self.db.run_batch(batch).is_err() {
            let current = self.header(id)?;
            check(&current, header.revision, header.state)?;
            return Err(StoreError::Database);
        }
        Ok(())
    }
}

pub(crate) fn check(header: &Header, revision: u64, state: ReleaseState) -> Result<(), StoreError> {
    if header.revision != revision {
        return Err(StoreError::StaleRevision {
            current: header.revision,
        });
    }
    if header.state != state {
        return Err(StoreError::WrongState(header.state));
    }
    Ok(())
}

/// The local API takes the actor and time from its caller, so it checks them here. The admin
/// Worker takes both from the verified token and its clock.
fn valid_provenance(staff: &Confirmation) -> bool {
    [staff.actor_id.as_str(), staff.review_ref.as_str()]
        .into_iter()
        .all(|value| {
            !value.trim().is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
        })
        && (1..=MAX_SAFE_INTEGER).contains(&staff.confirmed_at_unix_ms)
}
```

### 6.3 `tools/knowledge-local/src/activation.rs` (replace the whole file)

```rust
use crate::bridge::{self, local_actor};
use crate::review::check;
use crate::{Active, ReleaseState, Store, StoreError, StoredRelease};
use backend_engine_a::knowledge::ReleaseId;
use backend_knowledge_store::release::Header;
use backend_knowledge_store::stmt::Stmt;
use backend_knowledge_store::publish::{plan_publish, plan_rollback, switched_active};

/// A publish batch planned after the readiness check. `commit` re-reads the pointer and the
/// release (`StaleActive`, `StaleRevision`, `WrongState`, `StaleEvidence`) and then runs it; the
/// batch's own guard still rejects a change that lands in between (state, revision, digest, pointer).
pub struct Publication<'db> {
    store: &'db Store,
    id: ReleaseId,
    active: Active,
    header: Header,
    batch: Vec<Stmt>,
}

impl Store {
    pub fn active(&self) -> Result<Active, StoreError> {
        bridge::read_active(&self.db)
    }

    pub fn load_published(&self, id: &ReleaseId) -> Result<StoredRelease, StoreError> {
        let stored = self.load(id)?;
        if stored.state != ReleaseState::Published {
            return Err(StoreError::WrongState(stored.state));
        }
        Ok(stored)
    }

    pub fn load_active(&self) -> Result<(Active, Option<StoredRelease>), StoreError> {
        let active = self.active()?;
        let release = active
            .release_id
            .as_ref()
            .map(|id| self.load_published(id))
            .transpose()?;
        Ok((active, release))
    }

    pub fn prepare_publication(
        &self,
        id: &ReleaseId,
        revision: u64,
        expected: &Active,
    ) -> Result<Publication<'_>, StoreError> {
        let current = self.check_active(expected)?;
        let staged = self.review_data(id)?;
        check(&staged.header, revision, ReleaseState::InReview)?;
        let actor = local_actor()?;
        let batch = plan_publish(
            id,
            (&staged.header, &staged.snapshot, &staged.evidence),
            revision,
            &current,
            expected,
            Some(&actor),
        )?;
        Ok(Publication {
            store: self,
            id: id.clone(),
            active: expected.clone(),
            header: staged.header,
            batch,
        })
    }

    pub fn rollback(&self, target: &ReleaseId, expected: &Active) -> Result<Active, StoreError> {
        let current = self.check_active(expected)?;
        let (header, _) = bridge::read_release(&self.db, target)?;
        check(&header, header.revision, ReleaseState::Published)?;
        let actor = local_actor()?;
        let batch = plan_rollback(target, &header, &current, expected, Some(&actor))?;
        self.switch(target, &header, expected, &batch)
    }

    /// Returns the current pointer when it equals `expected`, else `StaleActive` with the current one.
    fn check_active(&self, expected: &Active) -> Result<Active, StoreError> {
        let current = self.active()?;
        if &current != expected {
            return Err(StoreError::StaleActive(current));
        }
        Ok(current)
    }

    /// Names what moved since `header` and `expected` were read, in the CLI's fixed order. The
    /// shared guards compare state, revision, digest and pointer but not the evidence generation,
    /// so `StaleEvidence` exists only here (a confirmation between prepare and commit).
    fn ensure_current(
        &self,
        id: &ReleaseId,
        header: &Header,
        expected: &Active,
    ) -> Result<(), StoreError> {
        self.check_active(expected)?;
        let current = self.header(id)?;
        check(&current, header.revision, header.state)?;
        if current.evidence_generation != header.evidence_generation {
            return Err(StoreError::StaleEvidence);
        }
        Ok(())
    }

    fn switch(
        &self,
        id: &ReleaseId,
        header: &Header,
        expected: &Active,
        batch: &[Stmt],
    ) -> Result<Active, StoreError> {
        if self.db.run_batch(batch).is_err() {
            self.ensure_current(id, header, expected)?;
            return Err(StoreError::Database);
        }
        Ok(switched_active(id, expected))
    }
}

impl Publication<'_> {
    pub fn commit(self) -> Result<Active, StoreError> {
        self.store
            .ensure_current(&self.id, &self.header, &self.active)?;
        self.store
            .switch(&self.id, &self.header, &self.active, &self.batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, DirBuilder};
    use std::os::unix::fs::DirBuilderExt;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn activation_failure_rolls_back_pointer_and_writes_no_audit() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "knowledge-activation-{}-{stamp}",
            std::process::id()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Cleanup(path);
        let store = Store::open(&scratch.0).unwrap();
        store
            .import(br#"{"schema_version":1,"release_id":"a"}"#)
            .unwrap();
        store
            .import(br#"{"schema_version":1,"release_id":"b"}"#)
            .unwrap();
        // Fixture publication metadata isolates the failed pointer switch from readiness.
        store.db.run("UPDATE knowledge_releases SET state = 'published'; INSERT INTO knowledge_active VALUES (1, 'a', 1); DELETE FROM audit_events; CREATE TRIGGER fail_switch_update BEFORE UPDATE ON knowledge_active BEGIN SELECT RAISE(ABORT, 'synthetic'); END; CREATE TRIGGER fail_switch_insert BEFORE INSERT ON knowledge_active BEGIN SELECT RAISE(ABORT, 'synthetic'); END;").unwrap();
        let active = store.active().unwrap();
        let target: ReleaseId = "b".parse().unwrap();
        assert!(matches!(
            store.rollback(&target, &active),
            Err(StoreError::Database)
        ));
        assert_eq!(store.active().unwrap(), active);
        assert_eq!(store.load(&target).unwrap().state, ReleaseState::Published);
        let rows = store
            .db
            .run("SELECT id FROM audit_events; SELECT singleton FROM knowledge_write_guard;")
            .unwrap();
        assert!(rows.iter().all(Vec::is_empty));
    }

    #[test]
    #[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
    fn release_metadata_survives_live_rename_delete_and_rollback() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("knowledge-snapshot-{}-{stamp}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        struct Cleanup(std::path::PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let scratch = Cleanup(path);
        let store = Store::open(&scratch.0).unwrap();
        store
            .db
            .run(include_str!("../../../migrations/0002_master_data.sql"))
            .unwrap();
        store.db.run("INSERT INTO cards VALUES ('fixture','Old card','K',NULL,1); INSERT INTO love_statuses VALUES ('fixture','Daily','Old status',1,1);").unwrap();
        store.import(br#"{"schema_version":1,"release_id":"a","cards":[{"card_key":"fixture","display_name":"Old card"}],"statuses":[{"status_key":"fixture","label":"Old status"}]}"#).unwrap();
        store.db.run("UPDATE cards SET name='New card' WHERE id='fixture'; UPDATE love_statuses SET reading_label='New status' WHERE key='fixture';").unwrap();
        store.import(br#"{"schema_version":1,"release_id":"b","cards":[{"card_key":"fixture","display_name":"New card"}],"statuses":[{"status_key":"fixture","label":"New status"}]}"#).unwrap();
        // Fixture publication metadata lets this test isolate the physical FK and rollback behavior.
        // The workflow integration tests exercise the real readiness check.
        store.db.run("UPDATE knowledge_releases SET state = 'published'; INSERT INTO knowledge_active VALUES (1,'b',1); DELETE FROM cards WHERE id='fixture'; DELETE FROM love_statuses WHERE key='fixture';").unwrap();
        let active = store.active().unwrap();
        let a: ReleaseId = "a".parse().unwrap();
        let b: ReleaseId = "b".parse().unwrap();
        let card = "fixture".parse().unwrap();
        let status = "fixture".parse().unwrap();
        let newer = store.load_published(&b).unwrap().snapshot;
        assert_eq!(newer.card_name(&card), Some("New card"));
        assert_eq!(newer.status_label(&status), Some("New status"));
        store.rollback(&a, &active).unwrap();
        let older = store.load_active().unwrap().1.unwrap().snapshot;
        assert_eq!(older.id(), &a);
        assert_eq!(older.card_name(&card), Some("Old card"));
        assert_eq!(older.status_label(&status), Some("Old status"));

        let previous = store.active().unwrap();
        assert_eq!(previous.release_id.as_ref(), Some(&a));
        store
            .db
            .run("UPDATE knowledge_chunks SET payload = zeroblob(length(payload)) WHERE release_id = 'b' AND part = 0;")
            .unwrap();
        assert!(matches!(store.load_published(&b), Err(StoreError::Corrupt)));
        assert!(matches!(
            store.rollback(&b, &previous),
            Err(StoreError::Corrupt)
        ));
        let (after, readable) = store.load_active().unwrap();
        assert_eq!(after, previous);
        let readable = readable.unwrap().snapshot;
        assert_eq!(readable.id(), &a);
        assert_eq!(readable.card_name(&card), Some("Old card"));
    }
}
```

The second test is unchanged from the current file.

### 6.4 `tools/knowledge-local/src/d1.rs`

1. Replace:

```rust
const MIGRATION: &str = include_str!("../../../migrations/0003_reading_knowledge.sql");
```

with:

```rust
// 0001 provides `audit_events`, which every shared write batch appends to. All of its
// statements are `IF NOT EXISTS`, so repeated migration is a no-op.
const AUTH_MIGRATION: &str = include_str!("../../../migrations/0001_init_auth.sql");
const KNOWLEDGE_MIGRATION: &str = include_str!("../../../migrations/0003_reading_knowledge.sql");
```

2. Replace:

```rust
    pub(crate) fn migrate(&self) -> Result<(), DbError> {
        self.run(MIGRATION).map(|_| ())
    }
```

with:

```rust
    pub(crate) fn migrate(&self) -> Result<(), DbError> {
        self.run(&format!("{AUTH_MIGRATION}\n{KNOWLEDGE_MIGRATION}"))
            .map(|_| ())
    }
```

3. Delete the two `#[allow(dead_code)] // Task 03 of SPEC-003c-p2 removes this attribute.` lines that task 02 added (above `script` and above `run_batch`).

4. Delete the four literal helpers, now unused: the whole functions `pub(crate) fn hex`, `pub(crate) fn unhex`, `pub(crate) fn blob` and `pub(crate) fn text`. Delete the import `use std::fmt::Write as _;` (only `hex` used it). Keep `use std::io::{ErrorKind, Write as _};`.

5. In `mod tests`, delete the whole test `fn sql_values_are_data() { ... }` together with its `#[test]` attribute. Literal rendering is now tested in `knowledge-store` (p1 task 1).

### 6.5 `tools/knowledge-local/src/lib.rs` (replace the whole file)

```rust
mod activation;
mod bridge;
mod d1;
#[cfg(test)]
mod local_audit_tests;
mod review;
mod storage;

pub use activation::Publication;
pub use review::Confirmation;
pub use storage::{
    Active, ImportOutcome, ReleaseState, Store, StoreError, StoredRelease, MAX_INPUT_BYTES,
};
```

### 6.6 `tools/knowledge-local/Cargo.toml`

Delete the line `sha2 = "0.10"` (no module hashes any more; digests are computed by `backend-knowledge-store`). Then refresh the lock entry from `backend/`:

```bash
cp Cargo.lock /private/tmp/mmk-p2-lock-before
CARGO_TARGET_DIR=/private/tmp/mmk-p2-target cargo metadata --format-version 1 >/dev/null
diff /private/tmp/mmk-p2-lock-before Cargo.lock
```

Expected: the diff removes exactly one line, `"sha2",`, inside the `name = "knowledge-local"` block (task 02 already added `"backend-knowledge-store",`). No other package changes.

### 6.7 `tools/knowledge-local/src/bridge.rs`

No change. `Db::run_batch` and `script` are now used by non-test code, so the `#[allow(dead_code)]` removals above leave no warning.

## 7. Green + standards check

```bash
cd backend
export CARGO_TARGET_DIR=/private/tmp/mmk-p2-target CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0
cargo test -p knowledge-local
cargo test -p knowledge-local --lib -- --ignored --test-threads=1
make test-d1-knowledge
cargo fmt --all --check
cargo clippy -p knowledge-local --all-targets --locked -- -D warnings
for f in import preview workflow fixtures; do diff /private/tmp/mmk-p2-tests-before/$f.rs tools/knowledge-local/tests/d1/$f.rs; done
```

Expected:
- `cargo test -p knowledge-local`: all non-ignored tests pass (bridge unit tests, `state_inside_checkout_or_public_directory_is_rejected`).
- The ignored lib tests pass: `every_local_write_appends_one_audit_row_and_rejected_writes_append_none`, `activation_failure_rolls_back_pointer_and_writes_no_audit`, `release_metadata_survives_live_rename_delete_and_rollback`, `upgrade_preserves_populated_0002_and_batch_failure_rolls_back`, `valid_import_rolls_back_after_second_chunk_write_fails`, and the two bridge D1 tests.
- `make test-d1-knowledge`: every test in `tests/d1` (`import`, `preview`, `workflow`, and task 01's `cli`) passes with no edit to the four pre-existing files. The last command prints nothing.
- fmt and clippy clean. If `cargo fmt --all --check` reports a diff only in `tools/knowledge-local/`, run `cargo fmt -p knowledge-local` (twice if needed) and re-check.

If a `tests/d1` test fails, do not edit the test. Compare the failing variant with the table in section 1 and with p1's Interface Ledger (`docs/plan-records/SPEC-003c-p1-release-store-core/00_OVERVIEW.md`, batch semantics and answers to p2); a planner that orders its checks differently is a p1 issue to report, not a CLI change.
