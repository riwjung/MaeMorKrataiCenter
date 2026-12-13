use super::support::{run, seed_release, LocalSql};
use backend_client::readings::store::{SqlReadingStore, StoreError};
use backend_engine_a::knowledge::{AnswerMode, Category, Intent};
use d1_local::D1Local;
use serde_json::json;
use std::sync::Arc;

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn published_read_uses_release_local_names_and_activation_generation() {
    run(async {
        let db = Arc::new(LocalSql(D1Local::migrated("reading_store_release")));
        let store = SqlReadingStore::new(db.clone());
        assert!(store.load_active().await.unwrap().is_none());
        let a = serde_json::to_vec(&json!({
            "schema_version": 1, "release_id": "a",
            "cards": [{"card_key": "retired", "display_name": "ชื่อเดิม"}],
            "statuses": [{"status_key": "single", "label": "คนโสด"}],
            "contexts": [{"category": "life", "intent": "direction", "mode": "advice"}]
        }))
        .unwrap();
        let b = serde_json::to_vec(&json!({
            "schema_version": 1, "release_id": "b",
            "cards": [{"card_key": "other", "display_name": "ชื่อใหม่"}],
            "statuses": [{"status_key": "new-status", "label": "สถานะใหม่"}],
        }))
        .unwrap();
        seed_release(&db.0, "a", "published", &a);
        seed_release(&db.0, "b", "published", &b);
        seed_release(
            &db.0,
            "draft",
            "draft",
            br#"{"schema_version":1,"release_id":"draft"}"#,
        );
        assert_eq!(
            store
                .load_published(&"draft".parse().unwrap())
                .await
                .unwrap_err(),
            StoreError::MissingRelease
        );
        db.0.exec("INSERT INTO knowledge_active VALUES (1,'a',1)")
            .unwrap();
        let first = store.load_active().await.unwrap().unwrap();
        let snapshot = &first.release.snapshot;
        assert_eq!(
            snapshot
                .card_keys()
                .map(|key| key.as_str())
                .collect::<Vec<_>>(),
            ["retired"]
        );
        assert_eq!(
            snapshot.card_name(&"retired".parse().unwrap()),
            Some("ชื่อเดิม")
        );
        assert_eq!(
            snapshot
                .status_options()
                .map(|(key, label)| (key.as_str(), label))
                .collect::<Vec<_>>(),
            [("single", "คนโสด")]
        );
        assert_eq!(
            snapshot
                .contexts()
                .map(|(key, mode)| (key.category, key.intent, mode))
                .collect::<Vec<_>>(),
            [(Category::Life, Intent::Direction, AnswerMode::Advice)]
        );
        db.0.exec("UPDATE knowledge_active SET release_id='b', generation=2")
            .unwrap();
        let active_b = store.load_active().await.unwrap().unwrap();
        assert!(active_b
            .release
            .snapshot
            .supports_status(&"new-status".parse().unwrap()));
        assert!(!snapshot.supports_status(&"new-status".parse().unwrap()));
        db.0.exec("UPDATE knowledge_active SET release_id='a', generation=3")
            .unwrap();
        let reloaded = SqlReadingStore::new(db.clone())
            .load_active()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(reloaded.release.digest, first.release.digest);
        assert_eq!(reloaded.generation, 3);
        assert_eq!(
            store
                .load_published(&"b".parse().unwrap())
                .await
                .unwrap()
                .snapshot
                .id()
                .as_str(),
            "b"
        );
    });
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn rejects_manifest_chunk_id_and_decoder_corruption() {
    run(async {
        let db = Arc::new(LocalSql(D1Local::migrated("reading_store_corruption")));
        let store = SqlReadingStore::new(db.clone());
        let good = br#"{"schema_version":1,"release_id":"wrong"}"#;
        seed_release(&db.0, "wrong", "published", good);
        seed_release(&db.0, "bad-id", "published", good);
        seed_release(&db.0, "bad-json", "published", b"not json");
        seed_release(&db.0, "extra", "published", good);
        seed_release(&db.0, "gap", "published", good);
        seed_release(&db.0, "short", "published", good);
        db.0.exec("UPDATE knowledge_releases SET payload_digest=zeroblob(32) WHERE release_id='wrong'; INSERT INTO knowledge_chunks VALUES ('extra',1,x'00'); UPDATE knowledge_chunks SET part=2 WHERE release_id='gap'; UPDATE knowledge_releases SET payload_bytes=payload_bytes+1 WHERE release_id='short';").unwrap();
        for id in ["bad-id", "bad-json", "wrong", "extra", "gap", "short"] {
            assert_eq!(
                store
                    .load_published(&id.parse().unwrap())
                    .await
                    .unwrap_err(),
                StoreError::Corrupt,
                "{id}"
            );
        }
        db.0.exec("INSERT INTO knowledge_active VALUES (1,'wrong',1)")
            .unwrap();
        assert_eq!(store.load_active().await.unwrap_err(), StoreError::Corrupt);
    });
}

#[test]
#[ignore = "needs local Wrangler and D1; run with make test-d1"]
fn full_sixty_four_chunk_page_round_trips_local_d1() {
    run(async {
        let db = Arc::new(LocalSql(D1Local::migrated("reading_store_full_page")));
        let mut payload = br#"{"schema_version":1,"release_id":"profile"}"#.to_vec();
        payload.resize(64 * 32_768, b' ');
        seed_release(&db.0, "profile", "published", &payload);
        db.0.exec("INSERT INTO knowledge_active VALUES (1,'profile',1)")
            .unwrap();
        let release = SqlReadingStore::new(db)
            .load_active()
            .await
            .unwrap()
            .unwrap();
        assert_eq!(release.release.snapshot.id().as_str(), "profile");
    });
}
