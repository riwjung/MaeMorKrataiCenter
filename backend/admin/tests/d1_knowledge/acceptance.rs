//! SPEC-003c acceptance on real local D1: the 1.5 MB upload, evidence carried from a
//! published source, exactly one audit event per committed write, and no partial state when
//! the audit insert of any write fails.

use crate::fixtures::{base_record, launch, rules_release};
use crate::support::{
    audits, block_on, confirm_all_except, evidence_rows, owner, ready_in_review, rid, staff, store,
    tables, Store,
};
use backend_admin::knowledge::model::KnowledgeError;
use backend_admin::knowledge::store::KnowledgeAdminStore;
use backend_engine_a::knowledge::{ConfirmGroup, ConfirmSelection};
use backend_knowledge_store::{Active, ReleaseState};

fn none() -> Active {
    Active::NONE
}

/// A complete release between 1,500,000 and 2,097,152 bytes.
fn one_and_a_half_megabytes(id: &str) -> Vec<u8> {
    let base = launch(id, 1, 7).len();
    let meaning_len = 1 + (1_536_000 - base).div_ceil(702);
    let body = launch(id, meaning_len, 7);
    assert!(
        (1_500_000..=2_097_152).contains(&body.len()),
        "fixture size {}",
        body.len()
    );
    body
}

fn publish_new(store: &Store, id: &str, expected: &Active) -> Active {
    ready_in_review(store, id, &launch(id, 8, 7));
    block_on(store.publish(&owner(), &rid(id), 2, expected.clone())).unwrap()
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_one_and_a_half_megabyte_release_uploads_and_downloads_identically() {
    let store = store("knowledge_admin_acceptance_size");
    let body = one_and_a_half_megabytes("big");
    let outcome = block_on(store.upload(&staff(), &rid("big"), body.clone(), None, None)).unwrap();
    assert!(outcome.created);
    assert_eq!(outcome.release.revision, 1);
    let content = block_on(store.read_content(&rid("big"))).unwrap();
    assert_eq!(content.bytes, body);
    assert_eq!(content.state, ReleaseState::Draft);
    assert_eq!(content.revision, 1);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_draft_from_a_published_source_carries_evidence_of_identical_fields_only() {
    let store = store("knowledge_admin_acceptance_carry");
    publish_new(&store, "s", &none());
    block_on(store.upload(&staff(), &rid("t"), launch("t", 8, 6), None, Some(rid("s")))).unwrap();
    let changed = base_record(0, "love");
    let expected: Vec<_> = evidence_rows(&store, "s")
        .into_iter()
        .filter(|row| !(row.0 == changed && row.1 == "score"))
        .collect();
    let carried = evidence_rows(&store, "t");
    assert!(!carried.is_empty());
    assert_eq!(carried, expected);
    assert!(carried
        .iter()
        .all(|row| row.2 == "staff-1" && row.4 == "session-3"));
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn each_of_the_seven_writes_commits_exactly_one_audit_event_without_content() {
    let store = store("knowledge_admin_acceptance_audit");
    let seen = std::cell::Cell::new(0usize);
    let expect = |event: &str, target: &str, revision: Option<u64>| {
        let rows = audits(&store);
        assert_eq!(
            rows.len(),
            seen.get() + 1,
            "exactly one new event for {event}"
        );
        seen.set(rows.len());
        let (event_type, actor, release, metadata) = rows.last().unwrap().clone();
        assert_eq!(event_type, format!("knowledge.release.{event}"));
        assert!(actor == "staff-1" || actor == "owner-1");
        assert_eq!(release, target);
        let metadata: serde_json::Value = serde_json::from_str(&metadata).unwrap();
        let keys: Vec<&String> = metadata.as_object().unwrap().keys().collect();
        assert!(keys
            .iter()
            .all(|key| *key == "release_id" || *key == "revision"));
        assert_eq!(metadata["release_id"], target);
        match revision {
            Some(value) => assert_eq!(metadata["revision"], value),
            None => assert!(metadata["revision"].is_null()),
        }
    };
    block_on(store.upload(&staff(), &rid("a"), launch("a", 8, 7), None, None)).unwrap();
    expect("upload", "a", Some(1));
    block_on(store.submit(&staff(), &rid("a"), 1)).unwrap();
    expect("submit", "a", Some(2));
    confirm_all_except(&store, "a", 2, None);
    expect("confirm", "a", Some(2));
    let a = block_on(store.publish(&owner(), &rid("a"), 2, none())).unwrap();
    expect("publish", "a", Some(2));
    block_on(store.upload(&staff(), &rid("b"), launch("b", 8, 6), None, Some(rid("a")))).unwrap();
    expect("upload", "b", Some(1));
    block_on(store.submit(&staff(), &rid("b"), 1)).unwrap();
    expect("submit", "b", Some(2));
    block_on(store.reopen(&staff(), &rid("b"), 2)).unwrap();
    expect("reopen", "b", Some(3));
    block_on(store.delete_draft(&staff(), &rid("b"), 3)).unwrap();
    expect("delete", "b", None);
    let b = publish_new(&store, "c", &a);
    seen.set(audits(&store).len());
    block_on(store.rollback(&owner(), &rid("a"), b.clone())).unwrap();
    expect("rollback", "a", Some(2));
    let all = audits(&store);
    assert!(all.iter().all(|row| !row.3.contains("Synthetic")));
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-knowledge-admin"]
fn a_failed_audit_insert_leaves_no_trace_of_any_write() {
    let store = store("knowledge_admin_acceptance_forced_failure");
    let a = publish_new(&store, "a", &none());
    let b = publish_new(&store, "b", &a);
    ready_in_review(&store, "r", &launch("r", 8, 7));
    block_on(store.upload(&staff(), &rid("d"), rules_release("d", 4), None, None)).unwrap();
    store.sql().db.query(
        "CREATE TRIGGER force_audit_failure BEFORE INSERT ON audit_events BEGIN SELECT RAISE(ABORT, 'forced audit failure'); END",
    );
    let before = tables(&store);
    let forced = |result: Result<String, KnowledgeError>, what: &str| match result {
        Err(KnowledgeError::Infra(error)) => {
            assert_eq!(error.code, "SERVICE_UNAVAILABLE", "{what}");
            let detail = error.internal_detail.unwrap_or_default();
            assert!(detail.contains("forced audit failure"), "{what}: {detail}")
        }
        other => panic!("{what}: expected Infra SERVICE_UNAVAILABLE, got {other:?}"),
    };
    let debug = |value: &dyn std::fmt::Debug| format!("{value:?}");
    forced(
        block_on(store.upload(&staff(), &rid("x"), rules_release("x", 4), None, None))
            .map(|v| debug(&v)),
        "upload new",
    );
    forced(
        block_on(store.upload(&staff(), &rid("d"), rules_release("d", 5), Some(1), None))
            .map(|v| debug(&v)),
        "upload replace",
    );
    forced(
        block_on(store.delete_draft(&staff(), &rid("d"), 1)).map(|v| debug(&v)),
        "delete",
    );
    forced(
        block_on(store.submit(&staff(), &rid("d"), 1)).map(|v| debug(&v)),
        "submit",
    );
    forced(
        block_on(store.reopen(&staff(), &rid("r"), 2)).map(|v| debug(&v)),
        "reopen",
    );
    forced(
        block_on(store.confirm(
            &staff(),
            &rid("r"),
            2,
            vec![ConfirmSelection::Group(ConfirmGroup::Rules)],
            "session-4".to_string(),
        ))
        .map(|v| debug(&v)),
        "confirm",
    );
    forced(
        block_on(store.publish(&owner(), &rid("r"), 2, b.clone())).map(|v| debug(&v)),
        "publish",
    );
    forced(
        block_on(store.rollback(&owner(), &rid("a"), b.clone())).map(|v| debug(&v)),
        "rollback",
    );
    assert_eq!(tables(&store), before);
}
