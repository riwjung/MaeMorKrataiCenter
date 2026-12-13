use super::*;
use crate::d1::{Db, Scratch};
use crate::{ReleaseState, Store};
use backend_engine_a::knowledge::{Diagnostic, DiagnosticCode, PublicationReport};
use backend_knowledge_store::stmt::Stmt;

fn diagnostic() -> Diagnostic {
    Diagnostic {
        code: DiagnosticCode::Unconfirmed,
        record: "rules".into(),
        field: "four_weights".into(),
    }
}

fn release_id(text: &str) -> ReleaseId {
    text.parse().unwrap()
}

#[test]
fn script_terminates_every_statement_once() {
    let batch = [
        Stmt {
            sql: "SELECT 1",
            params: Vec::new(),
        },
        Stmt {
            sql: "SELECT 2;",
            params: Vec::new(),
        },
    ];
    assert_eq!(crate::d1::script(&batch), "SELECT 1;\nSELECT 2;\n");
    assert_eq!(crate::d1::script(&[]), "");
}

#[test]
fn shared_errors_map_to_cli_errors() {
    let active = Active {
        release_id: Some(release_id("a")),
        generation: 3,
    };
    let stale_active = SharedError::StaleActive {
        active: active.clone(),
        current_revision: 4,
    };
    let report = PublicationReport {
        complete: 0,
        missing: 0,
        unconfirmed: 1,
        issues: vec![diagnostic()],
    };
    type Case = (SharedError, fn(&StoreError) -> bool);
    let cases: Vec<Case> = vec![
        (SharedError::MissingRelease, |e| {
            matches!(e, StoreError::MissingRelease)
        }),
        (SharedError::MissingSource, |e| {
            matches!(e, StoreError::MissingRelease)
        }),
        (SharedError::ReleaseIdMismatch, |e| {
            matches!(e, StoreError::ReleaseIdMismatch)
        }),
        (
            SharedError::InvalidKnowledge(vec![diagnostic()]),
            |e| matches!(e, StoreError::InvalidKnowledge(issues) if issues.len() == 1),
        ),
        (SharedError::StaleRevision { current: 7 }, |e| {
            matches!(e, StoreError::StaleRevision { current: 7 })
        }),
        (SharedError::WrongState(ReleaseState::Published), |e| {
            matches!(e, StoreError::WrongState(ReleaseState::Published))
        }),
        (SharedError::InvalidConfirmation, |e| {
            matches!(e, StoreError::InvalidConfirmation)
        }),
        (SharedError::UnconfirmableField, |e| {
            matches!(e, StoreError::UnconfirmableField)
        }),
        (
            SharedError::NotReady(report),
            |e| matches!(e, StoreError::NotReady(issues) if issues.len() == 1 && issues[0].field == "four_weights"),
        ),
        (SharedError::NeverPublished, |e| {
            matches!(e, StoreError::Database)
        }),
        (SharedError::Corrupt, |e| matches!(e, StoreError::Corrupt)),
    ];
    for (shared, expected) in cases {
        let label = format!("{shared:?}");
        assert!(expected(&StoreError::from(shared)), "{label}");
    }
    assert!(matches!(
        StoreError::from(stale_active),
        StoreError::StaleActive(value) if value == active
    ));
}

#[test]
fn local_actor_has_constant_user_and_unique_ids() {
    let first = local_actor().unwrap();
    let second = local_actor().unwrap();
    assert_ne!(first.id, second.id);
    assert!(first.id.starts_with("knowledge-local-"));
    assert_eq!(first.actor_user_id, LOCAL_ACTOR);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(first.created_at <= now && now - first.created_at < 60);
}

fn padded(id: &str, bytes: usize) -> Vec<u8> {
    let mut input = format!(
        r#"{{"schema_version":1,"release_id":"{id}","cards":[{{"card_key":"fixture","display_name":"Synthetic card"}}]}}"#
    )
    .into_bytes();
    input.resize(bytes, b' ');
    input
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn shared_read_statements_decode_releases_written_by_the_cli() {
    let scratch = Scratch::new().unwrap();
    let store = Store::open(&scratch.0).unwrap();
    // 97 parts of 32 KiB: two pages, because p1 reads at most 64 parts per page (`CHUNK_PAGE_PARTS`).
    let input = padded("paged", 96 * 32 * 1024 + 1);
    store.import(&input).unwrap();
    let id = release_id("paged");
    let db = Db::open(&scratch.0).unwrap();

    let (header, snapshot) = read_release(&db, &id).unwrap();
    assert_eq!(header.state, ReleaseState::Draft);
    assert_eq!(header.revision, 1);
    assert_eq!(header.evidence_generation, 0);
    assert_eq!(header.payload_bytes, input.len());
    assert_eq!(
        snapshot.canonical_json(),
        store.load(&id).unwrap().snapshot.canonical_json()
    );
    assert_eq!(read_header(&db, &id).unwrap().revision, 1);

    let (review_header, review_snapshot, evidence) = read_review(&db, &id).unwrap();
    assert_eq!(review_header.payload_bytes, input.len());
    assert_eq!(review_snapshot.id(), &id);
    assert!(evidence.is_empty());

    assert!(matches!(
        read_release(&db, &release_id("absent")),
        Err(StoreError::MissingRelease)
    ));
    assert!(matches!(
        read_header(&db, &release_id("absent")),
        Err(StoreError::MissingRelease)
    ));
    assert_eq!(
        read_active(&db).unwrap(),
        Active {
            release_id: None,
            generation: 0
        }
    );
}

#[test]
#[ignore = "needs pinned wrangler and local D1; run with make test-d1-knowledge"]
fn a_missing_chunk_page_is_corrupt() {
    let scratch = Scratch::new().unwrap();
    let store = Store::open(&scratch.0).unwrap();
    store.import(&padded("short", 3 * 32 * 1024)).unwrap();
    let db = Db::open(&scratch.0).unwrap();
    db.run("DELETE FROM knowledge_chunks WHERE release_id = 'short' AND part = 2;")
        .unwrap();
    assert!(matches!(
        read_release(&db, &release_id("short")),
        Err(StoreError::Corrupt)
    ));
    db.run("DELETE FROM knowledge_chunks WHERE release_id = 'short' AND part = 0;")
        .unwrap();
    assert!(matches!(
        read_release(&db, &release_id("short")),
        Err(StoreError::Corrupt)
    ));
}
