//! Release reads through the production store: list with active pointer, readiness from the
//! publication check, verified download, multi-page content, missing and corrupt releases.

use crate::fixtures::{launch, rules_release};
use crate::support::{block_on, rid, staff, store, Store};
use backend_admin::knowledge::model::KnowledgeError;
use backend_admin::knowledge::rules::actor;
use backend_admin::knowledge::sql::KnowledgeSql;
use backend_engine_a::knowledge::{parse_release_json, publication_report};
use backend_knowledge_store::{plan_upload, Active, ReleaseState, StoreError};
use sha2::{Digest, Sha256};

/// Writes a new draft with the shared planner directly (the store's upload is task 04).
fn seed_draft(store: &Store, id: &str, body: &[u8]) {
    let stmts = plan_upload(&rid(id), body, None, None, None, Some(&actor(&staff())))
        .expect("valid upload plan");
    block_on(store.sql().batch(stmts)).expect("seed batch commits");
}

fn store_error<T: std::fmt::Debug>(result: Result<T, KnowledgeError>) -> StoreError {
    match result {
        Err(KnowledgeError::Store(error)) => error,
        other => panic!("expected a store error, got {other:?}"),
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn empty_store_lists_nothing_and_no_active_release() {
    let store = store("knowledge_admin_reads_empty");
    let list = block_on(store.list()).unwrap();
    assert!(list.releases.is_empty());
    assert_eq!(list.active, Active::NONE);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn list_reports_state_revision_size_and_digest_in_id_order() {
    let store = store("knowledge_admin_reads_list");
    let b = rules_release("b", 4);
    let a = rules_release("a", 5);
    seed_draft(&store, "b", &b);
    seed_draft(&store, "a", &a);
    let list = block_on(store.list()).unwrap();
    let ids: Vec<&str> = list
        .releases
        .iter()
        .map(|r| r.release_id.as_str())
        .collect();
    assert_eq!(ids, vec!["a", "b"]);
    let first = &list.releases[0];
    assert_eq!(first.state, ReleaseState::Draft);
    assert_eq!(first.revision, 1);
    assert_eq!(first.payload_bytes, a.len());
    assert_eq!(first.digest, <[u8; 32]>::from(Sha256::digest(&a)));
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn readiness_is_the_publication_check_of_the_stored_release() {
    let store = store("knowledge_admin_reads_readiness");
    let body = launch("r", 8, 7);
    seed_draft(&store, "r", &body);
    let view = block_on(store.view(&rid("r"))).unwrap();
    assert_eq!(view.state, ReleaseState::Draft);
    assert_eq!(view.revision, 1);
    let expected = publication_report(&parse_release_json(&body).unwrap(), &[], true);
    assert_eq!(view.readiness, expected);
    assert_eq!(view.readiness.complete, 0);
    assert!(view.readiness.unconfirmed > 300);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn content_round_trips_a_release_larger_than_one_chunk_page() {
    let store = store("knowledge_admin_reads_paging");
    let body = launch("big", 4096, 7);
    assert!(
        body.len() > 64 * 32 * 1024,
        "fixture must need a second page"
    );
    seed_draft(&store, "big", &body);
    let content = block_on(store.content(&rid("big"))).unwrap();
    assert_eq!(content.bytes, body);
    assert_eq!(content.revision, 1);
    assert_eq!(content.state, ReleaseState::Draft);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn missing_release_is_missing_for_view_and_content() {
    let store = store("knowledge_admin_reads_missing");
    assert_eq!(
        store_error(block_on(store.view(&rid("nope")))),
        StoreError::MissingRelease
    );
    assert_eq!(
        store_error(block_on(store.content(&rid("nope")))),
        StoreError::MissingRelease
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_damaged_chunk_is_corrupt_and_never_served() {
    let store = store("knowledge_admin_reads_corrupt");
    seed_draft(&store, "c", &rules_release("c", 4));
    store.sql().db.query(
        "UPDATE knowledge_chunks SET payload = zeroblob(length(payload)) WHERE release_id = 'c' AND part = 0",
    );
    assert_eq!(
        store_error(block_on(store.content(&rid("c")))),
        StoreError::Corrupt
    );
    assert_eq!(
        store_error(block_on(store.view(&rid("c")))),
        StoreError::Corrupt
    );
}
