use crate::support::{block_on, rid, staff, store, Store};
use backend_admin::{
    knowledge::{
        store::KnowledgeAdminStore,
        upload_api::{StartUpload, UploadJobs, UploadState, UploadStatus},
    },
    master_data::write::WriteCtx,
};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering;

fn start_input(id: &str, raw: &[u8]) -> StartUpload {
    StartUpload {
        idempotency_key: format!("{id}-request"),
        release_id: rid(id),
        payload_bytes: raw.len(),
        sha256: Sha256::digest(raw).into(),
        expected_revision: None,
        source: None,
    }
}

async fn deliver(store: &Store, ctx: &WriteCtx, mut job: UploadStatus, raw: &[u8]) -> UploadStatus {
    for (index, bytes) in raw.chunks(job.part_bytes).enumerate() {
        job = store
            .put_part(ctx, &job.upload_id, index, bytes.to_vec())
            .await
            .unwrap();
    }
    store.seal(ctx, &job.upload_id).await.unwrap()
}

async fn terminal_validation(
    store: &Store,
    ctx: &WriteCtx,
    mut status: UploadStatus,
) -> UploadStatus {
    for _ in 0..24 {
        if status.state != UploadState::Validating {
            return status;
        }
        status = store
            .advance(ctx, &status.upload_id, status.checkpoint)
            .await
            .unwrap();
    }
    panic!("upload did not finish validation: {status:?}")
}

#[test]
#[ignore = "needs pinned Wrangler and local D1"]
fn upload_jobs_validate_forward_refs_and_publish_one_draft_receipt() {
    let store = store("knowledge_upload_service_complete");
    let db = &store.sql().db;
    db.query("INSERT INTO users VALUES ('staff-1','staff@example.test','hash','admin',1,0,0),('other','other@example.test','hash','owner',1,0,0)");
    let ctx = staff();
    let mut raw = br#"{"schema_version":1,"release_id":"new","base_rows":[{"texts":[{"status_key":"single","meaning":"#.to_vec();
    raw.resize(8190, b' ');
    raw.extend_from_slice(r#""ไพ่ 🌙"}],"card_key":"a","category":"love","score":5}],"overrides":[{"card_key":"a","category":"love","intent":"outcome","score":8}],"verdicts":[{"category":"love","intent":"outcome","level":2,"text":"ลองพิจารณา"}],"statuses":[{"status_key":"single","label":"โสด"}],"cards":[{"card_key":"a","display_name":"ไพ่"}],"contexts":[{"category":"love","intent":"outcome","mode":"verdict"}]}"#.as_bytes());
    let input = start_input("new", &raw);
    block_on(async {
        let job = store.start(&ctx, input.clone()).await.unwrap();
        assert_eq!(store.start(&ctx, input).await.unwrap(), job);
        assert_eq!(
            store
                .start(&ctx, start_input("blocked", &raw))
                .await
                .unwrap_err()
                .status,
            409
        );
        let other = WriteCtx::new("other", "req-other", ctx.now_secs);
        assert_eq!(
            store.get(&other, &job.upload_id).await.unwrap_err().status,
            404
        );
        assert_eq!(
            store.seal(&ctx, &job.upload_id).await.unwrap_err().status,
            409
        );

        let status = deliver(&store, &ctx, job, &raw).await;
        let before = store.sql().batches.load(Ordering::Relaxed);
        let first = store
            .advance(&ctx, &status.upload_id, status.checkpoint)
            .await
            .unwrap();
        assert_eq!(store.sql().batches.load(Ordering::Relaxed) - before, 2);
        assert_eq!(
            store
                .advance(&ctx, &status.upload_id, status.checkpoint)
                .await
                .unwrap(),
            first
        );
        let verified = terminal_validation(&store, &ctx, first).await;
        assert_eq!(verified.state, UploadState::Verified);
        assert_eq!(db.count("knowledge_releases"), 0);
        assert_eq!(db.count("audit_events"), 0);

        let done = store
            .advance(&ctx, &verified.upload_id, verified.checkpoint)
            .await
            .unwrap();
        assert_eq!(done.state, UploadState::Committed);
        assert_eq!(done.committed_revision, Some(1));
        assert_eq!(
            store
                .advance(&ctx, &verified.upload_id, verified.checkpoint)
                .await
                .unwrap(),
            done
        );
        assert_eq!(
            store
                .put_part(&ctx, &verified.upload_id, 0, raw[..8192].to_vec())
                .await
                .unwrap(),
            done
        );
        let content = store.read_content(&rid("new")).await.unwrap();
        assert_eq!(content.bytes, raw);
        assert_eq!(db.count("knowledge_releases"), 1);
        assert_eq!(db.count("audit_events"), 1);

        let future = WriteCtx::new("staff-1", "req-later", job_expiry(&ctx));
        assert_eq!(
            store
                .get(&future, &done.upload_id)
                .await
                .unwrap_err()
                .status,
            404
        );
        store
            .start(&future, start_input("later", b"{}"))
            .await
            .unwrap();
        assert_eq!(db.count("knowledge_upload_parts"), 0);
        assert_eq!(db.count("knowledge_upload_jobs"), 1);
        assert_eq!(db.count("knowledge_releases"), 1);
        assert_eq!(db.count("audit_events"), 1);
    });
}

fn job_expiry(ctx: &WriteCtx) -> u64 {
    ctx.now_secs + 86_400
}

#[test]
#[ignore = "needs pinned Wrangler and local D1"]
fn upload_jobs_invalid_references_and_wrong_digest_never_create_drafts() {
    let store = store("knowledge_upload_service_invalid");
    let db = &store.sql().db;
    db.query("INSERT INTO users VALUES ('staff-1','staff@example.test','hash','admin',1,0,0)");
    let ctx = staff();
    block_on(async {
        let raw = br#"{"schema_version":1,"release_id":"ref","base_rows":[{"card_key":"missing","category":"work","score":2}]}"#;
        let job = store.start(&ctx, start_input("ref", raw)).await.unwrap();
        let status = deliver(&store, &ctx, job, raw).await;
        let failed = terminal_validation(&store, &ctx, status).await;
        assert_eq!(failed.state, UploadState::Failed);
        assert_eq!(failed.diagnostics[0].code, "invalid_reference");
        assert_eq!(failed.diagnostics[0].field, "card_key");

        let raw = br#"{"schema_version":1,"release_id":"digest"}"#;
        let mut input = start_input("digest", raw);
        input.sha256 = [0; 32];
        let job = store.start(&ctx, input).await.unwrap();
        let status = deliver(&store, &ctx, job, raw).await;
        let failed = terminal_validation(&store, &ctx, status).await;
        assert_eq!(failed.state, UploadState::Failed);
        assert_eq!(failed.diagnostics[0].field, "sha256");
        assert_eq!(db.count("knowledge_releases"), 0);
        assert_eq!(db.count("audit_events"), 0);
    });
}

#[test]
#[ignore = "needs pinned Wrangler and local D1"]
fn upload_duplicate_identity_within_and_across_pages_never_advances_the_failed_page() {
    let store = store("knowledge_upload_duplicate_pages");
    let db = &store.sql().db;
    db.query("INSERT INTO users VALUES ('staff-1','staff@example.test','hash','admin',1,0,0)");
    let ctx = staff();
    block_on(async {
        for (id, keys, saved) in [
            ("same", vec!["a", "a"], 0),
            ("later", vec!["a", "b", "c", "d", "e", "a"], 4),
        ] {
            let cards = keys
                .into_iter()
                .map(|key| serde_json::json!({"card_key":key}))
                .collect::<Vec<_>>();
            let raw = serde_json::to_vec(
                &serde_json::json!({"schema_version":1,"release_id":id,"cards":cards}),
            )
            .unwrap();
            let job = store.start(&ctx, start_input(id, &raw)).await.unwrap();
            let sealed = deliver(&store, &ctx, job, &raw).await;
            let failed = terminal_validation(&store, &ctx, sealed).await;
            assert_eq!(failed.state, UploadState::Failed);
            assert_eq!(failed.diagnostics[0].code, "duplicate_key");
            assert_eq!(db.count("knowledge_upload_identities"), saved);
        }
        assert_eq!(db.count("knowledge_releases"), 0);
        assert_eq!(db.count("audit_events"), 0);
    });
}
