use crate::support::{block_on, rid, LocalSql};
use backend_admin::knowledge::sql::{KnowledgeSql, SqlFailure};
use backend_admin::knowledge::sql_store::SqlKnowledgeStore;
use backend_engine_a::knowledge::{parse_release_json, Evidence, FieldKey};
use backend_knowledge_store::upload_parts::TRANSFER_PART_MAX_BYTES;
use backend_knowledge_store::upload_promotion::plan_promotion;
use backend_knowledge_store::{
    evidence_inserts, plan_upload, AuditActor, Param, Stmt, CHUNK_BYTES,
};
use sha2::{Digest, Sha256};

const INSERT_VERIFIED: &str = "
INSERT INTO knowledge_upload_jobs (upload_id, actor_user_id, idempotency_key, release_id,
    payload_bytes, payload_digest, part_bytes, created_at, expires_at, state, next_part,
    checkpoint, validation_offset, semantic_phase)
VALUES (?1, 'owner-1', ?1, ?2, CAST(?3 AS INTEGER), ?4, 8192, 100, 200, 'verified',
    CAST(?5 AS INTEGER), 7, CAST(?3 AS INTEGER), 'done')";

const INSERT_PART: &str = "
INSERT INTO knowledge_upload_parts (upload_id, part, payload) VALUES (?1, CAST(?2 AS INTEGER), ?3)";

fn verified_job(sql: &LocalSql, job: &str, release: &str, bytes: &[u8]) {
    let job = Param::Text(job.to_owned());
    let header = Stmt::new(
        INSERT_VERIFIED,
        vec![
            job.clone(),
            Param::Text(release.to_owned()),
            Param::Int(bytes.len() as i64),
            Param::Blob(Sha256::digest(bytes).to_vec()),
            Param::Int(bytes.len().div_ceil(TRANSFER_PART_MAX_BYTES) as i64),
        ],
    );
    let parts = bytes
        .chunks(TRANSFER_PART_MAX_BYTES)
        .enumerate()
        .rev()
        .map(|(part, bytes)| {
            Stmt::new(
                INSERT_PART,
                vec![
                    job.clone(),
                    Param::Int(part as i64),
                    Param::Blob(bytes.to_vec()),
                ],
            )
        });
    block_on(sql.batch(std::iter::once(header).chain(parts).collect())).unwrap();
}

fn actor(id: &str) -> AuditActor {
    AuditActor {
        id: id.to_owned(),
        actor_user_id: "owner-1".to_owned(),
        created_at: 101,
    }
}

#[test]
#[ignore = "needs pinned Wrangler and local D1"]
fn promotion_copies_exact_bytes_only_once_and_rolls_back_on_audit_failure() {
    let sql = LocalSql::migrated("knowledge_upload_promotion_bytes");
    sql.db
        .query("INSERT INTO users VALUES ('owner-1','owner@example.test','hash','owner',1,0,0)");
    let mut fixture =
        br#"{"schema_version":1,"release_id":"whole","cards":[{"card_key":"a","display_name":"#
            .to_vec();
    fixture.resize(TRANSFER_PART_MAX_BYTES - 2, b' ');
    fixture.extend_from_slice("\"ไพ่ 🌙\"}]}".as_bytes());
    fixture.resize(CHUNK_BYTES * 2 + 17, b' ');
    parse_release_json(&fixture).unwrap();
    verified_job(&sql, "job-1", "whole", &fixture);

    let commit = |actor: &AuditActor| {
        block_on(sql.batch(plan_promotion("job-1", 7, &rid("whole"), 1, actor)))
    };
    let mut expired = actor("expired");
    expired.created_at = 200;
    assert!(matches!(commit(&expired), Err(SqlFailure::Rejected)));
    let mut foreign = actor("foreign");
    foreign.actor_user_id = "other-owner".into();
    assert!(matches!(commit(&foreign), Err(SqlFailure::Rejected)));

    sql.db
        .query("INSERT INTO audit_events VALUES ('conflict','owner-1','existing',NULL,'{}',100)");
    assert!(matches!(
        commit(&actor("conflict")),
        Err(SqlFailure::Unavailable(_))
    ));
    assert_eq!(sql.db.count("knowledge_releases"), 0);
    assert_eq!(sql.db.count("knowledge_chunks"), 0);
    let receipt = || {
        sql.db
            .query("SELECT state, checkpoint, committed_revision FROM knowledge_upload_jobs")
            .remove(0)
    };
    assert_eq!(receipt()["state"], "verified");

    commit(&actor("committed")).unwrap();
    assert!(matches!(commit(&actor("retry")), Err(SqlFailure::Rejected)));
    assert_eq!(receipt()["committed_revision"], 1);
    assert_eq!(receipt()["checkpoint"], 8);
    assert_eq!(receipt()["state"], "committed");
    assert_eq!(sql.db.count("knowledge_chunks"), 3);
    let chunks = sql.db.query("SELECT part, typeof(payload) AS kind, length(payload) AS bytes FROM knowledge_chunks ORDER BY part");
    assert_eq!(chunks[0]["bytes"], CHUNK_BYTES);
    assert_eq!(chunks[1]["bytes"], CHUNK_BYTES);
    assert_eq!(chunks[2]["bytes"], 17);
    assert!(chunks.iter().all(|chunk| chunk["kind"] == "blob"));
    let audit = sql.db.query("SELECT target_id, metadata_json FROM audit_events WHERE event_type='knowledge.release.upload'");
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["target_id"], "whole");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"release_id":"whole","revision":1}"#
    );

    let store = SqlKnowledgeStore::new(sql);
    let (release, _) = block_on(store.load(&rid("whole"))).unwrap();
    let digest: [u8; 32] = Sha256::digest(&fixture).into();
    assert_eq!(release.header.digest, digest);
    assert_eq!(release.bytes, fixture);
}

fn release(id: &str, changed: &str) -> Vec<u8> {
    format!(r#"{{"schema_version":1,"release_id":"{id}","cards":[{{"card_key":"a","display_name":"same"}},{{"card_key":"b","display_name":"{changed}"}}]}}"#).into_bytes()
}

fn digest_fields(bytes: &[u8]) -> Vec<(FieldKey, [u8; 32])> {
    let snapshot = parse_release_json(bytes).unwrap();
    ["cards/a", "cards/b"]
        .into_iter()
        .map(|record| {
            let field = FieldKey {
                record: record.to_owned(),
                field: "display_name".to_owned(),
            };
            let digest = snapshot.field_digest(&field).unwrap();
            (field, digest)
        })
        .collect()
}

fn index_fields(sql: &LocalSql, job: &str, bytes: &[u8]) {
    let inserts = digest_fields(bytes).into_iter().map(|(field, digest)| {
        Stmt::new(
            "INSERT INTO knowledge_upload_fields (upload_id, record, field, value_digest) VALUES (?1, ?2, ?3, ?4)",
            vec![Param::Text(job.to_owned()), Param::Text(field.record), Param::Text(field.field), Param::Blob(digest.to_vec())],
        )
    }).collect();
    block_on(sql.batch(inserts)).unwrap();
}

#[test]
#[ignore = "needs pinned Wrangler and local D1"]
fn promotion_checks_source_and_target_fingerprints_and_keeps_original_evidence() {
    let sql = LocalSql::migrated("knowledge_upload_promotion_evidence");
    sql.db
        .query("INSERT INTO users VALUES ('owner-1','owner@example.test','hash','owner',1,0,0)");
    let source_id = rid("source");
    let source = release("source", "old");
    let source_write = plan_upload(&source_id, &source, None, None, None, None).unwrap();
    block_on(sql.batch(source_write)).unwrap();
    let evidence: Vec<_> = digest_fields(&source)
        .into_iter()
        .map(|(field, value_digest)| Evidence {
            field,
            value_digest,
            actor_id: "reader-22".into(),
            confirmed_at_unix_ms: 90_000,
            review_ref: "original review".into(),
        })
        .collect();
    block_on(sql.batch(evidence_inserts(&source_id, &evidence))).unwrap();
    sql.db
        .query("UPDATE knowledge_releases SET evidence_generation=1 WHERE release_id='source'");

    let draft_id = rid("draft");
    let draft = release("draft", "changed");
    verified_job(&sql, "new-draft", "draft", &draft);
    index_fields(&sql, "new-draft", &draft);
    sql.db.query(
        "UPDATE knowledge_upload_jobs SET source_release_id='source', source_revision=1,
        source_digest=(SELECT payload_digest FROM knowledge_releases WHERE release_id='source'),
        source_evidence_generation=0 WHERE upload_id='new-draft'",
    );
    let create = || {
        block_on(sql.batch(plan_promotion(
            "new-draft",
            7,
            &draft_id,
            1,
            &actor("create"),
        )))
    };
    assert!(matches!(create(), Err(SqlFailure::Rejected)));
    sql.db.query(
        "UPDATE knowledge_upload_jobs SET source_evidence_generation=1 WHERE upload_id='new-draft'",
    );
    create().unwrap();
    let (reviewed_field, reviewed_digest) = digest_fields(&draft).into_iter().nth(1).unwrap();
    let reviewed = Evidence {
        field: reviewed_field,
        value_digest: reviewed_digest,
        actor_id: "reader-33".into(),
        confirmed_at_unix_ms: 100_000,
        review_ref: "draft review".into(),
    };
    block_on(sql.batch(evidence_inserts(&draft_id, &[reviewed]))).unwrap();
    sql.db
        .query("UPDATE knowledge_releases SET evidence_generation=2 WHERE release_id='draft'");

    let replacement = release("draft", "changed again");
    verified_job(&sql, "replace-draft", "draft", &replacement);
    index_fields(&sql, "replace-draft", &replacement);
    sql.db.query(
        "UPDATE knowledge_upload_jobs SET target_revision=1,
        target_digest=(SELECT payload_digest FROM knowledge_releases WHERE release_id='draft'),
        target_evidence_generation=1 WHERE upload_id='replace-draft'",
    );
    let replace = || {
        block_on(sql.batch(plan_promotion(
            "replace-draft",
            7,
            &draft_id,
            2,
            &actor("replace"),
        )))
    };
    assert!(matches!(replace(), Err(SqlFailure::Rejected)));
    sql.db.query("UPDATE knowledge_upload_jobs SET target_evidence_generation=2 WHERE upload_id='replace-draft'");
    replace().unwrap();

    let store = SqlKnowledgeStore::new(sql);
    let (draft, _) = block_on(store.load(&draft_id)).unwrap();
    assert_eq!(draft.header.revision, 2);
    assert_eq!(draft.header.evidence_generation, 3);
    assert_eq!(draft.evidence, &evidence[..1]);
    assert_eq!(draft.bytes, replacement);
    let (source, _) = block_on(store.load(&source_id)).unwrap();
    assert_eq!(source.header.revision, 1);
    assert_eq!(source.evidence, evidence);
}
