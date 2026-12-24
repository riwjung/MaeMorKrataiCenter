//! SPEC-003c p5 owner reading statements on a real local D1 (SQLite through `npx wrangler`,
//! `tools/d1-local`). Every test is ignored in `cargo test`; run them with
//! `make test-d1-readings-admin`. Statements are rendered as SQL literals and run as one
//! script, which rolls back as a whole like a D1 batch (see `admin/tests/d1_write/support.rs`).
//! Each test uses its own database name, so the state directories never collide.

use backend_admin::adapters::d1_master_data::stmt::SqlStmt;
use backend_admin::knowledge::reading_model::{Cursor, ReadingFilter, ReadingPage};
use backend_admin::knowledge::reading_sql::{
    list_stmt, parse_list, parse_trace, trace_stmts, READING_TTL_SECS,
};
use backend_admin::master_data::write::WriteCtx;
use backend_engine_a::reading_records::split_stage;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use d1_local::{D1Local, Row};

const NOW: u64 = 1_800_000_000;
const SELECTION: &str =
    r#"{"category":"work","question_type":"outcome","relationship_status":null}"#;
const BASELINE_READY: &str = r#"{"cards":[{"card_key":"fool","position":"past","display_name":"The Fool"},{"card_key":"magician","position":"present","display_name":"The Magician"},{"card_key":"star","position":"future","display_name":"The Star"}],"result":{"state":"ready","blocks":["one","two","three"]}}"#;
const BASELINE_NEEDS_OWNER: &str = r#"{"cards":[{"card_key":"fool","position":"past","display_name":"The Fool"},{"card_key":"magician","position":"present","display_name":"The Magician"},{"card_key":"star","position":"future","display_name":"The Star"}],"result":{"state":"needs_owner"}}"#;
const EXPANSION_READY: &str = r#"{"card":{"card_key":"moon","position":"expansion","display_name":"The Moon"},"result":{"state":"ready","blocks":["four"]},"advice_target":"future"}"#;
const EXPANSION_NEEDS_OWNER: &str = r#"{"card":{"card_key":"moon","position":"expansion","display_name":"The Moon"},"result":{"state":"needs_owner"},"advice_target":null}"#;
const TRACE: &str = r#"{"scores":[3,2,4],"row_keys":["base_rows/fool/work","base_rows/magician/work","base_rows/star/work"],"role":null,"weights":{"numerators":[1,1,1],"denominator":3},"verdict":{"total_numerator":9,"total_denominator":3,"rounded_hundredths":300,"level":3,"level_before_turn":null},"diagnostics":[]}"#;
const MARKER: &str = "ZZMARKER";
const ALL: ReadingFilter = ReadingFilter {
    needs_owner_only: false,
};
const NEEDS_OWNER: ReadingFilter = ReadingFilter {
    needs_owner_only: true,
};

fn lit(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

fn reading_id(n: u64) -> String {
    let mut bytes = [0u8; 16];
    bytes[8..].copy_from_slice(&n.to_be_bytes());
    URL_SAFE_NO_PAD.encode(bytes)
}

/// A migrated database with one published release `rel-a`.
fn db(name: &str) -> D1Local {
    let db = D1Local::migrated(name);
    db.query(
        "INSERT INTO knowledge_releases (release_id, state, revision, evidence_generation, \
         payload_bytes, payload_digest) VALUES ('rel-a', 'published', 1, 0, 1, randomblob(32))",
    );
    db
}

/// The rows the client Worker's start and expansion batches leave for reading `n`, started at
/// `started_at`. `secrets` overrides the intake ID (22 chars) and verifier (43 chars).
fn seed_sql(
    n: u64,
    started_at: u64,
    baseline: &str,
    expansion: Option<&str>,
    secrets: Option<(&str, &str)>,
) -> String {
    let id = reading_id(n);
    let intake = format!("{:A>22}", format!("i{n}"));
    let verifier = format!("{:B>43}", format!("v{n}"));
    let (intake, verifier) = secrets.unwrap_or((&intake, &verifier));
    let (baseline_manifest, baseline_parts) = split_stage(baseline);
    let expansion_split = expansion.map(split_stage);
    let expansion_manifest = expansion_split
        .as_ref()
        .map(|(manifest, _)| lit(&serde_json::to_string(manifest).unwrap()))
        .unwrap_or_else(|| "NULL".to_string());
    let mut sql = vec![format!(
        "INSERT INTO reading_sessions (reading_id, intake_id, verifier, release_id, \
         selection_json, baseline_json, expansion_json, started_at, expires_at) \
         VALUES ({}, {}, {}, 'rel-a', {}, {}, {}, {started_at}, {})",
        lit(&id),
        lit(intake),
        lit(verifier),
        lit(SELECTION),
        lit(&serde_json::to_string(&baseline_manifest).unwrap()),
        expansion_manifest,
        started_at + READING_TTL_SECS,
    )];
    let mut stages = vec![(1, baseline_parts)];
    if let Some((_, parts)) = &expansion_split {
        stages.push((2, parts.clone()));
    }
    for (stage, parts) in stages {
        for (part, text) in parts.iter().enumerate() {
            sql.push(format!(
                "INSERT INTO reading_stage_parts (reading_id, stage, part, text) \
                 VALUES ({}, {stage}, {part}, {})",
                lit(&id),
                lit(text)
            ));
        }
        sql.push(format!(
            "INSERT INTO reading_traces (reading_id, stage, trace_json) VALUES ({}, {stage}, {})",
            lit(&id),
            lit(TRACE)
        ));
    }
    sql.join(";\n") + ";"
}

/// Seeds through a SQL file, not `--command`: 120 readings with traces exceed Linux's
/// 128 KiB limit for one process argument (`Argument list too long` on CI).
fn seed(db: &D1Local, sql: &[String]) {
    let path = db.state_dir().join("seed.sql");
    std::fs::write(&path, sql.join("\n")).expect("write seed SQL");
    db.exec_file(&path)
        .unwrap_or_else(|e| panic!("seed failed: {e}"));
}

fn row_json(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| row["row_json"].as_str().expect("TEXT row_json").to_string())
        .collect()
}

fn run(db: &D1Local, stmts: &[SqlStmt]) -> Result<Vec<Vec<String>>, String> {
    let script: Vec<String> = stmts
        .iter()
        .map(|stmt| format!("{};", stmt.to_literal_sql()))
        .collect();
    db.exec(&script.join("\n"))
        .map(|sets| sets.iter().map(|rows| row_json(rows)).collect())
}

fn list(db: &D1Local, filter: ReadingFilter, page: Option<&ReadingPage>) -> ReadingPage {
    let cursor = page.and_then(|page| page.next.as_ref());
    let sets = run(db, &[list_stmt(filter, cursor, Some(NOW))]).expect("list statement");
    parse_list(&sets[0]).expect("list rows decode")
}

fn ctx() -> WriteCtx {
    WriteCtx::new("u-owner", "req-d1", NOW)
}

fn audit_rows(db: &D1Local) -> Vec<Row> {
    db.query("SELECT * FROM audit_events ORDER BY rowid")
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-readings-admin"]
fn scenario_30_pages_of_50_50_20_newest_first_on_d1() {
    let db = db("admin_readings_paging");
    let sql: Vec<String> = (1..=120)
        .map(|n| seed_sql(n, NOW - 5000 + n, BASELINE_READY, None, None))
        .collect();
    seed(&db, &sql);
    let first = list(&db, ALL, None);
    let second = list(&db, ALL, Some(&first));
    let third = list(&db, ALL, Some(&second));
    assert_eq!(
        [
            first.readings.len(),
            second.readings.len(),
            third.readings.len()
        ],
        [50, 50, 20]
    );
    assert!(first.next.is_some() && second.next.is_some() && third.next.is_none());
    let started: Vec<u64> = [&first, &second, &third]
        .iter()
        .flat_map(|page| page.readings.iter().map(|entry| entry.started_at))
        .collect();
    let expected: Vec<u64> = (1..=120).rev().map(|n| NOW - 5000 + n).collect();
    assert_eq!(started, expected);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-readings-admin"]
fn equal_start_times_page_by_reading_id_without_gaps() {
    let db = db("admin_readings_ties");
    let sql: Vec<String> = (1..=60)
        .map(|n| seed_sql(n, NOW - 100, BASELINE_READY, None, None))
        .collect();
    seed(&db, &sql);
    let first = list(&db, ALL, None);
    let second = list(&db, ALL, Some(&first));
    let ids: Vec<String> = first
        .readings
        .iter()
        .chain(&second.readings)
        .map(|entry| entry.reading_id.clone())
        .collect();
    let mut expected: Vec<String> = (1..=60).map(reading_id).collect();
    expected.sort();
    expected.reverse();
    assert_eq!(ids, expected);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-readings-admin"]
fn scenario_31_needs_owner_filter_on_d1_survives_long_and_malformed_parts() {
    let db = db("admin_readings_filter");
    let long_blocks: Vec<String> = (0..3).map(|i| format!("{i}{}", "ก".repeat(6000))).collect();
    let long_ready = BASELINE_READY.replace(
        r#"["one","two","three"]"#,
        &serde_json::to_string(&long_blocks).unwrap(),
    );
    assert!(split_stage(&long_ready).0.parts > 1, "fixture spans parts");
    let mut sql = vec![
        seed_sql(1, NOW - 50, BASELINE_READY, Some(EXPANSION_READY), None),
        seed_sql(2, NOW - 40, BASELINE_NEEDS_OWNER, None, None),
        seed_sql(3, NOW - 30, &long_ready, None, None),
        seed_sql(
            4,
            NOW - 20,
            BASELINE_READY,
            Some(EXPANSION_NEEDS_OWNER),
            None,
        ),
        seed_sql(5, NOW - 10, BASELINE_READY, None, None),
    ];
    // A part 0 that is not JSON must not abort the list query.
    sql.push(format!(
        "UPDATE reading_stage_parts SET text = '{{\"cards\":[' \
         WHERE reading_id = {} AND stage = 1 AND part = 0;",
        lit(&reading_id(5))
    ));
    seed(&db, &sql);
    let filtered = list(&db, NEEDS_OWNER, None);
    let ids: Vec<&str> = filtered
        .readings
        .iter()
        .map(|entry| entry.reading_id.as_str())
        .collect();
    assert_eq!(ids, vec![reading_id(4).as_str(), reading_id(2).as_str()]);
    assert!(filtered.readings.iter().all(|entry| entry.needs_owner));
    let flags: Vec<(bool, bool)> = list(&db, ALL, None)
        .readings
        .iter()
        .map(|entry| (entry.needs_owner, entry.fourth_card_drawn))
        .collect();
    assert_eq!(
        flags,
        vec![
            (false, false),
            (true, true),
            (false, false),
            (true, false),
            (false, true)
        ]
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-readings-admin"]
fn list_uses_the_existing_expiry_index_without_a_sort() {
    let db = db("admin_readings_plan");
    let cursor = Cursor {
        started_at: NOW,
        reading_id: reading_id(1),
    };
    let stmt = list_stmt(NEEDS_OWNER, Some(&cursor), Some(NOW));
    let plan = db.query(&format!("EXPLAIN QUERY PLAN {}", stmt.to_literal_sql()));
    let details: Vec<String> = plan
        .iter()
        .map(|row| row["detail"].as_str().unwrap_or_default().to_string())
        .collect();
    assert!(
        details
            .iter()
            .any(|detail| detail.contains("USING INDEX reading_sessions_expiry")),
        "{details:?}"
    );
    assert!(
        !details.iter().any(|detail| detail.contains("TEMP B-TREE")),
        "{details:?}"
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-readings-admin"]
fn scenario_34_trace_on_d1_returns_both_stages_and_one_audit_row() {
    let db = db("admin_readings_trace");
    seed(
        &db,
        &[seed_sql(
            7,
            NOW - 60,
            BASELINE_READY,
            Some(EXPANSION_NEEDS_OWNER),
            None,
        )],
    );
    let id = reading_id(7);
    let sets = run(&db, &trace_stmts(&ctx(), &id, "aud-trace-1")).expect("trace batch");
    let trace = parse_trace(&sets).expect("decodes").expect("found");
    assert_eq!(trace.stages.len(), 2);
    assert_eq!(trace.cards.len(), 4);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["id"], "aud-trace-1");
    assert_eq!(audit[0]["actor_user_id"], "u-owner");
    assert_eq!(audit[0]["event_type"], "knowledge.reading.trace_read");
    assert_eq!(audit[0]["target_id"], id.as_str());
    assert_eq!(
        audit[0]["metadata_json"],
        format!(r#"{{"reading_id":"{id}"}}"#)
    );
    assert_eq!(audit[0]["created_at"], NOW);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-readings-admin"]
fn scenario_35_session_secrets_never_leave_d1() {
    let db = db("admin_readings_privacy");
    let intake = format!("{MARKER}{}", "A".repeat(22 - MARKER.len()));
    let verifier = format!("{MARKER}{}", "B".repeat(43 - MARKER.len()));
    seed(
        &db,
        &[seed_sql(
            8,
            NOW - 60,
            BASELINE_READY,
            Some(EXPANSION_READY),
            Some((&intake, &verifier)),
        )],
    );
    let list_sets = run(&db, &[list_stmt(ALL, None, Some(NOW))]).unwrap();
    let trace_sets = run(&db, &trace_stmts(&ctx(), &reading_id(8), "aud-privacy")).unwrap();
    let trace = parse_trace(&trace_sets).unwrap().unwrap();
    for output in [
        format!("{list_sets:?}"),
        format!("{trace_sets:?}"),
        serde_json::to_string(&trace).unwrap(),
        format!("{:?}", audit_rows(&db)),
    ] {
        assert!(!output.contains(MARKER), "{output}");
    }
    // The reading table has no column that could hold a typed question (D39).
    let columns: Vec<String> = db
        .query("SELECT name FROM pragma_table_info('reading_sessions') ORDER BY cid")
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        columns,
        [
            "reading_id",
            "intake_id",
            "verifier",
            "release_id",
            "selection_json",
            "baseline_json",
            "expansion_json",
            "started_at",
            "expires_at"
        ]
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-readings-admin"]
fn scenario_36_missing_expired_and_deleted_readings_are_none_without_audit() {
    let db = db("admin_readings_gone");
    seed(
        &db,
        &[
            seed_sql(10, NOW - READING_TTL_SECS - 5, BASELINE_READY, None, None),
            seed_sql(11, NOW - 60, BASELINE_READY, None, None),
        ],
    );
    db.query(&format!(
        "DELETE FROM reading_sessions WHERE reading_id = {}",
        lit(&reading_id(11))
    ));
    assert_eq!(
        db.count("reading_stage_parts"),
        1,
        "the cascade removed the deleted reading's parts"
    );
    for (n, audit_id) in [(99, "aud-never"), (10, "aud-expired"), (11, "aud-deleted")] {
        let sets = run(&db, &trace_stmts(&ctx(), &reading_id(n), audit_id)).unwrap();
        assert!(parse_trace(&sets).unwrap().is_none(), "reading {n}");
    }
    assert!(audit_rows(&db).is_empty());
    assert!(list(&db, ALL, None).readings.is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-readings-admin"]
fn scenario_37_listing_on_d1_writes_no_audit_row() {
    let db = db("admin_readings_list_audit");
    seed(
        &db,
        &[seed_sql(12, NOW - 60, BASELINE_NEEDS_OWNER, None, None)],
    );
    list(&db, ALL, None);
    list(&db, NEEDS_OWNER, None);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-readings-admin"]
fn failed_audit_insert_returns_no_trace_and_leaves_no_row() {
    let db = db("admin_readings_audit_fail");
    seed(&db, &[seed_sql(13, NOW - 60, BASELINE_READY, None, None)]);
    db.query(
        "CREATE TRIGGER force_audit_failure BEFORE INSERT ON audit_events \
         BEGIN SELECT RAISE(ABORT, 'forced audit failure'); END",
    );
    let error = run(&db, &trace_stmts(&ctx(), &reading_id(13), "aud-fail")).unwrap_err();
    assert!(error.contains("forced audit failure"), "{error}");
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "requires local D1"]
fn quota_counts_pending_across_midnight_but_only_today_settled() {
    use backend_admin::knowledge::quota::{parse, statement};
    use sha2::{Digest, Sha256};
    let db = db("admin_ai_quota");
    let snapshot_at = |seconds: u64| {
        let sql = statement()
            .sql
            .replace("unixepoch()", &(20000 * 86400 + seconds).to_string());
        let rows = db.query(&sql);
        parse(&[rows[0]["row_json"].as_str().unwrap().to_owned()]).unwrap()
    };
    let snapshot = || snapshot_at(299);
    assert_eq!(snapshot().calls_available, 0);
    let policy=br#"{"version":"trial","mode":"typed","billing_evidence":{"max_billable_input_tokens":65536,"max_billable_neurons_per_million_tokens":21819,"additional_neurons_per_call":1,"verified_usage":null}}"#;
    let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(policy));
    let material = URL_SAFE_NO_PAD.encode(policy);
    db.exec(&format!("INSERT INTO reading_policy_versions(version,digest,material) VALUES('trial','{digest}','{material}');
    INSERT INTO reading_policy_activations(generation,version,catalog_json) VALUES(1,'trial','{{}}');
    INSERT INTO reading_clef_reservation SELECT printf('%036d',value),20000-1,1431,0 FROM json_each('[1,2,3,4,5]');
    INSERT INTO reading_clef_reservation VALUES(printf('%036d',6),20000-1,100,1);")).unwrap();
    let q = snapshot();
    assert_eq!((q.carried, q.remaining, q.calls_available), (7155, 845, 0));
    assert_eq!(q.per_call, Some(1431));
    assert!(!q.verified_usage);
    db.exec("UPDATE reading_clef_reservation SET settled=1 WHERE reservation_id=printf('%036d',1);
    UPDATE reading_clef_reservation SET utc_day=20000 WHERE reservation_id IN (printf('%036d',2),printf('%036d',6));").unwrap();
    let q = snapshot();
    assert_eq!(
        (
            q.pending_today,
            q.carried,
            q.settled_today,
            q.remaining,
            q.calls_available
        ),
        (1431, 4293, 100, 2176, 1)
    );
    assert_eq!((q.pending_count, q.settled_count), (4, 1));
    let q = snapshot_at(300);
    assert_eq!(
        (q.carried, q.pending_count, q.remaining, q.calls_available),
        (0, 1, 6469, 4)
    );
    assert!(parse(&["{}".into()]).is_err());
}

#[test]
#[ignore = "requires local D1"]
fn quota_reports_summary_holds_beside_the_clef_budget() {
    use backend_admin::knowledge::quota::{parse, statement};
    use sha2::{Digest, Sha256};
    let db = db("admin_ai_quota_summary");
    let day: u64 = 20000;
    let snapshot_at = |seconds: u64| {
        let sql = statement()
            .sql
            .replace("unixepoch()", &(day * 86400 + seconds).to_string());
        let rows = db.query(&sql);
        parse(&[rows[0]["row_json"].as_str().unwrap().to_owned()]).unwrap()
    };
    let s = snapshot_at(299).summary;
    assert_eq!((s.limit, s.per_call, s.remaining), (1500, 120, 1500));
    assert_eq!(s.calls_available, 0, "no policy: summaries cannot run");
    let seeds: Vec<String> = (1..=6)
        .map(|n| seed_sql(n, day * 86400 - 600, BASELINE_READY, None, None))
        .collect();
    seed(&db, &seeds);
    let policy = br#"{"version":"trial","mode":"typed","billing_evidence":null}"#;
    let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(policy));
    let material = URL_SAFE_NO_PAD.encode(policy);
    let id = |n| lit(&reading_id(n));
    db.exec(&format!(
        "INSERT INTO reading_policy_versions(version,digest,material) VALUES('trial','{digest}','{material}');
         INSERT INTO reading_policy_activations(generation,version,catalog_json) VALUES(1,'trial','{{}}');
         INSERT INTO reading_summary_reservation VALUES({},{day},57,1),({},{day},54,1),({},{day},120,0),
             ({},{},120,0),({},{},61,1),({},{},120,0);
         INSERT INTO reading_clef_reservation VALUES(printf('%036d',1),{day},1431,0);",
        id(1),
        id(2),
        id(3),
        id(4),
        day - 1,
        id(5),
        day - 1,
        id(6),
        day - 2,
    ))
    .unwrap();
    let q = snapshot_at(299);
    let s = &q.summary;
    // Yesterday's settled row and the two-day-old hold are out; yesterday's hold is carried.
    assert_eq!(
        (s.settled_today, s.pending_today, s.carried, s.remaining),
        (111, 120, 120, 1149)
    );
    assert_eq!(
        (s.settled_count, s.pending_count, s.calls_available),
        (2, 2, 9)
    );
    // The Clef budget is untouched by summary rows, and the reverse.
    assert_eq!(
        (q.pending_today, q.remaining, q.settled_count),
        (1431, 6569, 0)
    );
    let s = snapshot_at(300).summary;
    assert_eq!((s.carried, s.pending_count, s.remaining), (0, 1, 1269));
    let policy = br#"{"version":"pre","mode":"predefined_only","billing_evidence":null}"#;
    let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(policy));
    let material = URL_SAFE_NO_PAD.encode(policy);
    db.exec(&format!(
        "INSERT INTO reading_policy_versions(version,digest,material) VALUES('pre','{digest}','{material}');
         INSERT INTO reading_policy_activations(generation,version,catalog_json) VALUES(2,'pre','{{}}');"
    ))
    .unwrap();
    let s = snapshot_at(300).summary;
    assert_eq!(
        (s.remaining, s.calls_available),
        (1269, 0),
        "no typed questions, no proofs"
    );
    // A deleted reading takes its hold with it.
    db.exec(&format!(
        "DELETE FROM reading_sessions WHERE reading_id={};",
        id(3)
    ))
    .unwrap();
    assert_eq!(snapshot_at(300).summary.pending_count, 0);
}
