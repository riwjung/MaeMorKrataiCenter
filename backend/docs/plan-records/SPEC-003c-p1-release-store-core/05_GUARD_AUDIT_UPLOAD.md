---
model: sonnet
effort: medium
reason: "Complete file contents for three modules and their test; design fixed by the battleground."
---

# Task 05: Write guard, audit rows and upload planning

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Work in `backend/`. Run every command from `backend/` after `export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"`.
  5. The working tree holds uncommitted work of other plans. Never revert, stash, clean or reformat files this task does not list. Do not commit.

## 1. Action Items
- [ ] Create `knowledge-store/tests/upload.rs`
- [ ] Run red, then write `knowledge-store/src/{audit,guard,write}.rs` and replace `knowledge-store/src/lib.rs`
- [ ] Run green and the standards check

Design (battleground [05_GUARD_AUDIT_UPLOAD](../../battlegrounds/SPEC-003c-p1-release-store-core/05_GUARD_AUDIT_UPLOAD/debate.md)):

- **Batch order.** Guard statement first, the changes, `DELETE FROM knowledge_write_guard`, then the audit insert last when an `AuditActor` is given. The guard inserts the `knowledge_write_guard` singleton with `passed` set to its predicate; a false predicate fails the `knowledge_guard_passed` CHECK and the whole batch rolls back, so a rejected write leaves no audit row.
- **Guard predicates.** State, revision (`CAST(?3 AS INTEGER)`) and payload digest as `hex(payload_digest) = ?4` upper-case text. No `evidence_generation`: evidence changes only by confirming an `in_review` release, and every state change increments the revision.
- **Evidence.** One `INSERT ... SELECT ... FROM json_each(?3) WHERE true ON CONFLICT ... DO UPDATE` per at most 1,000 rows. `?2` is all 32-byte digests concatenated in array order, cut with `substr`. Replace deletes all evidence of the release and reinserts the rows whose value is unchanged, with their original actor, time and review reference.
- **Upload rules** (in this order): body size, the SPEC-003a validator and the release ID before anything else; then for an existing target: a source or a missing revision is `StaleRevision { current }`, then `check(header, expected, Draft)` (revision first, then state); for a new target: a revision is `MissingRelease`. The caller returns `MissingSource` when the named source has no row.
- **Results the caller derives.** Created: revision 1 (HTTP 201). Replaced: `expected + 1` (HTTP 200). The audit row carries the same revision.
- **Audit.** `AuditActor { id, actor_user_id, created_at }` comes from the caller (`WriteCtx`: generated audit ID, verified user, `now_secs`). Metadata is `{"release_id":"<id>","revision":<n or null>}`, never content. `knowledge-local` passes `None` because its local database has no `audit_events` table.

Failure handling for callers: after a failed batch, re-read the same rows and run the same planner again. A rule error it now returns is the answer; if it plans a batch again, the failure was not a rule failure.

## 2. Harness

None beyond `knowledge-store/tests/support/mod.rs` from Task 04.

## 3. Tests

### File: `knowledge-store/tests/upload.rs` 

```rust
mod support;

use backend_engine_a::knowledge::{parse_release_json, DiagnosticCode, Evidence};
use backend_knowledge_store::audit::{AUDIT_SQL, EVENT_UPLOAD};
use backend_knowledge_store::guard::{
    GUARD_ABSENT_SQL, GUARD_CLEAR_SQL, GUARD_RELEASE_SQL, GUARD_SOURCE_SQL,
};
use backend_knowledge_store::write::{
    evidence_inserts, CHUNKS_DELETE_SQL, CHUNK_INSERT_SQL, EVIDENCE_DELETE_SQL,
    EVIDENCE_INSERT_SQL, EVIDENCE_ROWS_PER_STMT, RELEASE_INSERT_SQL, RELEASE_REPLACE_SQL,
};
use backend_knowledge_store::{
    plan_upload, validate_upload, AuditActor, Param, ReleaseState, Stmt, StoreError,
    MAX_RELEASE_BYTES,
};
use serde_json::Value;
use support::*;

fn actor() -> AuditActor {
    AuditActor {
        id: "audit-1".into(),
        actor_user_id: "staff-1".into(),
        created_at: 1_700_000_000,
    }
}

fn text(param: &Param) -> &str {
    match param {
        Param::Text(value) => value,
        other => panic!("expected text, got {other:?}"),
    }
}

/// The JSON items of every evidence insert in the batch.
fn evidence_items(stmts: &[Stmt]) -> Vec<Value> {
    stmts
        .iter()
        .filter(|stmt| stmt.sql == EVIDENCE_INSERT_SQL)
        .flat_map(|stmt| {
            let Param::Blob(digests) = &stmt.params[1] else {
                panic!("digest blob")
            };
            let items: Vec<Value> = serde_json::from_str(text(&stmt.params[2])).unwrap();
            assert_eq!(digests.len(), 32 * items.len());
            items
        })
        .collect()
}

fn audit_metadata(stmts: &[Stmt]) -> Value {
    let audit = stmts.last().unwrap();
    assert_eq!(audit.sql, AUDIT_SQL);
    assert_eq!(text(&audit.params[2]), EVENT_UPLOAD);
    serde_json::from_str(text(&audit.params[4])).unwrap()
}

#[test]
fn a_new_release_is_one_guarded_batch_at_revision_one() {
    let body = release("r1", "C01", 7);
    let stmts = plan_upload(&id("r1"), &body, None, None, None, Some(&actor())).unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [
            GUARD_ABSENT_SQL,
            RELEASE_INSERT_SQL,
            CHUNK_INSERT_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(stmts[0].params, [Param::Text("r1".into())]);
    assert_eq!(
        stmts[1].params,
        [
            Param::Text("r1".into()),
            Param::Int(0),
            Param::Int(i64::try_from(body.len()).unwrap()),
            Param::Blob(digest(&body).to_vec()),
        ]
    );
    let metadata = audit_metadata(&stmts);
    assert_eq!(
        metadata,
        serde_json::json!({"release_id":"r1","revision":1})
    );
    let audit = stmts.last().unwrap();
    assert_eq!(text(&audit.params[0]), "audit-1");
    assert_eq!(text(&audit.params[1]), "staff-1");
    assert_eq!(text(&audit.params[3]), "r1");
    assert_eq!(audit.params[5], Param::Int(1_700_000_000));
}

#[test]
fn a_one_and_a_half_megabyte_release_is_stored_in_ordered_parts() {
    let body = padded_release("big", 1_500_000);
    let stmts = plan_upload(&id("big"), &body, None, None, None, Some(&actor())).unwrap();
    assert_bound(&stmts);
    let chunks: Vec<&Stmt> = stmts
        .iter()
        .filter(|stmt| stmt.sql == CHUNK_INSERT_SQL)
        .collect();
    assert_eq!(chunks.len(), 46);
    let mut joined = Vec::new();
    for (part, stmt) in chunks.iter().enumerate() {
        assert_eq!(stmt.params[1], Param::Int(i64::try_from(part).unwrap()));
        let Param::Blob(payload) = &stmt.params[2] else {
            panic!("payload blob")
        };
        joined.extend_from_slice(payload);
    }
    assert_eq!(joined, body);
}

#[test]
fn an_invalid_release_names_the_record_and_field_and_plans_nothing() {
    let body = release("r1", "C01", 11);
    let Err(StoreError::InvalidKnowledge(diagnostics)) =
        plan_upload(&id("r1"), &body, None, None, None, Some(&actor()))
    else {
        panic!("expected invalid knowledge")
    };
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].code, DiagnosticCode::InvalidValue);
    assert_eq!(diagnostics[0].record, "input/base_rows/0/score");
    assert_eq!(diagnostics[0].field, "score");
}

#[test]
fn a_release_id_that_differs_from_the_target_is_rejected() {
    let body = release("other", "C01", 7);
    assert_eq!(
        plan_upload(&id("r1"), &body, None, None, None, Some(&actor())),
        Err(StoreError::ReleaseIdMismatch)
    );
}

#[test]
fn a_body_over_the_storage_limit_is_invalid_before_parsing() {
    let body = vec![b' '; MAX_RELEASE_BYTES + 1];
    let Err(StoreError::InvalidKnowledge(diagnostics)) = validate_upload(&id("r1"), &body) else {
        panic!("expected invalid knowledge")
    };
    assert_eq!(diagnostics[0].field, "input_size");
}

#[test]
fn replacing_a_draft_keeps_evidence_of_unchanged_fields_and_drops_changed_ones() {
    let old_body = release("r1", "C01", 7);
    let old = parse_release_json(&old_body).unwrap();
    let kept = evidence_for(&old, "rules", "bounds", "staff-a");
    let dropped = evidence_for(&old, "cards/c01", "display_name", "staff-b");
    let header = header(&old_body, ReleaseState::Draft, 3, 2);
    let evidence = [kept.clone(), dropped];
    let new_body = release("r1", "C01 revised", 7);

    let stmts = plan_upload(
        &id("r1"),
        &new_body,
        Some((&header, &evidence)),
        None,
        Some(3),
        Some(&actor()),
    )
    .unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [
            GUARD_RELEASE_SQL,
            CHUNKS_DELETE_SQL,
            CHUNK_INSERT_SQL,
            EVIDENCE_DELETE_SQL,
            EVIDENCE_INSERT_SQL,
            RELEASE_REPLACE_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(
        stmts[0].params,
        [
            Param::Text("r1".into()),
            Param::Text("draft".into()),
            Param::Int(3),
            Param::Text(upper_hex(&digest(&old_body))),
        ]
    );
    let items = evidence_items(&stmts);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["record"], "rules");
    assert_eq!(items[0]["field"], "bounds");
    assert_eq!(items[0]["actor_id"], "staff-a");
    assert_eq!(items[0]["review_ref"], "ref-staff-a");
    assert_eq!(items[0]["confirmed_at_unix_ms"], 1_700_000_000_000_i64);
    let Param::Blob(digests) = &stmts[4].params[1] else {
        panic!("digest blob")
    };
    assert_eq!(digests.as_slice(), kept.value_digest.as_slice());
    assert_eq!(
        stmts[5].params,
        [
            Param::Text("r1".into()),
            Param::Int(i64::try_from(new_body.len()).unwrap()),
            Param::Blob(digest(&new_body).to_vec()),
        ]
    );
    assert_eq!(
        audit_metadata(&stmts),
        serde_json::json!({"release_id":"r1","revision":4})
    );
}

#[test]
fn replacing_with_a_stale_or_missing_revision_reports_the_current_one() {
    let body = release("r1", "C01", 7);
    let header = header(&body, ReleaseState::Draft, 4, 0);
    for expected in [Some(3), Some(5), None] {
        assert_eq!(
            plan_upload(&id("r1"), &body, Some((&header, &[])), None, expected, None),
            Err(StoreError::StaleRevision { current: 4 })
        );
    }
}

#[test]
fn an_upload_to_a_release_in_review_or_published_is_rejected() {
    let body = release("r1", "C01", 7);
    for state in [ReleaseState::InReview, ReleaseState::Published] {
        let header = header(&body, state, 2, 0);
        assert_eq!(
            plan_upload(&id("r1"), &body, Some((&header, &[])), None, Some(2), None),
            Err(StoreError::WrongState(state))
        );
    }
}

#[test]
fn a_revision_for_a_release_that_does_not_exist_is_not_found() {
    let body = release("r1", "C01", 7);
    assert_eq!(
        plan_upload(&id("r1"), &body, None, None, Some(1), None),
        Err(StoreError::MissingRelease)
    );
}

#[test]
fn a_source_with_an_existing_target_is_a_conflict() {
    let body = release("r1", "C01", 7);
    let source_body = release("s1", "C01", 7);
    let source = parse_release_json(&source_body).unwrap();
    let source_header = header(&source_body, ReleaseState::Published, 2, 1);
    let target_header = header(&body, ReleaseState::Draft, 2, 0);
    assert_eq!(
        plan_upload(
            &id("r1"),
            &body,
            Some((&target_header, &[])),
            Some((&source_header, &source, &[])),
            Some(2),
            None
        ),
        Err(StoreError::StaleRevision { current: 2 })
    );
}

#[test]
fn a_new_draft_from_a_source_carries_evidence_of_identical_fields_only() {
    let source_body = release("s1", "C01", 7);
    let source = parse_release_json(&source_body).unwrap();
    let source_header = header(&source_body, ReleaseState::Published, 5, 3);
    let same = evidence_for(&source, "base_rows/c01/work", "score", "staff-a");
    let changed = evidence_for(&source, "cards/c01", "display_name", "staff-b");
    let mut stale = evidence_for(&source, "rules", "bounds", "staff-c");
    stale.value_digest = [9; 32];
    let evidence: Vec<Evidence> = vec![same.clone(), changed, stale];
    let body = release("t1", "Renamed", 7);

    let stmts = plan_upload(
        &id("t1"),
        &body,
        None,
        Some((&source_header, &source, &evidence)),
        None,
        Some(&actor()),
    )
    .unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [
            GUARD_SOURCE_SQL,
            RELEASE_INSERT_SQL,
            CHUNK_INSERT_SQL,
            EVIDENCE_INSERT_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(
        stmts[0].params,
        [
            Param::Text("s1".into()),
            Param::Text("published".into()),
            Param::Int(5),
            Param::Text(upper_hex(&digest(&source_body))),
            Param::Text("t1".into()),
        ]
    );
    assert_eq!(stmts[1].params[1], Param::Int(1));
    let items = evidence_items(&stmts);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["record"], "base_rows/c01/work");
    assert_eq!(items[0]["field"], "score");
    assert_eq!(items[0]["actor_id"], "staff-a");
    assert_eq!(items[0]["review_ref"], "ref-staff-a");
    assert_eq!(items[0]["confirmed_at_unix_ms"], same.confirmed_at_unix_ms);
}

#[test]
fn a_source_without_matching_evidence_creates_a_draft_without_evidence() {
    let source_body = release("s1", "Other", 3);
    let source = parse_release_json(&source_body).unwrap();
    let source_header = header(&source_body, ReleaseState::Draft, 1, 0);
    let evidence = [evidence_for(
        &source,
        "cards/c01",
        "display_name",
        "staff-a",
    )];
    let stmts = plan_upload(
        &id("t1"),
        &release("t1", "C01", 7),
        None,
        Some((&source_header, &source, &evidence)),
        None,
        None,
    )
    .unwrap();
    assert!(evidence_items(&stmts).is_empty());
    assert_eq!(stmts[1].params[1], Param::Int(0));
    assert_eq!(stmts.last().unwrap().sql, GUARD_CLEAR_SQL);
}

#[test]
fn evidence_is_split_into_bounded_statements() {
    let snapshot = parse_release_json(&release("r1", "C01", 7)).unwrap();
    let one = evidence_for(&snapshot, "rules", "bounds", "staff-a");
    let items = vec![one; EVIDENCE_ROWS_PER_STMT * 2 + 500];
    let stmts = evidence_inserts(&id("r1"), &items);
    assert_eq!(stmts.len(), 3);
    assert_bound(&stmts);
    assert_eq!(evidence_items(&stmts).len(), items.len());
    assert!(evidence_inserts(&id("r1"), &[]).is_empty());
}

#[test]
fn text_values_render_as_data_in_literal_sql() {
    let snapshot = parse_release_json(&release("r1", "C01", 7)).unwrap();
    let mut item = evidence_for(&snapshot, "rules", "bounds", "staff-a");
    item.review_ref = "x'); DROP TABLE knowledge_releases; --".into();
    let stmt = &evidence_inserts(&id("r1"), &[item])[0];
    let literal = stmt.to_literal_sql();
    assert!(!literal.contains("DROP TABLE"));
}
```

## 4. Red

```bash
cargo test -p backend-knowledge-store --test upload
```
Expected: FAIL to compile with `error[E0432]: unresolved import` for `backend_knowledge_store::audit`, `backend_knowledge_store::guard`, `backend_knowledge_store::write`, `plan_upload`, `validate_upload` and `AuditActor`.

## 5. Implementation

### File: `knowledge-store/src/audit.rs` 

```rust
//! Audit rows for release writes (`audit_events`, migration 0001). Metadata holds the release ID
//! and the revision only, never release content. `EVENT_TRACE_READ` names the owner trace-read
//! event; the admin Worker (SPEC-003c p5) writes that row itself, guarded by the reading's
//! existence, so this crate has no unguarded builder for it.

use crate::stmt::{Param, Stmt};
use backend_engine_a::knowledge::ReleaseId;
use serde::Serialize;

pub const EVENT_UPLOAD: &str = "knowledge.release.upload";
pub const EVENT_DELETE: &str = "knowledge.release.delete";
pub const EVENT_SUBMIT: &str = "knowledge.release.submit";
pub const EVENT_REOPEN: &str = "knowledge.release.reopen";
pub const EVENT_CONFIRM: &str = "knowledge.release.confirm";
pub const EVENT_PUBLISH: &str = "knowledge.release.publish";
pub const EVENT_ROLLBACK: &str = "knowledge.release.rollback";
pub const EVENT_TRACE_READ: &str = "knowledge.reading.trace_read";

pub const AUDIT_SQL: &str = "INSERT INTO audit_events (id, actor_user_id, event_type, target_id, metadata_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5, CAST(?6 AS INTEGER))";

/// Who writes and when: the audit row ID, the verified staff user and the time in seconds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditActor {
    pub id: String,
    pub actor_user_id: String,
    pub created_at: u64,
}

/// One release audit row. The planners build it from an `AuditActor`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Audit {
    pub id: String,
    pub actor_user_id: String,
    pub event_type: &'static str,
    pub release_id: String,
    pub resulting_revision: Option<u64>,
    pub created_at: u64,
}

#[derive(Serialize)]
struct ReleaseMetadata<'a> {
    release_id: &'a str,
    revision: Option<u64>,
}

fn created_at(seconds: u64) -> Param {
    Param::Int(i64::try_from(seconds).unwrap_or(i64::MAX))
}

impl Audit {
    pub fn new(
        actor: &AuditActor,
        event_type: &'static str,
        release_id: &ReleaseId,
        resulting_revision: Option<u64>,
    ) -> Self {
        Self {
            id: actor.id.clone(),
            actor_user_id: actor.actor_user_id.clone(),
            event_type,
            release_id: release_id.as_str().to_owned(),
            resulting_revision,
            created_at: actor.created_at,
        }
    }

    /// `{"release_id":"<id>","revision":<n or null>}`.
    pub fn metadata_json(&self) -> String {
        serde_json::to_string(&ReleaseMetadata {
            release_id: &self.release_id,
            revision: self.resulting_revision,
        })
        .unwrap_or_else(|_| "{}".to_owned())
    }

    pub fn stmt(&self) -> Stmt {
        Stmt::new(
            AUDIT_SQL,
            vec![
                Param::Text(self.id.clone()),
                Param::Text(self.actor_user_id.clone()),
                Param::Text(self.event_type.to_owned()),
                Param::Text(self.release_id.clone()),
                Param::Text(self.metadata_json()),
                created_at(self.created_at),
            ],
        )
    }
}
```

### File: `knowledge-store/src/guard.rs` 

```rust
//! Write guards. Every write batch is: one guard statement, the changes, the guard clear and,
//! when audited, the audit insert last. The guard inserts the `knowledge_write_guard` singleton
//! with `passed` set to its predicate; a false predicate fails the `knowledge_guard_passed`
//! CHECK, and the D1 batch (or the local script) rolls back as a whole, audit row included.
//!
//! Predicates hold only what the state machine needs: release state, revision and payload
//! digest (compared as upper-case hex text) and, for switches, the active pointer. Evidence
//! changes only through confirmation of an `in_review` release, which only adds evidence for
//! current values, and every state change increments the revision.
//!
//! After a failed batch the caller re-reads the same facts and runs the same planner again.
//! A rule error it now returns is the answer. If it plans a batch again, the failure is not a
//! rule failure and the caller reports its own I/O error.

use crate::audit::Audit;
use crate::error::StoreError;
use crate::hex;
use crate::release::{Active, Header, ReleaseState};
use crate::stmt::{Param, Stmt};
use backend_engine_a::knowledge::ReleaseId;

pub const GUARD_ABSENT_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, NOT EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1))";
pub const GUARD_RELEASE_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1 AND state = ?2 AND revision = CAST(?3 AS INTEGER) AND hex(payload_digest) = ?4))";
pub const GUARD_SOURCE_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, NOT EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?5) AND EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1 AND state = ?2 AND revision = CAST(?3 AS INTEGER) AND hex(payload_digest) = ?4))";
pub const GUARD_SWITCH_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, EXISTS (SELECT 1 FROM knowledge_active WHERE singleton = 1 AND release_id = ?5 AND generation = CAST(?6 AS INTEGER)) AND EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1 AND state = ?2 AND revision = CAST(?3 AS INTEGER) AND hex(payload_digest) = ?4))";
pub const GUARD_FIRST_SWITCH_SQL: &str = "INSERT INTO knowledge_write_guard (singleton, passed) VALUES (1, NOT EXISTS (SELECT 1 FROM knowledge_active WHERE singleton = 1) AND EXISTS (SELECT 1 FROM knowledge_releases WHERE release_id = ?1 AND state = ?2 AND revision = CAST(?3 AS INTEGER) AND hex(payload_digest) = ?4))";
pub const GUARD_CLEAR_SQL: &str = "DELETE FROM knowledge_write_guard WHERE singleton = 1";

/// The release must be at `revision` (checked first) and in `state`.
pub fn check(header: &Header, revision: u64, state: ReleaseState) -> Result<(), StoreError> {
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

/// The active pointer must equal the one the owner reviewed. The rejection also reports the
/// current revision of the release being published or rolled back to.
pub fn check_active(
    current: &Active,
    expected: &Active,
    current_revision: u64,
) -> Result<(), StoreError> {
    if current == expected {
        Ok(())
    } else {
        Err(StoreError::StaleActive {
            active: current.clone(),
            current_revision,
        })
    }
}

fn release_params(id: &ReleaseId, header: &Header) -> Vec<Param> {
    vec![
        Param::Text(id.as_str().to_owned()),
        Param::Text(header.state.as_str().to_owned()),
        Param::Int(i64::try_from(header.revision).unwrap_or(i64::MAX)),
        Param::Text(hex::encode(&header.digest)),
    ]
}

/// Passes only while no release `id` exists.
pub(crate) fn absent(id: &ReleaseId) -> Stmt {
    Stmt::new(GUARD_ABSENT_SQL, vec![Param::Text(id.as_str().to_owned())])
}

/// Passes only while release `id` still has the state, revision and digest of `header`.
pub(crate) fn release(id: &ReleaseId, header: &Header) -> Stmt {
    Stmt::new(GUARD_RELEASE_SQL, release_params(id, header))
}

/// Passes only while `target` is absent and `source` still matches `header`.
pub(crate) fn source(target: &ReleaseId, source: &ReleaseId, header: &Header) -> Stmt {
    let mut params = release_params(source, header);
    params.push(Param::Text(target.as_str().to_owned()));
    Stmt::new(GUARD_SOURCE_SQL, params)
}

/// Orders a batch: guard, changes, guard clear, then the audit insert when present.
pub(crate) fn guarded(guard: Stmt, changes: Vec<Stmt>, audit: Option<Audit>) -> Vec<Stmt> {
    let mut batch = Vec::with_capacity(changes.len() + 3);
    batch.push(guard);
    batch.extend(changes);
    batch.push(Stmt::new(GUARD_CLEAR_SQL, Vec::new()));
    if let Some(audit) = audit {
        batch.push(audit.stmt());
    }
    batch
}
```

### File: `knowledge-store/src/write.rs` 

```rust
//! Upload planning and the statements shared by the write planners. Every planner is pure:
//! it checks the rules against rows the caller read, then returns one guarded batch that the
//! caller executes atomically.

use crate::audit::{Audit, AuditActor, EVENT_UPLOAD};
use crate::error::StoreError;
use crate::guard::{self, check};
use crate::release::{Header, ReleaseState, CHUNK_BYTES, MAX_RELEASE_BYTES};
use crate::stmt::{Param, Stmt};
use backend_engine_a::knowledge::{
    parse_release_json, Diagnostic, DiagnosticCode, Evidence, ReleaseId, ReleaseSnapshot,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Evidence rows per bulk statement. Keeps each bound JSON text and digest blob far below the
/// D1 limit of 2,000,000 bytes per value.
pub const EVIDENCE_ROWS_PER_STMT: usize = 1000;

pub const RELEASE_INSERT_SQL: &str = "INSERT INTO knowledge_releases (release_id, state, revision, evidence_generation, payload_bytes, payload_digest) VALUES (?1, 'draft', 1, CAST(?2 AS INTEGER), CAST(?3 AS INTEGER), ?4)";
pub const RELEASE_REPLACE_SQL: &str = "UPDATE knowledge_releases SET revision = revision + 1, evidence_generation = evidence_generation + 1, payload_bytes = CAST(?2 AS INTEGER), payload_digest = ?3 WHERE release_id = ?1";
pub const CHUNK_INSERT_SQL: &str =
    "INSERT INTO knowledge_chunks (release_id, part, payload) VALUES (?1, CAST(?2 AS INTEGER), ?3)";
pub const CHUNKS_DELETE_SQL: &str = "DELETE FROM knowledge_chunks WHERE release_id = ?1";
pub const EVIDENCE_DELETE_SQL: &str = "DELETE FROM knowledge_evidence WHERE release_id = ?1";
/// `?2` is the 32-byte value digests of all items concatenated in array order; `?3` is a JSON
/// array of `{record, field, actor_id, confirmed_at_unix_ms, review_ref}`.
pub const EVIDENCE_INSERT_SQL: &str = "INSERT INTO knowledge_evidence (release_id, record, field, value_digest, actor_id, confirmed_at_unix_ms, review_ref) SELECT ?1, json_extract(value, '$.record'), json_extract(value, '$.field'), substr(?2, CAST(key AS INTEGER) * 32 + 1, 32), json_extract(value, '$.actor_id'), CAST(json_extract(value, '$.confirmed_at_unix_ms') AS INTEGER), json_extract(value, '$.review_ref') FROM json_each(?3) WHERE true ON CONFLICT(release_id, record, field) DO UPDATE SET value_digest = excluded.value_digest, actor_id = excluded.actor_id, confirmed_at_unix_ms = excluded.confirmed_at_unix_ms, review_ref = excluded.review_ref";

#[derive(Serialize)]
struct EvidenceItem<'a> {
    record: &'a str,
    field: &'a str,
    actor_id: &'a str,
    confirmed_at_unix_ms: i64,
    review_ref: &'a str,
}

pub(crate) fn text(id: &ReleaseId) -> Param {
    Param::Text(id.as_str().to_owned())
}

pub(crate) fn int(value: u64) -> Param {
    Param::Int(i64::try_from(value).unwrap_or(i64::MAX))
}

/// Upserts `items` in statements of at most `EVIDENCE_ROWS_PER_STMT` rows.
pub fn evidence_inserts(id: &ReleaseId, items: &[Evidence]) -> Vec<Stmt> {
    items
        .chunks(EVIDENCE_ROWS_PER_STMT)
        .map(|chunk| {
            let digests: Vec<u8> = chunk.iter().flat_map(|item| item.value_digest).collect();
            let rows: Vec<EvidenceItem<'_>> = chunk
                .iter()
                .map(|item| EvidenceItem {
                    record: &item.field.record,
                    field: &item.field.field,
                    actor_id: &item.actor_id,
                    confirmed_at_unix_ms: item.confirmed_at_unix_ms,
                    review_ref: &item.review_ref,
                })
                .collect();
            let json = serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_owned());
            Stmt::new(
                EVIDENCE_INSERT_SQL,
                vec![text(id), Param::Blob(digests), Param::Text(json)],
            )
        })
        .collect()
}

fn chunk_inserts(id: &ReleaseId, body: &[u8]) -> Vec<Stmt> {
    body.chunks(CHUNK_BYTES)
        .zip(0_i64..)
        .map(|(payload, part)| {
            Stmt::new(
                CHUNK_INSERT_SQL,
                vec![text(id), Param::Int(part), Param::Blob(payload.to_vec())],
            )
        })
        .collect()
}

/// Validates a complete release body for `target`: size, the SPEC-003a validator and the
/// release ID. Runs before any read of stored rows.
pub fn validate_upload(target: &ReleaseId, body: &[u8]) -> Result<ReleaseSnapshot, StoreError> {
    if body.len() > MAX_RELEASE_BYTES {
        return Err(StoreError::InvalidKnowledge(vec![Diagnostic::new(
            DiagnosticCode::InvalidValue,
            "$",
            "input_size",
        )]));
    }
    let snapshot = parse_release_json(body).map_err(StoreError::InvalidKnowledge)?;
    if snapshot.id() != target {
        return Err(StoreError::ReleaseIdMismatch);
    }
    Ok(snapshot)
}

/// Evidence that still proves a value of `snapshot`.
fn still_valid(snapshot: &ReleaseSnapshot, evidence: &[Evidence]) -> Vec<Evidence> {
    evidence
        .iter()
        .filter(|item| snapshot.field_digest(&item.field) == Some(item.value_digest))
        .cloned()
        .collect()
}

/// Plans an upload of `body` to `target`.
///
/// - `existing` is the target's header and evidence, or `None` when no row exists.
/// - `source` is the named source release's header, snapshot and evidence. The caller returns
///   `StoreError::MissingSource` itself when the named source has no row.
/// - A new target (revision 1) must not name a revision; an existing one must name its current
///   revision, must be a `draft`, and cannot take a source.
///
/// Replace keeps evidence whose value is unchanged and drops the rest. Create from a source
/// copies the source evidence that matches both the source and the new value, keeping its
/// actor, time and review reference. The resulting revision is 1 for a create and the expected
/// revision plus 1 for a replace.
pub fn plan_upload(
    target: &ReleaseId,
    body: &[u8],
    existing: Option<(&Header, &[Evidence])>,
    source: Option<(&Header, &ReleaseSnapshot, &[Evidence])>,
    expected_revision: Option<u64>,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    let snapshot = validate_upload(target, body)?;
    let digest: [u8; 32] = Sha256::digest(body).into();
    let size = int(u64::try_from(body.len()).unwrap_or(u64::MAX));
    let mut changes = Vec::new();
    let (guard, revision) = match existing {
        Some((header, evidence)) => {
            let Some(expected) = expected_revision.filter(|_| source.is_none()) else {
                return Err(StoreError::StaleRevision {
                    current: header.revision,
                });
            };
            check(header, expected, ReleaseState::Draft)?;
            changes.push(Stmt::new(CHUNKS_DELETE_SQL, vec![text(target)]));
            changes.extend(chunk_inserts(target, body));
            changes.push(Stmt::new(EVIDENCE_DELETE_SQL, vec![text(target)]));
            changes.extend(evidence_inserts(target, &still_valid(&snapshot, evidence)));
            changes.push(Stmt::new(
                RELEASE_REPLACE_SQL,
                vec![text(target), size, Param::Blob(digest.to_vec())],
            ));
            (guard::release(target, header), header.revision + 1)
        }
        None => {
            if expected_revision.is_some() {
                return Err(StoreError::MissingRelease);
            }
            let (guard, carried) = match source {
                Some((header, source, evidence)) => (
                    guard::source(target, source.id(), header),
                    still_valid(&snapshot, &still_valid(source, evidence)),
                ),
                None => (guard::absent(target), Vec::new()),
            };
            changes.push(Stmt::new(
                RELEASE_INSERT_SQL,
                vec![
                    text(target),
                    int(u64::from(!carried.is_empty())),
                    size,
                    Param::Blob(digest.to_vec()),
                ],
            ));
            changes.extend(chunk_inserts(target, body));
            changes.extend(evidence_inserts(target, &carried));
            (guard, 1)
        }
    };
    let audit = audit.map(|actor| Audit::new(actor, EVENT_UPLOAD, target, Some(revision)));
    Ok(guard::guarded(guard, changes, audit))
}
```

### File: `knowledge-store/src/lib.rs` (replace the whole file)

```rust
//! Release-store rules shared by the admin Worker and `knowledge-local`: statement planning,
//! row decoding and the write guards. No I/O; callers execute the statements.

pub mod audit;
pub mod error;
pub mod guard;
mod hex;
pub mod read;
pub mod release;
pub mod stmt;
pub mod write;

pub use audit::{Audit, AuditActor};
pub use error::StoreError;
pub use guard::{check, check_active};
pub use read::{
    active_stmt, assemble_payload, chunks_stmt, decode_release, evidence_stmt, header_stmt,
    list_stmt, parse_active, parse_evidence, parse_header, parse_list, ChunkReader,
};
pub use release::{
    Active, Header, ReleaseState, ReleaseSummary, CHUNK_BYTES, CHUNK_PAGE_PARTS, MAX_RELEASE_BYTES,
    MAX_SAFE_INTEGER,
};
pub use stmt::{Param, Stmt};
pub use write::{evidence_inserts, plan_upload, validate_upload};
```

## 6. Green + Standards Check

```bash
cargo test -p backend-knowledge-store --test upload
cargo test -p backend-knowledge-store --locked
cargo fmt --all --check
cargo clippy -p backend-knowledge-store --all-targets --locked -- -D warnings
cargo clippy -p backend-knowledge-store --target wasm32-unknown-unknown --locked -- -D warnings
```
Expected: `test result: ok. 14 passed` for `upload`; the `stmt` and `read` binaries still pass; fmt and clippy report nothing.
