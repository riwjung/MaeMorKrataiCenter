---
model: sonnet
effort: medium
reason: "Complete file contents for one module and its test."
---

# Task 06: Draft deletion, submit and reopen, confirmation planning

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Work in `backend/`. Run every command from `backend/` after `export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"`.
  5. The working tree holds uncommitted work of other plans. Never revert, stash, clean or reformat files this task does not list. Do not commit.

## 1. Action Items
- [ ] Create `knowledge-store/tests/review.rs`
- [ ] Run red, then write `knowledge-store/src/review.rs` and replace `knowledge-store/src/lib.rs`
- [ ] Run green and the standards check

Rules:

- `plan_delete(id, header, revision, audit)`: `check(header, revision, Draft)`; deletes evidence, chunks and the release row; audit `knowledge.release.delete` with `"revision":null`. Published and `in_review` releases are never deleted (`WrongState`).
- `plan_transition(id, header, revision, to, audit)`: `to = InReview` needs `draft` (submit), `to = Draft` needs `in_review` (reopen), `to = Published` is `WrongState(header.state)` (publication goes through `plan_publish`). The revision increments; the result and the audit revision are `revision + 1`.
- `resolve_selection(snapshot, selections)`: merges records and groups into a sorted, distinct field list. No selection: `InvalidConfirmation`. A record or group without fields: `UnconfirmableField`.
- `plan_confirm(id, header, snapshot, revision, fields, confirmation, audit)`: checks provenance first (`actor_id` and `review_ref` are 1 to 128 bytes, not blank, no control characters; time 1 to 2^53-1 ms), then `check(header, revision, InReview)`, then each field (duplicate: `InvalidConfirmation`, absent: `UnconfirmableField`). Each evidence row stores the field's current value digest. The revision does not change; `evidence_generation` increments; the response count is `fields.len()`.
- `Confirmation.actor_id` and `confirmed_at_unix_ms` come from the verified token and the clock, never from the request body.

## 2. Harness

None beyond `knowledge-store/tests/support/mod.rs` from Task 04.

## 3. Tests

### File: `knowledge-store/tests/review.rs` 

```rust
mod support;

use backend_engine_a::knowledge::{
    parse_release_json, ConfirmGroup, ConfirmSelection, FieldKey, ReleaseSnapshot,
};
use backend_knowledge_store::audit::{
    AUDIT_SQL, EVENT_CONFIRM, EVENT_DELETE, EVENT_REOPEN, EVENT_SUBMIT,
};
use backend_knowledge_store::guard::{GUARD_CLEAR_SQL, GUARD_RELEASE_SQL};
use backend_knowledge_store::review::{EVIDENCE_BUMP_SQL, RELEASE_DELETE_SQL, TRANSITION_SQL};
use backend_knowledge_store::write::{CHUNKS_DELETE_SQL, EVIDENCE_DELETE_SQL, EVIDENCE_INSERT_SQL};
use backend_knowledge_store::{
    plan_confirm, plan_delete, plan_transition, resolve_selection, valid_label, AuditActor,
    Confirmation, Header, Param, ReleaseState, Stmt, StoreError,
};
use serde_json::Value;
use support::*;

fn actor() -> AuditActor {
    AuditActor {
        id: "audit-9".into(),
        actor_user_id: "staff-1".into(),
        created_at: 1_700_000_100,
    }
}

fn staged(state: ReleaseState, revision: u64) -> (Vec<u8>, Header, ReleaseSnapshot) {
    let body = release("r1", "C01", 7);
    let header = header(&body, state, revision, 0);
    let snapshot = parse_release_json(&body).unwrap();
    (body, header, snapshot)
}

fn confirmation(review_ref: &str) -> Confirmation {
    Confirmation {
        actor_id: "staff-1".into(),
        confirmed_at_unix_ms: 1_700_000_100_000,
        review_ref: review_ref.into(),
    }
}

fn audit(stmts: &[Stmt]) -> (String, Value) {
    let last = stmts.last().unwrap();
    assert_eq!(last.sql, AUDIT_SQL);
    let (Param::Text(event), Param::Text(metadata)) = (&last.params[2], &last.params[4]) else {
        panic!("audit params")
    };
    (event.clone(), serde_json::from_str(metadata).unwrap())
}

fn group(name: &str) -> ConfirmSelection {
    ConfirmSelection::Group(name.parse::<ConfirmGroup>().unwrap())
}

#[test]
fn submit_then_reopen_increment_the_revision_each_time() {
    let (_, draft, _) = staged(ReleaseState::Draft, 5);
    let submit =
        plan_transition(&id("r1"), &draft, 5, ReleaseState::InReview, Some(&actor())).unwrap();
    assert_bound(&submit);
    assert_eq!(
        sqls(&submit),
        [
            GUARD_RELEASE_SQL,
            TRANSITION_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(submit[1].params[1], Param::Text("in_review".into()));
    assert_eq!(
        audit(&submit),
        (
            EVENT_SUBMIT.to_owned(),
            serde_json::json!({"release_id":"r1","revision":6})
        )
    );

    let (_, in_review, _) = staged(ReleaseState::InReview, 6);
    let reopen = plan_transition(
        &id("r1"),
        &in_review,
        6,
        ReleaseState::Draft,
        Some(&actor()),
    )
    .unwrap();
    assert_eq!(reopen[1].params[1], Param::Text("draft".into()));
    assert_eq!(
        audit(&reopen),
        (
            EVENT_REOPEN.to_owned(),
            serde_json::json!({"release_id":"r1","revision":7})
        )
    );
}

#[test]
fn transitions_reject_stale_revisions_wrong_states_and_publication() {
    let (_, draft, _) = staged(ReleaseState::Draft, 5);
    assert_eq!(
        plan_transition(&id("r1"), &draft, 4, ReleaseState::InReview, None),
        Err(StoreError::StaleRevision { current: 5 })
    );
    assert_eq!(
        plan_transition(&id("r1"), &draft, 5, ReleaseState::Draft, None),
        Err(StoreError::WrongState(ReleaseState::Draft))
    );
    assert_eq!(
        plan_transition(&id("r1"), &draft, 5, ReleaseState::Published, None),
        Err(StoreError::WrongState(ReleaseState::Draft))
    );
    let (_, published, _) = staged(ReleaseState::Published, 3);
    assert_eq!(
        plan_transition(&id("r1"), &published, 3, ReleaseState::Draft, None),
        Err(StoreError::WrongState(ReleaseState::Published))
    );
}

#[test]
fn deleting_a_draft_removes_evidence_chunks_and_row_with_one_audit_row() {
    let (_, draft, _) = staged(ReleaseState::Draft, 2);
    let stmts = plan_delete(&id("r1"), &draft, 2, Some(&actor())).unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [
            GUARD_RELEASE_SQL,
            EVIDENCE_DELETE_SQL,
            CHUNKS_DELETE_SQL,
            RELEASE_DELETE_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(
        audit(&stmts),
        (
            EVENT_DELETE.to_owned(),
            serde_json::json!({"release_id":"r1","revision":null})
        )
    );
}

#[test]
fn deleting_a_release_in_review_published_or_stale_is_rejected() {
    for state in [ReleaseState::InReview, ReleaseState::Published] {
        let (_, header, _) = staged(state, 2);
        assert_eq!(
            plan_delete(&id("r1"), &header, 2, None),
            Err(StoreError::WrongState(state))
        );
    }
    let (_, draft, _) = staged(ReleaseState::Draft, 2);
    assert_eq!(
        plan_delete(&id("r1"), &draft, 1, None),
        Err(StoreError::StaleRevision { current: 2 })
    );
}

#[test]
fn confirming_a_group_records_exactly_its_fields_with_staff_provenance() {
    let (body, header, snapshot) = staged(ReleaseState::InReview, 4);
    let fields = resolve_selection(&snapshot, &[group("rules")]).unwrap();
    let stmts = plan_confirm(
        &id("r1"),
        &header,
        &snapshot,
        4,
        &fields,
        &confirmation("session-3"),
        Some(&actor()),
    )
    .unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [
            GUARD_RELEASE_SQL,
            EVIDENCE_INSERT_SQL,
            EVIDENCE_BUMP_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(
        stmts[0].params,
        [
            Param::Text("r1".into()),
            Param::Text("in_review".into()),
            Param::Int(4),
            Param::Text(upper_hex(&digest(&body))),
        ]
    );
    let Param::Text(json) = &stmts[1].params[2] else {
        panic!("items")
    };
    let items: Vec<Value> = serde_json::from_str(json).unwrap();
    let names: Vec<(&str, &str)> = items
        .iter()
        .map(|item| {
            (
                item["record"].as_str().unwrap(),
                item["field"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            ("rules", "bounds"),
            ("rules", "four_weights"),
            ("rules", "turn_weights")
        ]
    );
    for item in &items {
        assert_eq!(item["actor_id"], "staff-1");
        assert_eq!(item["review_ref"], "session-3");
        assert_eq!(item["confirmed_at_unix_ms"], 1_700_000_100_000_i64);
    }
    let Param::Blob(digests) = &stmts[1].params[1] else {
        panic!("digests")
    };
    let expected: Vec<u8> = fields
        .iter()
        .flat_map(|field| snapshot.field_digest(field).unwrap())
        .collect();
    assert_eq!(digests, &expected);
    assert_eq!(
        audit(&stmts),
        (
            EVENT_CONFIRM.to_owned(),
            serde_json::json!({"release_id":"r1","revision":4})
        )
    );
}

#[test]
fn overlapping_selections_merge_and_unknown_ones_are_rejected() {
    let (_, _, snapshot) = staged(ReleaseState::InReview, 4);
    let fields = resolve_selection(
        &snapshot,
        &[
            group("work"),
            ConfirmSelection::Record("base_rows/c01/work".into()),
            ConfirmSelection::Record("cards/c01".into()),
        ],
    )
    .unwrap();
    let records: Vec<&str> = fields.iter().map(|field| field.record.as_str()).collect();
    assert_eq!(
        records,
        [
            "base_rows/c01/work",
            "base_rows/c01/work/texts/default",
            "base_rows/c01/work/texts/default",
            "cards/c01"
        ]
    );
    assert_eq!(
        resolve_selection(&snapshot, &[]),
        Err(StoreError::InvalidConfirmation)
    );
    assert_eq!(
        resolve_selection(&snapshot, &[group("love")]),
        Err(StoreError::UnconfirmableField)
    );
    assert_eq!(
        resolve_selection(&snapshot, &[ConfirmSelection::Record("cards/zz".into())]),
        Err(StoreError::UnconfirmableField)
    );
}

#[test]
fn confirmation_requires_in_review_at_the_current_revision() {
    let (_, in_review, snapshot) = staged(ReleaseState::InReview, 5);
    let fields = resolve_selection(&snapshot, &[group("rules")]).unwrap();
    assert_eq!(
        plan_confirm(
            &id("r1"),
            &in_review,
            &snapshot,
            4,
            &fields,
            &confirmation("s"),
            None
        ),
        Err(StoreError::StaleRevision { current: 5 })
    );
    let (_, draft, _) = staged(ReleaseState::Draft, 5);
    assert_eq!(
        plan_confirm(
            &id("r1"),
            &draft,
            &snapshot,
            5,
            &fields,
            &confirmation("s"),
            None
        ),
        Err(StoreError::WrongState(ReleaseState::Draft))
    );
}

#[test]
fn review_references_must_be_short_printable_labels() {
    let (_, header, snapshot) = staged(ReleaseState::InReview, 1);
    let fields = resolve_selection(&snapshot, &[group("rules")]).unwrap();
    assert!(valid_label(&"a".repeat(128)));
    for bad in [
        "a".repeat(129),
        String::new(),
        "   ".into(),
        "line\nbreak".into(),
    ] {
        assert!(!valid_label(&bad));
        assert_eq!(
            plan_confirm(
                &id("r1"),
                &header,
                &snapshot,
                1,
                &fields,
                &confirmation(&bad),
                None
            ),
            Err(StoreError::InvalidConfirmation)
        );
    }
    let mut no_time = confirmation("s");
    no_time.confirmed_at_unix_ms = 0;
    assert_eq!(
        plan_confirm(&id("r1"), &header, &snapshot, 1, &fields, &no_time, None),
        Err(StoreError::InvalidConfirmation)
    );
}

#[test]
fn empty_duplicate_or_unknown_fields_are_rejected() {
    let (_, header, snapshot) = staged(ReleaseState::InReview, 1);
    let bounds = field("rules", "bounds");
    let cases: [(Vec<FieldKey>, StoreError); 3] = [
        (Vec::new(), StoreError::InvalidConfirmation),
        (
            vec![bounds.clone(), bounds],
            StoreError::InvalidConfirmation,
        ),
        (vec![field("rules", "nope")], StoreError::UnconfirmableField),
    ];
    for (fields, error) in cases {
        assert_eq!(
            plan_confirm(
                &id("r1"),
                &header,
                &snapshot,
                1,
                &fields,
                &confirmation("s"),
                None
            ),
            Err(error)
        );
    }
}

#[test]
fn unaudited_batches_end_with_the_guard_clear() {
    let (_, draft, _) = staged(ReleaseState::Draft, 1);
    let stmts = plan_transition(&id("r1"), &draft, 1, ReleaseState::InReview, None).unwrap();
    assert_eq!(stmts.last().unwrap().sql, GUARD_CLEAR_SQL);
}
```

## 4. Red

```bash
cargo test -p backend-knowledge-store --test review
```
Expected: FAIL to compile with `error[E0432]: unresolved import` for `backend_knowledge_store::review`, `plan_confirm`, `plan_delete`, `plan_transition`, `resolve_selection`, `valid_label` and `Confirmation`.

## 5. Implementation

### File: `knowledge-store/src/review.rs` 

```rust
//! Draft deletion, review transitions and reader confirmation.

use crate::audit::{Audit, AuditActor, EVENT_CONFIRM, EVENT_DELETE, EVENT_REOPEN, EVENT_SUBMIT};
use crate::error::StoreError;
use crate::guard::{self, check};
use crate::release::{Header, ReleaseState, MAX_SAFE_INTEGER};
use crate::stmt::{Param, Stmt};
use crate::write::{evidence_inserts, text, CHUNKS_DELETE_SQL, EVIDENCE_DELETE_SQL};
use backend_engine_a::knowledge::{
    ConfirmSelection, Evidence, FieldKey, ReleaseId, ReleaseSnapshot,
};
use std::collections::BTreeSet;

pub const RELEASE_DELETE_SQL: &str = "DELETE FROM knowledge_releases WHERE release_id = ?1";
pub const TRANSITION_SQL: &str =
    "UPDATE knowledge_releases SET state = ?2, revision = revision + 1 WHERE release_id = ?1";
pub const EVIDENCE_BUMP_SQL: &str = "UPDATE knowledge_releases SET evidence_generation = evidence_generation + 1 WHERE release_id = ?1";

/// Staff provenance of a confirmation. Actor and time come from the verified token and the
/// clock, never from the request body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Confirmation {
    pub actor_id: String,
    pub confirmed_at_unix_ms: i64,
    pub review_ref: String,
}

/// A provenance label: 1 to 128 bytes, not blank, no control characters.
pub fn valid_label(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 128 && !value.chars().any(char::is_control)
}

fn valid_provenance(confirmation: &Confirmation) -> bool {
    valid_label(&confirmation.actor_id)
        && valid_label(&confirmation.review_ref)
        && (1..=MAX_SAFE_INTEGER as i64).contains(&confirmation.confirmed_at_unix_ms)
}

/// Plans deleting a `draft` at `revision`: evidence, chunks and the release row.
pub fn plan_delete(
    id: &ReleaseId,
    header: &Header,
    revision: u64,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    check(header, revision, ReleaseState::Draft)?;
    let changes = vec![
        Stmt::new(EVIDENCE_DELETE_SQL, vec![text(id)]),
        Stmt::new(CHUNKS_DELETE_SQL, vec![text(id)]),
        Stmt::new(RELEASE_DELETE_SQL, vec![text(id)]),
    ];
    let audit = audit.map(|actor| Audit::new(actor, EVENT_DELETE, id, None));
    Ok(guard::guarded(guard::release(id, header), changes, audit))
}

/// Plans submit (`to = InReview`, from `draft`) or reopen (`to = Draft`, from `in_review`).
/// The revision increments; the result is `revision + 1`.
pub fn plan_transition(
    id: &ReleaseId,
    header: &Header,
    revision: u64,
    to: ReleaseState,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    let (from, event) = match to {
        ReleaseState::InReview => (ReleaseState::Draft, EVENT_SUBMIT),
        ReleaseState::Draft => (ReleaseState::InReview, EVENT_REOPEN),
        ReleaseState::Published => return Err(StoreError::WrongState(header.state)),
    };
    check(header, revision, from)?;
    let changes = vec![Stmt::new(
        TRANSITION_SQL,
        vec![text(id), Param::Text(to.as_str().to_owned())],
    )];
    let audit = audit.map(|actor| Audit::new(actor, event, id, Some(header.revision + 1)));
    Ok(guard::guarded(guard::release(id, header), changes, audit))
}

/// Resolves the request's selections into a sorted list of distinct fields. Overlapping
/// selections are merged. An empty request is `InvalidConfirmation`; a record or group with no
/// field in this release is `UnconfirmableField`.
pub fn resolve_selection(
    snapshot: &ReleaseSnapshot,
    selections: &[ConfirmSelection],
) -> Result<Vec<FieldKey>, StoreError> {
    if selections.is_empty() {
        return Err(StoreError::InvalidConfirmation);
    }
    let mut fields = BTreeSet::new();
    for selection in selections {
        fields.extend(
            snapshot
                .fields_of(selection)
                .map_err(|_| StoreError::UnconfirmableField)?,
        );
    }
    Ok(fields.into_iter().collect())
}

/// Plans recording `confirmation` for exactly `fields` of an `in_review` release at
/// `revision`. Each evidence row stores the field's current value digest. The revision does not
/// change; the evidence generation increments.
pub fn plan_confirm(
    id: &ReleaseId,
    header: &Header,
    snapshot: &ReleaseSnapshot,
    revision: u64,
    fields: &[FieldKey],
    confirmation: &Confirmation,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    if fields.is_empty() || !valid_provenance(confirmation) {
        return Err(StoreError::InvalidConfirmation);
    }
    check(header, revision, ReleaseState::InReview)?;
    if snapshot.id() != id {
        return Err(StoreError::Corrupt);
    }
    let mut seen = BTreeSet::new();
    let mut items = Vec::with_capacity(fields.len());
    for field in fields {
        if !seen.insert(field) {
            return Err(StoreError::InvalidConfirmation);
        }
        items.push(Evidence {
            field: field.clone(),
            value_digest: snapshot
                .field_digest(field)
                .ok_or(StoreError::UnconfirmableField)?,
            actor_id: confirmation.actor_id.clone(),
            confirmed_at_unix_ms: confirmation.confirmed_at_unix_ms,
            review_ref: confirmation.review_ref.clone(),
        });
    }
    let mut changes = evidence_inserts(id, &items);
    changes.push(Stmt::new(EVIDENCE_BUMP_SQL, vec![text(id)]));
    let audit = audit.map(|actor| Audit::new(actor, EVENT_CONFIRM, id, Some(header.revision)));
    Ok(guard::guarded(guard::release(id, header), changes, audit))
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
pub mod review;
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
pub use review::{
    plan_confirm, plan_delete, plan_transition, resolve_selection, valid_label, Confirmation,
};
pub use stmt::{Param, Stmt};
pub use write::{evidence_inserts, plan_upload, validate_upload};
```

## 6. Green + Standards Check

```bash
cargo test -p backend-knowledge-store --test review
cargo test -p backend-knowledge-store --locked
cargo fmt --all --check
cargo clippy -p backend-knowledge-store --all-targets --locked -- -D warnings
cargo clippy -p backend-knowledge-store --target wasm32-unknown-unknown --locked -- -D warnings
```
Expected: `test result: ok. 10 passed` for `review`; earlier binaries still pass; fmt and clippy report nothing.
