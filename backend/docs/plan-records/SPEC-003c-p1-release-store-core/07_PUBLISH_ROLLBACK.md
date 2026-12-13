---
model: sonnet
effort: medium
reason: "Complete file contents for one module and its test; one insertion in guard.rs."
---

# Task 07: Publish and rollback planning (atomic switch)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Work in `backend/`. Run every command from `backend/` after `export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"`.
  5. The working tree holds uncommitted work of other plans. Never revert, stash, clean or reformat files this task does not list. Do not commit.

## 1. Action Items
- [ ] Create `knowledge-store/tests/publish.rs`
- [ ] Run red, then add `switch` to `knowledge-store/src/guard.rs`, write `knowledge-store/src/publish.rs` and replace `knowledge-store/src/lib.rs`
- [ ] Run green and the standards check

Rules:

- `plan_publish(id, (header, snapshot, evidence), revision, current, expected, audit)`: checks in this order: `check_active(current, expected, header.revision)` (`StaleActive { active: current, current_revision: header.revision }`), `check(header, revision, InReview)`, then `publication_report(snapshot, evidence, current.generation == 0)`; a report with issues is `NotReady(report)`, the same report a release read shows. The batch marks the release `published` (revision unchanged) and upserts the pointer to `current.generation + 1`. With no active release the guard requires that no pointer row exists, and the first generation is 1.
- `plan_rollback(target, header, current, expected, audit)`: `check_active`, then a target that is not `published` is `NeverPublished`. The pointer moves to `target` at `current.generation + 1`. Rolling back to the release that is already active is allowed and bumps the generation.
- `switched_active(target, current)` is the pointer the caller reports after a committed switch.
- The guard includes the active pointer and the release's state, revision and digest, so a second tab with a stale view fails inside the batch even if it passed the pure check. Readings already started keep their pinned release because the switch touches only `knowledge_active` and the release row.

## 2. Harness

None beyond `knowledge-store/tests/support/mod.rs` from Task 04 (`launch_release`, `confirm_all`).

## 3. Tests

### File: `knowledge-store/tests/publish.rs` 

```rust
mod support;

use backend_engine_a::knowledge::{
    parse_release_json, publication_report, DiagnosticCode, Evidence, ReleaseSnapshot,
};
use backend_knowledge_store::audit::{AUDIT_SQL, EVENT_PUBLISH, EVENT_ROLLBACK};
use backend_knowledge_store::guard::{GUARD_CLEAR_SQL, GUARD_FIRST_SWITCH_SQL, GUARD_SWITCH_SQL};
use backend_knowledge_store::publish::{ACTIVATE_SQL, PUBLISH_SQL};
use backend_knowledge_store::{
    plan_publish, plan_rollback, switched_active, Active, AuditActor, Header, Param, ReleaseState,
    Stmt, StoreError,
};
use serde_json::Value;
use support::*;

fn owner() -> AuditActor {
    AuditActor {
        id: "audit-p".into(),
        actor_user_id: "owner-1".into(),
        created_at: 1_700_000_200,
    }
}

fn active(release_id: &str, generation: u64) -> Active {
    Active {
        release_id: Some(id(release_id)),
        generation,
    }
}

struct Ready {
    body: Vec<u8>,
    header: Header,
    snapshot: ReleaseSnapshot,
    evidence: Vec<Evidence>,
}

fn ready(release_id: &str, state: ReleaseState, revision: u64) -> Ready {
    let body = launch_release(release_id);
    let snapshot = parse_release_json(&body).unwrap();
    let evidence = confirm_all(&snapshot);
    Ready {
        header: header(&body, state, revision, 1),
        body,
        snapshot,
        evidence,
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

#[test]
fn publishing_a_ready_release_switches_from_the_reviewed_active_release() {
    let r = ready("r1", ReleaseState::InReview, 7);
    let current = active("a1", 4);
    let stmts = plan_publish(
        &id("r1"),
        (&r.header, &r.snapshot, &r.evidence),
        7,
        &current,
        &current,
        Some(&owner()),
    )
    .unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [
            GUARD_SWITCH_SQL,
            PUBLISH_SQL,
            ACTIVATE_SQL,
            GUARD_CLEAR_SQL,
            AUDIT_SQL
        ]
    );
    assert_eq!(
        stmts[0].params,
        [
            Param::Text("r1".into()),
            Param::Text("in_review".into()),
            Param::Int(7),
            Param::Text(upper_hex(&digest(&r.body))),
            Param::Text("a1".into()),
            Param::Int(4),
        ]
    );
    assert_eq!(stmts[2].params, [Param::Text("r1".into()), Param::Int(5)]);
    assert_eq!(switched_active(&id("r1"), &current), active("r1", 5));
    assert_eq!(
        audit(&stmts),
        (
            EVENT_PUBLISH.to_owned(),
            serde_json::json!({"release_id":"r1","revision":7})
        )
    );
}

#[test]
fn the_first_publication_requires_that_no_release_is_active() {
    let r = ready("r1", ReleaseState::InReview, 2);
    let stmts = plan_publish(
        &id("r1"),
        (&r.header, &r.snapshot, &r.evidence),
        2,
        &Active::NONE,
        &Active::NONE,
        None,
    )
    .unwrap();
    assert_bound(&stmts);
    assert_eq!(stmts[0].sql, GUARD_FIRST_SWITCH_SQL);
    assert_eq!(stmts[0].params.len(), 4);
    assert_eq!(stmts[2].params[1], Param::Int(1));
    assert_eq!(switched_active(&id("r1"), &Active::NONE), active("r1", 1));
}

#[test]
fn a_second_tab_with_a_stale_active_release_is_told_the_current_one() {
    let q = ready("q1", ReleaseState::InReview, 3);
    let now = active("r1", 5);
    assert_eq!(
        plan_publish(
            &id("q1"),
            (&q.header, &q.snapshot, &q.evidence),
            3,
            &now,
            &active("a1", 4),
            None
        ),
        Err(StoreError::StaleActive {
            active: now,
            current_revision: 3
        })
    );
}

#[test]
fn a_release_missing_one_confirmation_is_not_ready_with_the_same_report() {
    let r = ready("r1", ReleaseState::InReview, 3);
    let missing = r
        .evidence
        .iter()
        .position(|e| e.field.record.starts_with("base_rows/") && e.field.field == "score")
        .unwrap();
    let mut evidence = r.evidence.clone();
    let removed = evidence.remove(missing);
    let current = active("a1", 1);
    let Err(StoreError::NotReady(report)) = plan_publish(
        &id("r1"),
        (&r.header, &r.snapshot, &evidence),
        3,
        &current,
        &current,
        None,
    ) else {
        panic!("expected not ready")
    };
    assert_eq!(report, publication_report(&r.snapshot, &evidence, false));
    assert_eq!(report.unconfirmed, 1);
    assert_eq!(report.issues.len(), 1);
    assert_eq!(report.issues[0].code, DiagnosticCode::Unconfirmed);
    assert_eq!(report.issues[0].record, removed.field.record);
}

#[test]
fn publishing_needs_in_review_at_the_current_revision() {
    let draft = ready("r1", ReleaseState::Draft, 3);
    let current = Active::NONE;
    assert_eq!(
        plan_publish(
            &id("r1"),
            (&draft.header, &draft.snapshot, &draft.evidence),
            3,
            &current,
            &current,
            None
        ),
        Err(StoreError::WrongState(ReleaseState::Draft))
    );
    let review = ready("r1", ReleaseState::InReview, 4);
    assert_eq!(
        plan_publish(
            &id("r1"),
            (&review.header, &review.snapshot, &review.evidence),
            3,
            &current,
            &current,
            None
        ),
        Err(StoreError::StaleRevision { current: 4 })
    );
}

#[test]
fn rolling_back_to_a_published_release_switches_the_pointer() {
    let body = release("a1", "C01", 7);
    let target = header(&body, ReleaseState::Published, 6, 2);
    let current = active("b1", 9);
    let stmts = plan_rollback(&id("a1"), &target, &current, &current, Some(&owner())).unwrap();
    assert_bound(&stmts);
    assert_eq!(
        sqls(&stmts),
        [GUARD_SWITCH_SQL, ACTIVATE_SQL, GUARD_CLEAR_SQL, AUDIT_SQL]
    );
    assert_eq!(stmts[0].params[1], Param::Text("published".into()));
    assert_eq!(stmts[1].params, [Param::Text("a1".into()), Param::Int(10)]);
    assert_eq!(
        audit(&stmts),
        (
            EVENT_ROLLBACK.to_owned(),
            serde_json::json!({"release_id":"a1","revision":6})
        )
    );
}

#[test]
fn rollback_rejects_unpublished_targets_and_stale_views() {
    let body = release("r1", "C01", 7);
    let current = active("b1", 2);
    for state in [ReleaseState::Draft, ReleaseState::InReview] {
        let target = header(&body, state, 1, 0);
        assert_eq!(
            plan_rollback(&id("r1"), &target, &current, &current, None),
            Err(StoreError::NeverPublished)
        );
    }
    let published = header(&body, ReleaseState::Published, 1, 0);
    assert_eq!(
        plan_rollback(&id("r1"), &published, &current, &active("a1", 1), None),
        Err(StoreError::StaleActive {
            active: current,
            current_revision: 1
        })
    );
}
```

## 4. Red

```bash
cargo test -p backend-knowledge-store --test publish
```
Expected: FAIL to compile with `error[E0432]: unresolved import` for `backend_knowledge_store::publish`, `plan_publish`, `plan_rollback` and `switched_active`.

## 5. Implementation

### Edit: `knowledge-store/src/guard.rs`

Insert this function immediately before the line `/// Orders a batch: guard, changes, guard clear, then the audit insert when present.`:

```rust
/// Passes only while the active pointer equals `expected` and `id` still matches `header`.
pub(crate) fn switch(id: &ReleaseId, header: &Header, expected: &Active) -> Stmt {
    let mut params = release_params(id, header);
    match &expected.release_id {
        Some(active) => {
            params.push(Param::Text(active.as_str().to_owned()));
            params.push(Param::Int(
                i64::try_from(expected.generation).unwrap_or(i64::MAX),
            ));
            Stmt::new(GUARD_SWITCH_SQL, params)
        }
        None => Stmt::new(GUARD_FIRST_SWITCH_SQL, params),
    }
}
```

### File: `knowledge-store/src/publish.rs` 

```rust
//! Publication and rollback: one atomic switch of the active pointer.

use crate::audit::{Audit, AuditActor, EVENT_PUBLISH, EVENT_ROLLBACK};
use crate::error::StoreError;
use crate::guard::{self, check, check_active};
use crate::release::{Active, Header, ReleaseState};
use crate::stmt::Stmt;
use crate::write::{int, text};
use backend_engine_a::knowledge::{publication_report, Evidence, ReleaseId, ReleaseSnapshot};

pub const PUBLISH_SQL: &str =
    "UPDATE knowledge_releases SET state = 'published' WHERE release_id = ?1";
pub const ACTIVATE_SQL: &str = "INSERT INTO knowledge_active (singleton, release_id, generation) VALUES (1, ?1, CAST(?2 AS INTEGER)) ON CONFLICT(singleton) DO UPDATE SET release_id = excluded.release_id, generation = excluded.generation";

/// The active pointer after a switch to `target` from `current`.
pub fn switched_active(target: &ReleaseId, current: &Active) -> Active {
    Active {
        release_id: Some(target.clone()),
        generation: current.generation + 1,
    }
}

fn activate(target: &ReleaseId, current: &Active) -> Stmt {
    Stmt::new(
        ACTIVATE_SQL,
        vec![text(target), int(current.generation + 1)],
    )
}

/// Plans publishing an `in_review` release at `revision`. `staged` is the release's header,
/// decoded snapshot and evidence. Checks, in order: the active pointer the owner reviewed,
/// the revision and state, then the readiness check that release reads report (first
/// publication when no release was ever active). The release keeps its revision; the new
/// pointer is `switched_active(id, current)`.
pub fn plan_publish(
    id: &ReleaseId,
    staged: (&Header, &ReleaseSnapshot, &[Evidence]),
    revision: u64,
    current: &Active,
    expected: &Active,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    let (header, snapshot, evidence) = staged;
    check_active(current, expected, header.revision)?;
    check(header, revision, ReleaseState::InReview)?;
    if snapshot.id() != id {
        return Err(StoreError::Corrupt);
    }
    let report = publication_report(snapshot, evidence, current.generation == 0);
    if !report.is_ready() {
        return Err(StoreError::NotReady(report));
    }
    let changes = vec![
        Stmt::new(PUBLISH_SQL, vec![text(id)]),
        activate(id, current),
    ];
    let audit = audit.map(|actor| Audit::new(actor, EVENT_PUBLISH, id, Some(header.revision)));
    Ok(guard::guarded(
        guard::switch(id, header, current),
        changes,
        audit,
    ))
}

/// Plans making a previously published `target` active again. A target that is not
/// `published` is `NeverPublished`. The new pointer is `switched_active(target, current)`.
pub fn plan_rollback(
    target: &ReleaseId,
    header: &Header,
    current: &Active,
    expected: &Active,
    audit: Option<&AuditActor>,
) -> Result<Vec<Stmt>, StoreError> {
    check_active(current, expected, header.revision)?;
    if header.state != ReleaseState::Published {
        return Err(StoreError::NeverPublished);
    }
    let audit = audit.map(|actor| Audit::new(actor, EVENT_ROLLBACK, target, Some(header.revision)));
    Ok(guard::guarded(
        guard::switch(target, header, current),
        vec![activate(target, current)],
        audit,
    ))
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
pub mod publish;
pub mod read;
pub mod release;
pub mod review;
pub mod stmt;
pub mod write;

pub use audit::{Audit, AuditActor};
pub use error::StoreError;
pub use guard::{check, check_active};
pub use publish::{plan_publish, plan_rollback, switched_active};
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
cargo test -p backend-knowledge-store --test publish
cargo test -p backend-knowledge-store --locked
cargo test -p backend-engine-a --locked
cargo fmt --all --check
cargo clippy -p backend-knowledge-store -p backend-engine-a --all-targets --locked -- -D warnings
cargo clippy -p backend-knowledge-store -p backend-engine-a --target wasm32-unknown-unknown --locked -- -D warnings
make check
```
Expected: `test result: ok. 7 passed` for `publish`; all knowledge-store binaries pass (`stmt` 5, `read` 8, `upload` 14, `review` 10, `publish` 7); engine-a passes; fmt and clippy report nothing; `make check` finishes (report, do not fix, failures in crates outside this plan).
