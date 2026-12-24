use crate::support::{block_on, LocalSql};
use backend_admin::knowledge::sql::{KnowledgeSql, SqlFailure};
use backend_knowledge_store::upload_parts::{plan_part_append, plan_seal};
use backend_knowledge_store::upload_validation::{
    plan_record_step, read_record_progress, UploadValidation,
};
use sha2::{Digest, Sha256};

#[test]
#[ignore = "needs pinned Wrangler and local D1"]
fn upload_part_data_and_progress_commit_together() {
    let sql = LocalSql::migrated("knowledge_upload_parts_guard");
    sql.db
        .query("INSERT INTO users VALUES ('owner-1','owner@example.test','hash','owner',1,0,0)");
    sql.db.query(
        "INSERT INTO knowledge_upload_jobs
        (upload_id, actor_user_id, idempotency_key, release_id, payload_bytes, payload_digest,
            part_bytes, created_at, expires_at, state)
        VALUES ('job-1','owner-1','request-1','draft-1',5,zeroblob(32),4,100,200,'receiving')",
    );
    let append = |actor, now, index, bytes| {
        block_on(sql.batch(plan_part_append("job-1", actor, now, index, bytes)))
    };
    assert!(matches!(
        append("owner-2", 101, 0, b"abcd"),
        Err(SqlFailure::Rejected)
    ));
    assert!(matches!(
        append("owner-1", 200, 0, b"abcd"),
        Err(SqlFailure::Rejected)
    ));
    assert!(matches!(
        append("owner-1", 101, 0, b"abcdx"),
        Err(SqlFailure::Rejected)
    ));
    assert!(matches!(
        append("owner-1", 101, 1, b"x"),
        Err(SqlFailure::Rejected)
    ));
    assert_eq!(sql.db.count("knowledge_upload_parts"), 0);

    append("owner-1", 101, 0, b"abcd").unwrap();
    assert!(matches!(
        append("owner-1", 101, 0, b"ABCD"),
        Err(SqlFailure::Rejected)
    ));
    sql.db
        .query("UPDATE users SET role='user' WHERE id='owner-1'");
    assert!(matches!(
        append("owner-1", 101, 1, b"x"),
        Err(SqlFailure::Rejected)
    ));
    sql.db
        .query("UPDATE users SET role='admin' WHERE id='owner-1'");

    sql.db
        .query("INSERT INTO knowledge_upload_parts VALUES ('job-1',1,x'62')");
    assert!(append("owner-1", 101, 1, b"x").is_err());
    assert_eq!(
        sql.db.query("SELECT next_part FROM knowledge_upload_jobs")[0]["next_part"],
        1
    );
    sql.db
        .query("DELETE FROM knowledge_upload_parts WHERE part=1");
    append("owner-1", 101, 1, b"x").unwrap();

    let rows = sql
        .db
        .query("SELECT hex(payload) AS hex FROM knowledge_upload_parts ORDER BY part");
    assert_eq!(rows[0]["hex"], "61626364");
    assert_eq!(rows[1]["hex"], "78");
    assert_eq!(
        sql.db.query("SELECT next_part FROM knowledge_upload_jobs")[0]["next_part"],
        2
    );
    assert_eq!(sql.db.count("knowledge_write_guard"), 0);
    assert_eq!(sql.db.count("knowledge_releases"), 0);
    assert_eq!(sql.db.count("audit_events"), 0);
}

#[test]
#[ignore = "needs pinned Wrangler and local D1"]
fn only_complete_transfers_can_be_sealed_and_a_sealed_transfer_cannot_be_changed() {
    let sql = LocalSql::migrated("knowledge_upload_seal_guard");
    sql.db
        .query("INSERT INTO users VALUES ('owner-1','owner@example.test','hash','owner',1,0,0)");
    sql.db.query(
        "INSERT INTO knowledge_upload_jobs
        (upload_id, actor_user_id, idempotency_key, release_id, payload_bytes, payload_digest,
            part_bytes, created_at, expires_at, state)
        VALUES ('job-1','owner-1','request-1','draft-1',5,zeroblob(32),4,100,200,'receiving')",
    );
    let seal = |actor, now| block_on(sql.batch(plan_seal("job-1", actor, now)));
    assert!(matches!(seal("owner-1", 101), Err(SqlFailure::Rejected)));
    for (index, bytes) in [b"abcd".as_slice(), b"x".as_slice()]
        .into_iter()
        .enumerate()
    {
        block_on(sql.batch(plan_part_append("job-1", "owner-1", 101, index, bytes))).unwrap();
    }
    assert!(matches!(seal("owner-2", 101), Err(SqlFailure::Rejected)));
    assert!(matches!(seal("owner-1", 200), Err(SqlFailure::Rejected)));
    let slice = |actor, now, limit| {
        block_on(sql.batch(vec![read_record_progress("job-1", actor, now, limit, 0)]))
            .unwrap()
            .pop()
            .unwrap()
    };
    assert!(slice("owner-1", 101, 2).is_empty());
    seal("owner-1", 101).unwrap();
    assert!(slice("owner-2", 101, 2).is_empty());
    assert!(slice("owner-1", 200, 2).is_empty());
    let returned = |limit| {
        serde_json::from_str::<serde_json::Value>(&slice("owner-1", 101, limit)[0]).unwrap()
    };
    assert_eq!(returned(2)["payload"], "6162");
    sql.db
        .query("UPDATE knowledge_upload_jobs SET validation_offset=2 WHERE upload_id='job-1'");
    assert_eq!(returned(4)["payload"], "6364");
    sql.db
        .query("UPDATE knowledge_upload_jobs SET validation_offset=4 WHERE upload_id='job-1'");
    assert_eq!(returned(4)["payload"], "78");
    sql.db
        .query("UPDATE knowledge_upload_jobs SET validation_offset=5 WHERE upload_id='job-1'");
    assert_eq!(returned(4)["payload"], "");

    // The route will reconcile a retry from job state. The guarded mutation itself must run once.
    assert!(matches!(seal("owner-1", 101), Err(SqlFailure::Rejected)));
    assert!(matches!(
        block_on(sql.batch(plan_part_append("job-1", "owner-1", 101, 2, b"z"))),
        Err(SqlFailure::Rejected)
    ));
    let row = &sql
        .db
        .query("SELECT state, next_part, checkpoint FROM knowledge_upload_jobs")[0];
    assert_eq!(row["state"], "validating");
    assert_eq!(row["next_part"], 2);
    assert_eq!(row["checkpoint"], 0);
    assert_eq!(sql.db.count("knowledge_upload_parts"), 2);
    assert_eq!(sql.db.count("knowledge_releases"), 0);
    assert_eq!(sql.db.count("audit_events"), 0);
}

#[test]
#[ignore = "needs pinned Wrangler and local D1"]
fn upload_validation_saves_typed_records_and_checkpoint_as_one_guarded_change() {
    let sql = LocalSql::migrated("knowledge_upload_validation");
    sql.db
        .query("INSERT INTO users VALUES ('owner-1','owner@example.test','hash','owner',1,0,0)");
    let raw = r#"{"schema_version":1,"release_id":"draft-1","cards":[{"card_key":"test","display_name":"ไพ่ 🌙"}]}"#.as_bytes();
    let digest: [u8; 32] = Sha256::digest(raw).into();
    let digest_hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    sql.db.query(&format!(
        "INSERT INTO knowledge_upload_jobs
        (upload_id, actor_user_id, idempotency_key, release_id, payload_bytes, payload_digest,
            part_bytes, created_at, expires_at, state)
        VALUES ('job-1','owner-1','request-1','draft-1',{size},x'{digest_hex}',{size},100,200,'receiving')",
        size = raw.len(),
    ));
    block_on(sql.batch(plan_part_append("job-1", "owner-1", 101, 0, raw))).unwrap();
    block_on(sql.batch(plan_seal("job-1", "owner-1", 101))).unwrap();
    let read = |actor, now, checkpoint| {
        block_on(sql.batch(vec![read_record_progress(
            "job-1", actor, now, 16, checkpoint,
        )]))
        .unwrap()
        .remove(0)
    };
    let progress = |checkpoint| {
        serde_json::from_str::<serde_json::Value>(&read("owner-1", 101, checkpoint)[0]).unwrap()
    };
    assert!(progress(0)["saved"].is_null());
    let mut validation = UploadValidation::new(raw.len()).unwrap();
    let at = 55;
    let step = validation.advance(0, &raw[..at], 64).unwrap();
    let plan = |actor, now, checkpoint, state, step| {
        block_on(sql.batch(plan_record_step("job-1", actor, now, checkpoint, state, step).unwrap()))
    };
    assert!(matches!(
        plan("other", 101, 0, &validation, &step),
        Err(SqlFailure::Rejected)
    ));
    assert!(matches!(
        plan("owner-1", 200, 0, &validation, &step),
        Err(SqlFailure::Rejected)
    ));
    assert_eq!(sql.db.count("knowledge_upload_records"), 0);
    plan("owner-1", 101, 0, &validation, &step).unwrap();
    assert!(matches!(
        plan("owner-1", 101, 0, &validation, &step),
        Err(SqlFailure::Rejected)
    ));
    assert!(read("other", 101, 1).is_empty());
    assert!(read("owner-1", 200, 1).is_empty());
    assert_eq!(sql.db.count("knowledge_upload_records"), 2);

    assert!(read("owner-1", 101, 0).is_empty());
    let saved = progress(1);
    let saved_hex = saved["saved"].as_str().unwrap();
    let checkpoint: Vec<u8> = (0..saved_hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&saved_hex[i..i + 2], 16).unwrap())
        .collect();
    assert_eq!(saved["checkpoint"], 1);
    assert_eq!(saved["offset"], at);
    let mut validation = UploadValidation::resume(raw.len(), at, &checkpoint).unwrap();
    let step = validation.advance(at, &raw[at..], 64).unwrap();
    sql.db
        .query("INSERT INTO knowledge_upload_records (upload_id,section,record_index,text_index,ordinal,record_json) VALUES ('job-1','cards',0,-1,99,'{}')");
    assert!(plan("owner-1", 101, 1, &validation, &step).is_err());
    assert_eq!(progress(1), saved);
    sql.db
        .query("DELETE FROM knowledge_upload_records WHERE section = 'cards'");
    plan("owner-1", 101, 1, &validation, &step).unwrap();
    validation
        .finish(digest, &"draft-1".parse().unwrap())
        .unwrap();
    assert_eq!(progress(2)["checkpoint"], 2);
    assert_eq!(progress(2)["offset"], raw.len());
    assert_eq!(sql.db.query("SELECT json_extract(record_json, '$.display_name') AS name FROM knowledge_upload_records WHERE section = 'cards'")[0]["name"], "ไพ่ 🌙");
    assert_eq!(sql.db.count("knowledge_releases"), 0);
    assert_eq!(sql.db.count("audit_events"), 0);
}
