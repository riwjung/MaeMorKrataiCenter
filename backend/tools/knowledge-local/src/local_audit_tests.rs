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
