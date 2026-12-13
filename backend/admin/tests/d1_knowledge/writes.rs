//! Upload, delete, submit, reopen and confirm on real local D1 through the production
//! store (SPEC-003c Upload, Review and confirmation, Audit scenarios).

use crate::fixtures::{base_record, launch, rules_release};
use crate::support::{audits, block_on, count, evidence_rows, rid, staff, store, tables, Store};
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
            vec![
                record(base_record(1, "love")),
                record(base_record(0, "love"))
            ]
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
        vec![
            record(base_record(1, "love")),
            record(base_record(0, "love")),
        ],
    );
    let outcome =
        block_on(store.upload(&staff(), &rid("t"), launch("t", 8, 6), None, Some(rid("s"))))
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
    let recorded: BTreeSet<(String, String)> = rows
        .iter()
        .map(|row| (row.0.clone(), row.1.clone()))
        .collect();
    assert_eq!(recorded, expected);
    assert!(rows
        .iter()
        .all(|row| row.2 == "staff-1" && row.3 == STAFF_MS && row.4 == "session-3"));
    assert!(rows.iter().all(|row| !row.0.contains("/work")));
    assert_eq!(
        audits(&store).last().unwrap().0,
        "knowledge.release.confirm"
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn confirming_the_rules_group_touches_only_the_three_rules() {
    let store = store("knowledge_admin_writes_rules");
    upload_new(&store, "r", &launch("r", 8, 7));
    block_on(store.submit(&staff(), &rid("r"), 1)).unwrap();
    confirm(
        &store,
        "r",
        2,
        vec![ConfirmSelection::Group(ConfirmGroup::Rules)],
    );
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
    for table in [
        "knowledge_releases",
        "knowledge_chunks",
        "knowledge_evidence",
    ] {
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
    store
        .sql()
        .races
        .lock()
        .unwrap()
        .push_back("UPDATE knowledge_releases SET revision = 2 WHERE release_id = 'r'".to_string());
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
