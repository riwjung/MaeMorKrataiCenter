---
model: sonnet
effort: medium
reason: "Complete test code supplied; runs the production statement builders and parsers on real local D1, needs wrangler."
---

# Task 05: Daily statements against real SQLite (`make test-d1-write`)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If the error is a p1 harness name or signature that differs from Cross-Plan Assumption A13, report that instead of editing p1 files.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Preflight: tasks 01 to 04 are merged. `cd admin && npx wrangler --version` works. `admin/tests/d1_write/main.rs` declares `mod support;` and `mod daily;`; `support.rs` exports `seeded_db`, `run_stmts`, `force_audit_failure`, `audit_rows`, `MASTER_TABLES` (A13). `seed/build/seed.sql` exists (`make seed-build`; `make test-d1-write` runs it).
- [ ] Replace `admin/tests/d1_write/daily.rs` with the file below
- [ ] Red by mutation, revert by hand, green, standards check

How it works (battleground `02-love-text-rows`):
- Each test creates an isolated local D1 under `backend/target/tmp/d1/<name>` with the real migrations and the real seed (through p1's `seeded_db`). It never touches `admin/.wrangler/state` or a remote database.
- Read statements and write plans are the production functions of `adapters::d1_master_data::daily`. The test renders each `SqlStmt` with its parameters as SQL literals (`render`, a token scan, not string replace, so a text that contains `?1` stays intact). `run_stmts` runs the plan as one SQL file, so a failing statement rolls everything back like a D1 batch. The plans are the anchored batches of p1: statement 2 is the audit row (`WHERE changes() = 1`), later statements are anchored on the audit id, so a missing entry writes nothing. Each plan gets an explicit audit id; plans that run in one database use different ids (`audit_events.id` is a primary key). `run_guarded` (the applied probe) is Worker-side and covered by p1's engine tests and p5's smoke run.
- Literal rendering is not byte-identical to binding through the Worker. The real Worker is covered by p5's `make smoke-admin-local`.
- The seed has `the-fool` (major arcana, the `complicated` daily text is a stored `NULL` row, 6 rows) and `ace-of-cups` (minor, six texts). Daily love-status order is single, crush, talking, partnered, ex_partner, complicated. Seed version is `daily-v1-draft-2026-10-20`.
- Time: 1_795_237_200 is 2026-11-21 12:00 in Bangkok. 1_795_193_999 and 1_795_194_000 are 23:59:59 on 2026-11-20 and 00:00:00 on 2026-11-21 in Bangkok. 1_798_736_399 and 1_798_736_400 are the same boundary at the end of 2026.

## 2. Harness
None beyond p1's `support.rs`. The helpers below are local to this file.

## 3. Tests

### File: `admin/tests/d1_write/daily.rs` (replace the whole file)
```rust
//! Real local D1 tests for the daily write statements (plan p4): the production read statements,
//! parsers and write plans run on SQLite with the real migrations and seed. Needs Node.js
//! (`npx wrangler`); run with `make test-d1-write`.

use super::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::daily::{
    entry_read_stmt, keys_read_stmt, meta_read_stmt, parse_entry, parse_keys, parse_meta,
    plan_create, plan_delete, plan_metadata, plan_update,
};
use backend_admin::adapters::d1_master_data::stmt::SqlStmt;
use backend_admin::master_data::daily_version::{bangkok_date, bump_version};
use backend_admin::master_data::model::{DailyCardWrite, DailyMetadata, DailyMetadataWrite};
use backend_admin::master_data::write::WriteCtx;
use d1_local::{D1Local, Row};
use serde_json::{json, Value};

const NOON: u64 = 1_795_237_200;
const FOOL_ROW: &str = "SELECT * FROM daily_cards WHERE card_id = 'the-fool'";

fn ctx_at(secs: u64) -> WriteCtx {
    WriteCtx {
        actor_user_id: "admin-1".to_string(),
        request_id: "req-1".to_string(),
        now_secs: secs,
        today: bangkok_date(secs),
    }
}

/// Renders a statement with its parameters as SQL literals (a token scan over `?N`).
fn render(stmt: &SqlStmt) -> String {
    let mut out = String::new();
    let mut chars = stmt.sql.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '?' {
            out.push(c);
            continue;
        }
        let mut digits = String::new();
        while let Some(d) = chars.peek().filter(|d| d.is_ascii_digit()) {
            digits.push(*d);
            chars.next();
        }
        let number: usize = digits.parse().expect("a numbered parameter");
        out.push_str(&stmt.params[number - 1].to_sql_literal());
    }
    out
}

fn row_json_of(db: &D1Local, stmt: &SqlStmt) -> Vec<String> {
    db.query(&render(stmt))
        .iter()
        .map(|row| {
            row["row_json"]
                .as_str()
                .unwrap_or_else(|| panic!("row without TEXT row_json: {row:?}"))
                .to_string()
        })
        .collect()
}

fn read_keys(db: &D1Local) -> Vec<String> {
    parse_keys(&row_json_of(db, &keys_read_stmt())).expect("love status rows parse")
}

fn read_entry(db: &D1Local, id: &str) -> Option<DailyCardWrite> {
    parse_entry(&row_json_of(db, &entry_read_stmt(id))).expect("entry row parses")
}

fn read_meta(db: &D1Local) -> DailyMetadata {
    parse_meta(&row_json_of(db, &meta_read_stmt()))
        .expect("meta row parses")
        .expect("the seed has a daily_meta row")
}

fn snapshot(db: &D1Local) -> Vec<Vec<Row>> {
    db.snapshot(&MASTER_TABLES)
}

fn text_rows(db: &D1Local, id: &str) -> Vec<Row> {
    db.query(&format!(
        "SELECT love_status, text FROM daily_love_texts WHERE card_id = '{id}' ORDER BY love_status"
    ))
}

fn audit_json(rows: &[Row], event_type: &str) -> Value {
    let row = rows
        .iter()
        .find(|row| row["event_type"].as_str() == Some(event_type))
        .unwrap_or_else(|| panic!("no {event_type} audit row"));
    serde_json::from_str(row["metadata_json"].as_str().expect("metadata_json is TEXT"))
        .expect("metadata_json is JSON")
}

fn metadata_write(meta: &DailyMetadata) -> DailyMetadataWrite {
    serde_json::from_value(json!({
        "schema_version": meta.schema_version,
        "status": meta.status,
        "scope": meta.scope,
        "auto_fallback_to_general_or_spread": meta.auto_fallback_to_general_or_spread
    }))
    .unwrap()
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn read_statements_parse_on_real_sqlite() {
    let db = seeded_db("d1_write_daily_read");
    let fool = read_entry(&db, "the-fool").expect("the-fool has a daily entry");
    assert_eq!(fool.arcana, "major");
    assert!(!fool.approved_for_web);
    assert_eq!(fool.content.love_by_status.get("complicated"), Some(&None));
    assert!(matches!(
        fool.content.love_by_status.get("single"),
        Some(Some(_))
    ));
    let ace = read_entry(&db, "ace-of-cups").expect("ace-of-cups has a daily entry");
    assert!(ace.content.love_by_status.values().all(Option::is_some));
    assert_eq!(ace.variants.summary_theme, None);
    assert!(read_entry(&db, "x-card").is_none());
    assert_eq!(
        read_keys(&db),
        vec!["single", "crush", "talking", "partnered", "ex_partner", "complicated"]
    );
    let meta = read_meta(&db);
    assert_eq!(meta.version, "daily-v1-draft-2026-10-20");
    assert_eq!(meta.updated, "2026-10-20");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_unchanged_put_clears_null_rows_and_audits_an_empty_field_list() {
    let db = seeded_db("d1_write_daily_unchanged");
    let keys = read_keys(&db);
    let fool = read_entry(&db, "the-fool").unwrap();
    let row_before = db.query(FOOL_ROW);
    assert_eq!(text_rows(&db, "the-fool").len(), 6);

    let plan = plan_update(&ctx_at(NOON), &fool, &fool, &keys, "aud-1").unwrap();
    run_stmts(&db, &plan.stmts).unwrap();

    assert_eq!(db.query(FOOL_ROW), row_before);
    let texts = text_rows(&db, "the-fool");
    assert_eq!(texts.len(), 5);
    assert!(texts
        .iter()
        .all(|row| row["love_status"].as_str() != Some("complicated")));
    let audits = audit_rows(&db);
    assert_eq!(audits.len(), 1);
    assert_eq!(
        audits[0]["event_type"].as_str(),
        Some("master_data.daily_card.update")
    );
    assert_eq!(audits[0]["target_id"].as_str(), Some("the-fool"));
    assert_eq!(
        audits[0]["metadata_json"].as_str(),
        Some(r#"{"entity":"daily_card","key":"the-fool","action":"update","changed_fields":[]}"#)
    );
    let meta = read_meta(&db);
    assert_eq!(meta.updated, "2026-11-21");
    assert_eq!(meta.version, "daily-v1-draft-2026-11-21");
    assert_eq!(
        plan.record.missing_fields,
        Some(vec!["content.love_by_status.complicated".to_string()])
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_changes_only_the_named_fields() {
    let db = seeded_db("d1_write_daily_changes");
    let keys = read_keys(&db);
    let fool = read_entry(&db, "the-fool").unwrap();
    let mut body = fool.clone();
    body.name = "The Fool (edited)".to_string();
    body.variants.summary_theme = Some("new summary".to_string());
    body.content
        .love_by_status
        .insert("single".to_string(), Some("new single text".to_string()));
    body.sort_order = 77;

    let plan = plan_update(&ctx_at(NOON), &body, &fool, &keys, "aud-1").unwrap();
    run_stmts(&db, &plan.stmts).unwrap();

    let stored = read_entry(&db, "the-fool").unwrap();
    assert_eq!(stored.name, "The Fool (edited)");
    assert_eq!(stored.variants.summary_theme.as_deref(), Some("new summary"));
    assert_eq!(stored.sort_order, 77);
    assert_eq!(stored.content.theme, fool.content.theme);
    assert_eq!(
        stored.content.love_by_status.get("single"),
        Some(&Some("new single text".to_string()))
    );
    assert_eq!(
        stored.content.love_by_status.get("crush"),
        fool.content.love_by_status.get("crush")
    );
    let kinds = db.query("SELECT typeof(sort_order) AS t, typeof(approved_for_web) AS f FROM daily_cards WHERE card_id = 'the-fool'");
    assert_eq!(kinds[0]["t"].as_str(), Some("integer"));
    assert_eq!(kinds[0]["f"].as_str(), Some("integer"));

    let audits = audit_rows(&db);
    let metadata = audit_json(&audits, "master_data.daily_card.update");
    assert_eq!(
        metadata["changed_fields"],
        json!([
            "content.love_by_status.single",
            "name",
            "sort_order",
            "variants.summary_theme"
        ])
    );
    assert!(!metadata.to_string().contains("new single text"));
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_then_create_restores_the_entry() {
    let db = seeded_db("d1_write_daily_roundtrip");
    let keys = read_keys(&db);
    let fool = read_entry(&db, "the-fool").unwrap();
    let row_before = db.query(FOOL_ROW);
    let stored_texts: Vec<Row> = text_rows(&db, "the-fool")
        .into_iter()
        .filter(|row| !row["text"].is_null())
        .collect();
    let ctx = ctx_at(NOON);

    run_stmts(&db, &plan_delete(&ctx, "the-fool", "aud-del")).unwrap();
    assert!(db.query(FOOL_ROW).is_empty());
    assert!(text_rows(&db, "the-fool").is_empty());
    assert_eq!(db.count("daily_cards"), 77);

    let plan = plan_create(&ctx, &fool, &keys, "aud-new").unwrap();
    run_stmts(&db, &plan.stmts).unwrap();
    assert_eq!(db.query(FOOL_ROW), row_before);
    assert_eq!(text_rows(&db, "the-fool"), stored_texts);

    let audits = audit_rows(&db);
    assert_eq!(audits.len(), 2);
    let deleted = audit_json(&audits, "master_data.daily_card.delete");
    assert_eq!(deleted["changed_fields"], json!([]));
    let created = audit_json(&audits, "master_data.daily_card.create");
    let fields = created["changed_fields"].as_array().unwrap();
    assert_eq!(fields.len(), 23);
    assert_eq!(fields[0], "approved_for_web");
    assert_eq!(fields[22], "variants.summary_theme");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_an_unknown_card_rolls_back_everything() {
    let db = seeded_db("d1_write_daily_unknown_card");
    let keys = read_keys(&db);
    let mut body = read_entry(&db, "the-fool").unwrap();
    body.card_id = "x-card".to_string();
    let before = snapshot(&db);
    let meta_before = read_meta(&db);

    let plan = plan_create(&ctx_at(NOON), &body, &keys, "aud-1").unwrap();
    let err = run_stmts(&db, &plan.stmts).unwrap_err();
    assert!(err.contains("FOREIGN KEY constraint failed"), "{err}");

    assert_eq!(snapshot(&db), before);
    assert_eq!(read_meta(&db), meta_before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_for_an_existing_entry_is_rejected_by_the_primary_key() {
    let db = seeded_db("d1_write_daily_duplicate");
    let keys = read_keys(&db);
    let fool = read_entry(&db, "the-fool").unwrap();
    let before = snapshot(&db);

    let plan = plan_create(&ctx_at(NOON), &fool, &keys, "aud-1").unwrap();
    let err = run_stmts(&db, &plan.stmts).unwrap_err();
    assert!(
        err.contains("UNIQUE constraint failed: daily_cards.card_id"),
        "{err}"
    );
    assert_eq!(snapshot(&db), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_with_a_love_status_that_vanished_rolls_back_the_update() {
    let db = seeded_db("d1_write_daily_vanished_key");
    let keys = read_keys(&db);
    let fool = read_entry(&db, "the-fool").unwrap();
    let mut body = fool.clone();
    body.name = "changed before the failure".to_string();
    body.content
        .love_by_status
        .insert("widowed".to_string(), Some("text".to_string()));
    // The pre-read said `widowed` exists; the database says otherwise (a race).
    let mut racing_keys = keys.clone();
    racing_keys.push("widowed".to_string());
    let before = snapshot(&db);
    let meta_before = read_meta(&db);

    let plan = plan_update(&ctx_at(NOON), &body, &fool, &racing_keys, "aud-1").unwrap();
    let err = run_stmts(&db, &plan.stmts).unwrap_err();
    assert!(err.contains("FOREIGN KEY constraint failed"), "{err}");

    assert_eq!(snapshot(&db), before);
    assert_eq!(read_meta(&db), meta_before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn forced_audit_failure_rolls_back_the_update_and_the_bump() {
    let db = seeded_db("d1_write_daily_audit_failure");
    let keys = read_keys(&db);
    let fool = read_entry(&db, "the-fool").unwrap();
    let mut body = fool.clone();
    body.name = "never stored".to_string();
    let before = snapshot(&db);
    let meta_before = read_meta(&db);
    force_audit_failure(&db);

    let plan = plan_update(&ctx_at(NOON), &body, &fool, &keys, "aud-1").unwrap();
    assert!(run_stmts(&db, &plan.stmts).is_err());

    assert_eq!(snapshot(&db), before);
    assert_eq!(read_meta(&db), meta_before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_removes_the_entry_and_its_texts_and_bumps_the_version() {
    let db = seeded_db("d1_write_daily_delete");
    let texts_before = db.count("daily_love_texts");
    let ace_before = text_rows(&db, "ace-of-cups");

    run_stmts(&db, &plan_delete(&ctx_at(NOON), "the-fool", "aud-1")).unwrap();

    assert!(read_entry(&db, "the-fool").is_none());
    assert_eq!(db.count("daily_cards"), 77);
    assert_eq!(db.count("daily_love_texts"), texts_before - 6);
    assert_eq!(text_rows(&db, "ace-of-cups"), ace_before);
    assert_eq!(db.count("cards"), 78);
    let meta = read_meta(&db);
    assert_eq!(meta.updated, "2026-11-21");
    assert_eq!(meta.version, "daily-v1-draft-2026-11-21");
    let audits = audit_rows(&db);
    assert_eq!(audits.len(), 1);
    assert_eq!(
        audits[0]["metadata_json"].as_str(),
        Some(r#"{"entity":"daily_card","key":"the-fool","action":"delete","changed_fields":[]}"#)
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn metadata_update_stores_integers_and_audits_key_one() {
    let db = seeded_db("d1_write_daily_metadata");
    let stored = read_meta(&db);
    let mut body = metadata_write(&stored);
    body.schema_version = 2;
    body.status = "reviewed".to_string();
    body.auto_fallback_to_general_or_spread = !stored.auto_fallback_to_general_or_spread;

    let (stmts, response) = plan_metadata(&ctx_at(NOON), &body, &stored, "aud-1");
    run_stmts(&db, &stmts).unwrap();

    assert_eq!(read_meta(&db), response);
    assert_eq!(response.version, "daily-v1-draft-2026-11-21");
    let kinds = db.query("SELECT typeof(schema_version) AS a, typeof(auto_fallback_to_general_or_spread) AS b FROM daily_meta WHERE id = 1");
    assert_eq!(kinds[0]["a"].as_str(), Some("integer"));
    assert_eq!(kinds[0]["b"].as_str(), Some("integer"));
    let audits = audit_rows(&db);
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["event_type"].as_str(), Some("master_data.daily_metadata.update"));
    assert_eq!(audits[0]["target_id"].as_str(), Some("1"));
    assert_eq!(
        audits[0]["metadata_json"].as_str(),
        Some(r#"{"entity":"daily_metadata","key":"1","action":"update","changed_fields":["auto_fallback_to_general_or_spread","schema_version","status"]}"#)
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn version_bump_edge_cases_agree_with_the_rust_rule_and_the_bangkok_date() {
    let db = seeded_db("d1_write_daily_version");
    // (stored version, now in seconds, expected version, expected `updated`)
    let cases: [(&str, u64, &str, &str); 10] = [
        ("daily-v1-draft-2026-10-20", NOON, "daily-v1-draft-2026-11-21", "2026-11-21"),
        ("daily-v1", NOON, "daily-v1-2026-11-21", "2026-11-21"),
        ("daily-v1-2026-11-21", NOON, "daily-v1-2026-11-21", "2026-11-21"),
        ("daily-2026-10-20-draft", NOON, "daily-2026-10-20-draft-2026-11-21", "2026-11-21"),
        ("2026-10-20", NOON, "2026-10-20-2026-11-21", "2026-11-21"),
        ("daily-v1-draft-2026-10-2", NOON, "daily-v1-draft-2026-10-2-2026-11-21", "2026-11-21"),
        ("daily-v1-draft-2026-10-20", 1_795_193_999, "daily-v1-draft-2026-11-20", "2026-11-20"),
        ("daily-v1-draft-2026-10-20", 1_795_194_000, "daily-v1-draft-2026-11-21", "2026-11-21"),
        ("daily-v1-2026-12-30", 1_798_736_399, "daily-v1-2026-12-31", "2026-12-31"),
        ("daily-v1-2026-12-30", 1_798_736_400, "daily-v1-2027-01-01", "2027-01-01"),
    ];
    for (index, (initial, secs, expected, date)) in cases.into_iter().enumerate() {
        db.exec(&format!(
            "UPDATE daily_meta SET version = '{initial}' WHERE id = 1"
        ))
        .unwrap();
        let ctx = ctx_at(secs);
        let stored = read_meta(&db);
        let audit_id = format!("aud-version-{index}");
        let (stmts, response) = plan_metadata(&ctx, &metadata_write(&stored), &stored, &audit_id);
        run_stmts(&db, &stmts).unwrap();
        let after = read_meta(&db);
        assert_eq!(after.version, expected, "{initial} at {secs}");
        assert_eq!(after.updated, date, "{initial} at {secs}");
        assert_eq!(after.version, bump_version(initial, &ctx.today), "{initial}");
        assert_eq!(after, response, "{initial} at {secs}");
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_and_delete_of_a_missing_entry_write_nothing() {
    let db = seeded_db("d1_write_daily_missing");
    let keys = read_keys(&db);
    let mut ghost = read_entry(&db, "the-fool").unwrap();
    ghost.card_id = "x-card".to_string();
    let before = snapshot(&db);
    let meta_before = read_meta(&db);
    let ctx = ctx_at(NOON);

    // The anchored batch: the main statement changes no row, so no audit row, no texts, no bump.
    let update = plan_update(&ctx, &ghost, &ghost, &keys, "aud-ghost-update").unwrap();
    run_stmts(&db, &update.stmts).unwrap();
    run_stmts(&db, &plan_delete(&ctx, "x-card", "aud-ghost-delete")).unwrap();

    assert_eq!(snapshot(&db), before);
    assert_eq!(read_meta(&db), meta_before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn texts_with_quotes_json_and_sql_are_stored_verbatim_as_text() {
    let db = seeded_db("d1_write_daily_verbatim");
    let keys = read_keys(&db);
    let fool = read_entry(&db, "the-fool").unwrap();
    let nasty = [
        ("single", "it's \"quoted\" \\ back\nline ' OR 1=1; -- \u{0e3f} \u{1F600} ?1 ?2"),
        ("crush", r#"{"a":1}"#),
        ("talking", "null"),
        ("partnered", "123"),
        ("ex_partner", "[1,2]"),
    ];
    let mut body = fool.clone();
    for (key, text) in nasty {
        body.content
            .love_by_status
            .insert(key.to_string(), Some(text.to_string()));
    }

    let plan = plan_update(&ctx_at(NOON), &body, &fool, &keys, "aud-1").unwrap();
    run_stmts(&db, &plan.stmts).unwrap();

    let stored = read_entry(&db, "the-fool").unwrap();
    for (key, text) in nasty {
        assert_eq!(
            stored.content.love_by_status.get(key),
            Some(&Some(text.to_string())),
            "{key}"
        );
    }
    let kinds = db.query("SELECT typeof(text) AS t FROM daily_love_texts WHERE card_id = 'the-fool'");
    assert_eq!(kinds.len(), 5);
    assert!(kinds.iter().all(|row| row["t"].as_str() == Some("text")));
    assert_eq!(db.count("cards"), 78);
}
```

## 4. Red (by mutation)
The production code from tasks 01 to 04 already exists, so the new tests start green. To prove that they can fail, run this mutation, then undo it by hand. Do not use `git checkout` (it would drop the uncommitted work of the earlier tasks).

1. In `admin/src/adapters/d1_master_data/daily.rs`, change `DAILY_TEXTS_INSERT_SQL` so that `WHERE j.value IS NOT NULL AND EXISTS (...)` reads `WHERE EXISTS (...)` (delete the text `j.value IS NOT NULL AND `).
2. Run:
```bash
cargo test -p backend-admin --test d1_write -- --ignored --test-threads=1 daily::
```
Expected: exactly 3 tests FAIL, the other 10 pass:
   - `daily::update_unchanged_put_clears_null_rows_and_audits_an_empty_field_list` (left `6`, right `5`: a `NULL` text row was written),
   - `daily::delete_then_create_restores_the_entry` (the text rows differ by one `NULL` row),
   - `daily::texts_with_quotes_json_and_sql_are_stored_verbatim_as_text` (`left: 6`, `right: 5` rows, a `typeof` of `null`).
3. Put `j.value IS NOT NULL AND ` back. `grep -n "j.value IS NOT NULL" admin/src/adapters/d1_master_data/daily.rs` must show the constant again.

If more or fewer tests fail, stop and report the actual list.

## 5. Implementation
None. Production code is complete after task 04. If a test exposes a real SQL defect, that is a plan defect: report it with the failing test name and the SQLite error text.

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --test d1_write -- --ignored --test-threads=1 daily::
cargo test -p backend-admin --test d1_write
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make test-d1-write
grep -n "allow(" admin/tests/d1_write/daily.rs
```
Expected: the first command prints `test result: ok. 13 passed; 0 failed`. The second lists the daily tests as ignored (13 of them) and passes. `fmt --check` prints nothing, clippy reports no warnings, `make test-d1-write` passes with the p2 and p3 modules once they exist, the grep prints nothing.
