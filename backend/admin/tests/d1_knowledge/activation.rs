//! Readiness, publication and rollback on real local D1 through the production store
//! (SPEC-003c Readiness, publication and rollback scenarios).

use crate::fixtures::{base_record, launch, rules_release};
use crate::support::{
    audits, block_on, confirm_all_except, owner, ready_in_review, rid, staff, store, tables, Store,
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
        store_error(block_on(store.publish(
            &owner(),
            &rid("q"),
            2,
            seen.clone()
        ))),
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
    assert_eq!(
        audits(&store).pop().unwrap().0,
        "knowledge.release.rollback"
    );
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
