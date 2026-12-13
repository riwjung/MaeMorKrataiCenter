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
