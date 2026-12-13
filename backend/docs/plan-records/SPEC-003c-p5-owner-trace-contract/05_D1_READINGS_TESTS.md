---
model: sonnet
effort: medium
reason: "Local-D1 acceptance tests for the reading SQL plus one Makefile target; test code compiled in a scratch copy, local D1 run left to the executor."
---

# Task 05: Reading SQL on local D1

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Needs Task 02 (`knowledge::reading_sql`, `D1Readings`) and p3's admin dependency on `backend-engine-a`. This task proves on real SQLite what the host tests cannot: the 50/50/20 keyset paging with ties, the `needs_owner` filter over long and malformed part rows, the plan uses `reading_sessions_expiry` with no sort, the trace batch commits exactly one audit row, `intake_id` and `verifier` never leave the store, gone readings write no audit, the list writes no audit, and a forced audit failure returns nothing.

Every test uses its own database name (`admin_readings_*`) through `D1Local::migrated`, so state directories never collide with other suites or planners. No fixed port, no Worker. No `[CLOUD]` target is added or changed.

## 1. Action Items
- [ ] Create `admin/tests/d1_readings.rs`.
- [ ] Run red (no Makefile target yet).
- [ ] Add the Makefile target.
- [ ] Run `make test-d1-readings-admin`; then the standards check.

## 2. Harness

`tools/d1-local` (`D1Local::migrated`, `exec`, `query`), the same harness as `admin/tests/d1_write/support.rs`. Statements are rendered with `SqlStmt::to_literal_sql()` and run as one script, which rolls back as a whole like a D1 batch.

## 3. Tests

### File: `admin/tests/d1_readings.rs` (new)
```rust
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

fn seed(db: &D1Local, sql: &[String]) {
    db.exec(&sql.join("\n"))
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
    let db = db("admin_readings_list-audit");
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
    let db = db("admin_readings_audit-fail");
    seed(&db, &[seed_sql(13, NOW - 60, BASELINE_READY, None, None)]);
    db.query(
        "CREATE TRIGGER force_audit_failure BEFORE INSERT ON audit_events \
         BEGIN SELECT RAISE(ABORT, 'forced audit failure'); END",
    );
    let error = run(&db, &trace_stmts(&ctx(), &reading_id(13), "aud-fail")).unwrap_err();
    assert!(error.contains("forced audit failure"), "{error}");
    assert!(audit_rows(&db).is_empty());
}
```

## 4. Red
```bash
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked -p backend-admin --test d1_readings
make test-d1-readings-admin
```
Expected: the first command compiles and reports `9 ignored`; the second fails with `make: *** No rule to make target `test-d1-readings-admin'.  Stop.`

## 5. Implementation

### Edit: `Makefile`

Directly after the `test-d1-knowledge-admin` block added by p3 (after its line `test-d1: test-d1-knowledge-admin`), add one blank line and:
```make
# Owner reading list and trace statements (SPEC-003c p5) on isolated local D1, one database per test.
.PHONY: test-d1-readings-admin
test-d1-readings-admin: ## Run the owner reading list and trace SQL against a real local D1 (SQLite)
	cargo test --locked -p backend-admin --test d1_readings -- --ignored --test-threads=1

test-d1: test-d1-readings-admin
```
The recipe line starts with a tab. If p3's block is not present yet, put the block directly after the `test-d1: test-d1-knowledge` line.

## 6. Green + Standards Check
```bash
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
make test-d1-readings-admin
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```
Expected: 9 passed. fmt and clippy are clean.

If `list_uses_the_existing_expiry_index_without_a_sort` fails because the pinned Wrangler refuses `EXPLAIN QUERY PLAN` (the query was checked only on stock SQLite 3.53 during planning), do not change the SQL: mark that one test `#[ignore = "wrangler d1 execute rejects EXPLAIN; plan checked in battleground 02"]`, keep the other 8 green, and report it as a deviation. If the plan shows `USE TEMP B-TREE FOR ORDER BY` instead, stop and report: the keyset depends on that index (battleground `02_READING_ADMIN_SQL`).
