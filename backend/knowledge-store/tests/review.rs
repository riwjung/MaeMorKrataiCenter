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
