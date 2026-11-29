---
model: sonnet
effort: medium
reason: "Complete test file supplied; needs npx wrangler and local D1 through p1's d1_write harness."
---

# Task 07: Card, card-art and love-status SQL on real local D1 (`make test-d1-write`)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first, including its Preflight and Cross-Plan Assumptions.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: tests, red by mutation, green, standards check (tasks 02 to 04 are under test).
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. A main statement that applies when it must not (or the reverse) is a defect in tasks 02 to 04: report it with the failing assertion.

**Preconditions:** tasks 01 to 04 are done. p1's `admin/tests/d1_write/main.rs` declares `mod cards;` and `mod support;`, and `support.rs` has the helpers of Cross-Plan Assumption A12. `make seed-build` works and `cd admin && npx wrangler --version` prints a version.

Lean environment (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Replace the whole content of `admin/tests/d1_write/cards.rs` (p1 creates it with a module doc comment only)
- [ ] Red by mutation, revert, green, standards check

How it works:
- Each test gets its own seeded local D1 (`support::seeded_db("<unique name>")`: migrations plus `seed/build/seed.sql` under `backend/target/tmp/d1/`; never the developer database, never remote).
- Write batches are the production builders from tasks 02 to 04, run through `support::run_stmts` as one SQL file (a failing statement rolls the file back, as a D1 batch does). The test then runs p1's applied probe (`applied_probe_stmt`, `parse_applied`), the same statement `run_guarded` appends in the Worker.
- Read statements are the production read builders, rendered with p1's `SqlStmt::to_literal_sql` and run with `D1Local::query`; their `row_json` strings go through the production `*_facts_from_sets` parsers.
- Rendering literals is not byte-for-byte binding (the Worker binds integers as `REAL`). No statement here compares a bound integer; p5's smoke run covers real binding.
- Each precondition in a main statement is tested both ways: applied on valid state, not applied (and nothing changed) on invalid state.

Seed facts the tests rely on (`seed/*.json`, SPEC-002a): `the-fool` has art `/cards/v3/the-fool-e11e1ee168a4.webp`, an art entry, a daily entry, and 6 non-`NULL` meanings; `six-of-wands` has `art: null` and no art entry; love status `single` has stored texts; daily `version` is `daily-v1-draft-2026-10-20`; no `widowed` or `divorced` love status exists.

## 2. Harness
None beyond p1's `support.rs`. Local helpers sit at the top of the file.

## 3. Tests

### File: `admin/tests/d1_write/cards.rs` (full content)
```rust
//! Card, card-art and love-status write SQL (plan SPEC-002b-p3) on a real local D1 with the
//! real migrations and seed. Run with `make test-d1-write`.

use super::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::card_art::{
    card_art_create_stmts, card_art_delete_stmts, card_art_facts_from_sets, card_art_read_stmts,
    card_art_update_stmts,
};
use backend_admin::adapters::d1_master_data::cards::{
    card_create_stmts, card_delete_stmts, card_facts_from_sets, card_read_stmts,
    card_update_stmts,
};
use backend_admin::adapters::d1_master_data::love_statuses::{
    love_status_create_stmts, love_status_delete_stmts, love_status_facts_from_sets,
    love_status_read_stmts, love_status_update_stmts,
};
use backend_admin::adapters::d1_master_data::stmt::{applied_probe_stmt, parse_applied, SqlStmt};
use backend_admin::master_data::model::{CardWrite, LoveStatusWrite};
use backend_admin::master_data::write::{all_fields, changed_fields, WriteCtx};
use d1_local::D1Local;
use serde_json::Value;
use std::collections::BTreeMap;

const FOOL_ART: &str = "/cards/v3/the-fool-e11e1ee168a4.webp";

fn ctx() -> WriteCtx {
    WriteCtx {
        actor_user_id: "u-admin".to_string(),
        request_id: "req-d1".to_string(),
        now_secs: 1_795_219_200,
        today: "2026-11-21".to_string(),
    }
}

fn rows(db: &D1Local, stmt: &SqlStmt) -> Vec<String> {
    db.query(&stmt.to_literal_sql())
        .iter()
        .map(|row| {
            row.get("row_json")
                .and_then(Value::as_str)
                .unwrap_or_else(|| panic!("row without TEXT row_json: {row:?}"))
                .to_string()
        })
        .collect()
}

fn read_sets(db: &D1Local, stmts: &[SqlStmt]) -> Vec<Vec<String>> {
    stmts.iter().map(|stmt| rows(db, stmt)).collect()
}

/// Runs the batch, then the applied probe `run_guarded` appends in the Worker.
fn applied(db: &D1Local, stmts: &[SqlStmt], audit_id: &str) -> bool {
    run_stmts(db, stmts).unwrap();
    parse_applied(&rows(db, &applied_probe_stmt(audit_id))).unwrap()
}

fn assert_not_applied(db: &D1Local, stmts: &[SqlStmt], audit_id: &str) {
    let before = db.snapshot(&MASTER_TABLES);
    let audits = audit_rows(db).len();
    assert!(!applied(db, stmts, audit_id), "the batch must write nothing");
    assert_eq!(db.snapshot(&MASTER_TABLES), before, "master data changed");
    assert_eq!(audit_rows(db).len(), audits, "an audit row was written");
}

fn assert_fails_unchanged(db: &D1Local, stmts: &[SqlStmt], needle: &str) {
    let before = db.snapshot(&MASTER_TABLES);
    let audits = audit_rows(db).len();
    let err = run_stmts(db, stmts).expect_err("the batch must fail");
    assert!(err.contains(needle), "expected {needle:?} in {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before, "a failed batch changed master data");
    assert_eq!(audit_rows(db).len(), audits, "a failed batch wrote an audit row");
}

fn fool(db: &D1Local) -> CardWrite {
    card_facts_from_sets(read_sets(db, &card_read_stmts("the-fool")))
        .unwrap()
        .stored
        .expect("the-fool is seeded")
}

fn scalar(db: &D1Local, sql: &str) -> Value {
    db.query(sql)[0].values().next().cloned().expect("one column")
}

fn last_audit(db: &D1Local) -> (String, String, Vec<String>) {
    let rows = audit_rows(db);
    let row = rows.last().expect("an audit row");
    let text = |name: &str| row[name].as_str().unwrap_or_default().to_string();
    let metadata: Value = serde_json::from_str(&text("metadata_json")).unwrap();
    let fields = serde_json::from_value(metadata["changed_fields"].clone()).unwrap();
    (text("event_type"), text("target_id"), fields)
}

fn new_card(id: &str, meanings: &[(&str, Option<&str>)]) -> CardWrite {
    CardWrite {
        id: id.to_string(),
        name: "Test Card".to_string(),
        keyword: "kw".to_string(),
        art: None,
        meanings: meanings
            .iter()
            .map(|(key, text)| (key.to_string(), text.map(String::from)))
            .collect(),
        details: BTreeMap::new(),
        sort_order: 900,
    }
}

fn love_status(key: &str) -> LoveStatusWrite {
    LoveStatusWrite {
        key: key.to_string(),
        daily_label: "Daily".to_string(),
        reading_label: "Reading".to_string(),
        daily_sort_order: 70,
        reading_sort_order: 70,
    }
}

fn daily_version(db: &D1Local) -> Value {
    scalar(db, "SELECT version FROM daily_meta WHERE id = 1")
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_7_card_update_stores_keyword_and_audit_row() {
    let db = seeded_db("p3_card_update");
    let stored = fool(&db);
    let mut next = stored.clone();
    next.keyword = "เริ่มใหม่".to_string();
    let fields = changed_fields(&stored, &next, &[]);
    assert!(applied(&db, &card_update_stmts(&ctx(), &next, fields, "aud-1"), "aud-1"));
    let after = fool(&db);
    assert_eq!(after.keyword, "เริ่มใหม่");
    assert_eq!(after.meanings, stored.meanings);
    assert_eq!(after.details, stored.details);
    let (event, target, fields) = last_audit(&db);
    assert_eq!(event, "master_data.card.update");
    assert_eq!(target, "the-fool");
    assert_eq!(fields, vec!["keyword"]);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn card_update_never_persists_null_rows() {
    let db = seeded_db("p3_card_null_rows");
    let mut next = fool(&db);
    next.meanings.insert("single".to_string(), None);
    let stmts = card_update_stmts(&ctx(), &next, vec!["meanings.single".to_string()], "aud-1");
    assert!(applied(&db, &stmts, "aud-1"));
    assert_eq!(
        scalar(&db, "SELECT count(*) FROM card_meanings WHERE card_id = 'the-fool' AND love_status = 'single'"),
        Value::from(0)
    );
    assert_eq!(
        scalar(&db, "SELECT count(*) FROM card_meanings WHERE card_id = 'the-fool'"),
        Value::from(5)
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_11_card_create_and_duplicate_id() {
    let db = seeded_db("p3_card_create");
    let card = new_card("test-card", &[("single", Some("m")), ("crush", None)]);
    assert!(applied(&db, &card_create_stmts(&ctx(), &card, "aud-1"), "aud-1"));
    assert_eq!(
        scalar(&db, "SELECT count(*) FROM card_meanings WHERE card_id = 'test-card'"),
        Value::from(1)
    );
    let (event, target, fields) = last_audit(&db);
    assert_eq!((event.as_str(), target.as_str()), ("master_data.card.create", "test-card"));
    assert_eq!(fields, all_fields(&card, &[]));
    assert_fails_unchanged(&db, &card_create_stmts(&ctx(), &card, "aud-2"), "UNIQUE constraint failed");
    let facts = card_facts_from_sets(read_sets(&db, &card_read_stmts("test-card"))).unwrap();
    assert_eq!(facts.check_create(&card).unwrap_err().code, "CONFLICT");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_14_unknown_love_status_key_writes_nothing() {
    let db = seeded_db("p3_card_unknown_key");
    let null_key = new_card("ref-card", &[("widowed", None)]);
    assert_not_applied(&db, &card_create_stmts(&ctx(), &null_key, "aud-1"), "aud-1");
    let text_key = new_card("ref-card", &[("widowed", Some("x"))]);
    assert_not_applied(&db, &card_create_stmts(&ctx(), &text_key, "aud-2"), "aud-2");
    let mut fool_detail = fool(&db);
    fool_detail.details.insert("widowed".to_string(), Some("x".to_string()));
    assert_not_applied(&db, &card_update_stmts(&ctx(), &fool_detail, Vec::new(), "aud-3"), "aud-3");
    let facts = card_facts_from_sets(read_sets(&db, &card_read_stmts("ref-card"))).unwrap();
    assert_eq!(facts.check_create(&null_key).unwrap_err().code, "INVALID_REFERENCE");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_29_art_change_with_art_entry_writes_nothing() {
    let db = seeded_db("p3_card_art_lock");
    for (art, audit_id) in [(None, "aud-1"), (Some("/cards/v3/the-fool-new.webp".to_string()), "aud-2")] {
        let mut next = fool(&db);
        next.art = art;
        assert_not_applied(&db, &card_update_stmts(&ctx(), &next, vec!["art".to_string()], audit_id), audit_id);
        let facts = card_facts_from_sets(read_sets(&db, &card_read_stmts("the-fool"))).unwrap();
        assert_eq!(facts.check_update(&next).unwrap_err().code, "CONFLICT");
    }
    let missing = new_card("x-card", &[]);
    assert_not_applied(&db, &card_update_stmts(&ctx(), &missing, Vec::new(), "aud-3"), "aud-3");
    let facts = card_facts_from_sets(read_sets(&db, &card_read_stmts("x-card"))).unwrap();
    assert_eq!(facts.check_update(&missing).unwrap_err().code, "NOT_FOUND");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_19_card_delete_conflicts_until_dependents_are_gone() {
    let db = seeded_db("p3_card_delete");
    assert_fails_unchanged(&db, &card_delete_stmts(&ctx(), "the-fool", "aud-1"), "FOREIGN KEY constraint failed");
    let facts = card_facts_from_sets(read_sets(&db, &card_read_stmts("the-fool"))).unwrap();
    assert!(facts.has_daily_entry);
    assert_eq!(facts.art_entry.as_deref(), Some(FOOL_ART));
    assert_eq!(facts.check_delete().unwrap_err().code, "CONFLICT");

    db.exec("DELETE FROM daily_love_texts WHERE card_id = 'the-fool'; DELETE FROM daily_cards WHERE card_id = 'the-fool';")
        .unwrap();
    assert_fails_unchanged(&db, &card_delete_stmts(&ctx(), "the-fool", "aud-2"), "FOREIGN KEY constraint failed");
    assert!(applied(&db, &card_art_delete_stmts(&ctx(), "the-fool", "aud-3"), "aud-3"));
    assert!(applied(&db, &card_delete_stmts(&ctx(), "the-fool", "aud-4"), "aud-4"));
    for table in ["cards WHERE id", "card_meanings WHERE card_id", "card_details WHERE card_id"] {
        assert_eq!(
            scalar(&db, &format!("SELECT count(*) FROM {table} = 'the-fool'")),
            Value::from(0),
            "{table}"
        );
    }
    let (event, target, fields) = last_audit(&db);
    assert_eq!((event.as_str(), target.as_str()), ("master_data.card.delete", "the-fool"));
    assert!(fields.is_empty());
    assert_not_applied(&db, &card_delete_stmts(&ctx(), "the-fool", "aud-5"), "aud-5");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_14_and_17_art_entry_rules() {
    let db = seeded_db("p3_card_art");
    let facts = card_art_facts_from_sets(read_sets(&db, &card_art_read_stmts("the-fool"))).unwrap();
    let stored = facts.stored.clone().expect("seeded art entry");
    assert_eq!(facts.card_art, Some(Some(FOOL_ART.to_string())));

    let mut other = stored.clone();
    other.art = "/cards/v3/other.webp".to_string();
    assert_not_applied(&db, &card_art_update_stmts(&ctx(), &other, vec!["art".to_string()], "aud-1"), "aud-1");
    assert_eq!(facts.check_update(&other).unwrap_err().code, "VALIDATION_FAILED");

    let mut x_card = stored.clone();
    x_card.id = "x-card".to_string();
    assert_not_applied(&db, &card_art_create_stmts(&ctx(), &x_card, "aud-2"), "aud-2");
    let x_facts = card_art_facts_from_sets(read_sets(&db, &card_art_read_stmts("x-card"))).unwrap();
    assert_eq!(x_facts.check_create(&x_card).unwrap_err().code, "INVALID_REFERENCE");

    let mut no_art = stored.clone();
    no_art.id = "six-of-wands".to_string();
    assert_not_applied(&db, &card_art_create_stmts(&ctx(), &no_art, "aud-3"), "aud-3");
    assert_fails_unchanged(&db, &card_art_create_stmts(&ctx(), &stored, "aud-4"), "UNIQUE constraint failed");

    let mut resized = stored.clone();
    resized.width += 1;
    let fields = changed_fields(&stored, &resized, &[]);
    assert_eq!(fields, vec!["width"]);
    assert!(applied(&db, &card_art_update_stmts(&ctx(), &resized, fields, "aud-5"), "aud-5"));
    let after = card_art_facts_from_sets(read_sets(&db, &card_art_read_stmts("the-fool"))).unwrap();
    assert_eq!(after.stored, Some(resized));
    assert_eq!(last_audit(&db).0, "master_data.card_art.update");

    assert!(applied(&db, &card_art_delete_stmts(&ctx(), "the-fool", "aud-6"), "aud-6"));
    assert_not_applied(&db, &card_art_delete_stmts(&ctx(), "the-fool", "aud-7"), "aud-7");
    assert!(applied(&db, &card_art_create_stmts(&ctx(), &stored, "aud-8"), "aud-8"));
    assert_eq!(last_audit(&db).0, "master_data.card_art.create");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_23_love_status_create_and_update_bump_daily_version() {
    let db = seeded_db("p3_love_status_create");
    assert!(applied(&db, &love_status_create_stmts(&ctx(), &love_status("widowed"), "aud-1"), "aud-1"));
    assert_eq!(daily_version(&db), Value::from("daily-v1-draft-2026-11-21"));
    assert_eq!(scalar(&db, "SELECT updated FROM daily_meta WHERE id = 1"), Value::from("2026-11-21"));
    for table in ["card_meanings", "card_details", "daily_love_texts"] {
        assert_eq!(
            scalar(&db, &format!("SELECT count(*) FROM {table} WHERE love_status = 'widowed'")),
            Value::from(0),
            "{table}"
        );
    }
    assert!(!fool(&db).meanings.contains_key("widowed"));
    assert_fails_unchanged(&db, &love_status_create_stmts(&ctx(), &love_status("widowed"), "aud-2"), "UNIQUE constraint failed");

    let mut relabeled = love_status("widowed");
    relabeled.reading_label = "Other".to_string();
    let stmts = love_status_update_stmts(&ctx(), &relabeled, vec!["reading_label".to_string()], "aud-3");
    assert!(applied(&db, &stmts, "aud-3"));
    let facts = love_status_facts_from_sets(read_sets(&db, &love_status_read_stmts("widowed"))).unwrap();
    assert_eq!(facts.stored, Some(relabeled));
    assert_eq!(last_audit(&db).0, "master_data.love_status.update");

    db.exec("UPDATE daily_meta SET version = 'daily-v1' WHERE id = 1").unwrap();
    let stmts = love_status_update_stmts(&ctx(), &love_status("widowed"), Vec::new(), "aud-4");
    assert!(applied(&db, &stmts, "aud-4"));
    assert_eq!(daily_version(&db), Value::from("daily-v1-2026-11-21"));

    db.exec("UPDATE daily_meta SET version = 'daily-v1', updated = '2026-10-20' WHERE id = 1").unwrap();
    assert_not_applied(&db, &love_status_update_stmts(&ctx(), &love_status("nope"), Vec::new(), "aud-5"), "aud-5");
    assert_eq!(daily_version(&db), Value::from("daily-v1"));
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_20_love_status_delete_needs_no_stored_text_and_drops_null_rows() {
    let db = seeded_db("p3_love_status_delete");
    assert_fails_unchanged(&db, &love_status_delete_stmts(&ctx(), "single", "aud-1"), "FOREIGN KEY constraint failed");
    let facts = love_status_facts_from_sets(read_sets(&db, &love_status_read_stmts("single"))).unwrap();
    assert!(facts.stored_texts > 0);
    assert_eq!(facts.check_delete().unwrap_err().code, "CONFLICT");

    assert!(applied(&db, &love_status_create_stmts(&ctx(), &love_status("widowed"), "aud-2"), "aud-2"));
    db.exec("INSERT INTO daily_love_texts (card_id, love_status, text) VALUES ('the-fool', 'widowed', NULL); INSERT INTO card_meanings (card_id, love_status, text) VALUES ('the-fool', 'widowed', NULL);")
        .unwrap();
    let facts = love_status_facts_from_sets(read_sets(&db, &love_status_read_stmts("widowed"))).unwrap();
    assert_eq!(facts.stored_texts, 0);
    assert!(applied(&db, &love_status_delete_stmts(&ctx(), "widowed", "aud-3"), "aud-3"));
    assert_eq!(
        scalar(&db, "SELECT (SELECT count(*) FROM daily_love_texts WHERE love_status = 'widowed') + (SELECT count(*) FROM card_meanings WHERE love_status = 'widowed') + (SELECT count(*) FROM love_statuses WHERE \"key\" = 'widowed')"),
        Value::from(0)
    );
    assert_eq!(last_audit(&db).0, "master_data.love_status.delete");

    assert!(applied(&db, &love_status_create_stmts(&ctx(), &love_status("divorced"), "aud-4"), "aud-4"));
    db.exec("INSERT INTO daily_love_texts (card_id, love_status, text) VALUES ('the-fool', 'divorced', NULL); INSERT INTO card_details (card_id, love_status, text) VALUES ('the-fool', 'divorced', 'text');")
        .unwrap();
    assert_fails_unchanged(&db, &love_status_delete_stmts(&ctx(), "divorced", "aud-5"), "FOREIGN KEY constraint failed");
    assert_eq!(
        scalar(&db, "SELECT count(*) FROM daily_love_texts WHERE love_status = 'divorced' AND text IS NULL"),
        Value::from(1)
    );
    assert_not_applied(&db, &love_status_delete_stmts(&ctx(), "nope", "aud-6"), "aud-6");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_25_failed_audit_insert_rolls_back_the_card_update() {
    let db = seeded_db("p3_audit_failure");
    let stored = fool(&db);
    force_audit_failure(&db);
    let mut next = stored.clone();
    next.keyword = "ไม่ควรถูกบันทึก".to_string();
    let before = db.snapshot(&MASTER_TABLES);
    let audits = audit_rows(&db).len();
    let stmts = card_update_stmts(&ctx(), &next, vec!["keyword".to_string()], "aud-1");
    assert!(run_stmts(&db, &stmts).is_err());
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert_eq!(audit_rows(&db).len(), audits);
    assert_eq!(fool(&db).keyword, stored.keyword);
}
```

Every test carries the same `#[ignore = ...]` reason as the other D1 test binaries (code-standards learned rules).

## 4. Red (by mutation)
The production code already exists, so red is shown by breaking one precondition and watching the matching test fail:
1. In `admin/src/adapters/d1_master_data/cards.rs`, in `CARD_UPDATE_SQL`, replace `(art IS ?4 OR NOT EXISTS (SELECT 1 FROM card_art a WHERE a.card_id = ?1))` with `1 = 1`.
2. Run:
```bash
make seed-build
cargo test -p backend-admin --test d1_write -- --ignored --test-threads=1 cards::scenario_29
```
Expected: `test result: FAILED. 0 passed; 1 failed`; the panic is `the batch must write nothing` (the art change now applies).
3. Revert the mutation (`git diff admin/src/adapters/d1_master_data/cards.rs` must print nothing afterwards).

## 5. Implementation
None (tasks 02 to 04 are under test).

## 6. Green + Standards Check
```bash
make test-d1-write
cargo test -p backend-admin --test d1_write -- --ignored --test-threads=1 cards::
cargo test -p backend-admin --test d1_write
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
! grep -n "allow(" admin/tests/d1_write/cards.rs
```
Expected: `make test-d1-write` passes (it runs every module of the binary, including p1's and any merged p2 / p4 modules). The second command prints `test result: ok. 10 passed`. The third (without `--ignored`) lists the same 10 tests as `ignored` and passes. fmt `--check` prints nothing. Clippy reports no warnings. The grep prints nothing.

If an error needle fails because local D1 words a constraint error differently, report the exact text; do not change the needle on your own. p1's spike recorded `UNIQUE constraint failed: ...` for a duplicate primary key and `FOREIGN KEY constraint failed: ...` for both foreign-key cases.
