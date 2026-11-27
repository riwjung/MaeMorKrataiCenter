---
model: sonnet
effort: medium
reason: "Complete D1 test binary skeleton, helpers and engine/read SQL tests on real local D1, plus one Makefile target."
---

# Task 08: `d1_write` binary (real local D1): support helpers, engine and admin-read SQL tests, `make test-d1-write`

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a plan defect: stop and report it. Never add `#[allow]`, never improvise a fix.

Needs Node.js and `npx wrangler` 4.168 (`cd admin && npm install --no-save wrangler@4.168.0` if missing). Every database lives under `backend/target/tmp/d1/<name>`; nothing touches `admin/.wrangler/state` or a remote database.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] `admin/Cargo.toml` `[dev-dependencies]`: add `d1-local = { path = "../tools/d1-local" }` above the `tower` line
- [ ] Create `admin/tests/d1_write/main.rs`, `support.rs`, `engine.rs`, and the doc-only `taxonomy.rs`, `cards.rs`, `daily.rs`
- [ ] Add the `test-d1-write` target to `Makefile`
- [ ] Red, green, standards check

## 2. Harness

### File: `admin/tests/d1_write/main.rs`
```rust
//! Admin master-data SQL on a real local D1 (SQLite through `npx wrangler`, `tools/d1-local`).
//! Every test is ignored in `cargo test`; run them with `make test-d1-write`. One binary;
//! each plan owns one module (p1 `engine`, p2 `taxonomy`, p3 `cards`, p4 `daily`).

mod cards;
mod daily;
mod engine;
mod support;
mod taxonomy;
```

### Files: `admin/tests/d1_write/taxonomy.rs`, `cards.rs`, `daily.rs`
One line each:
- `taxonomy.rs`: `//! Categories, situations, suggestions and positions SQL on real local D1 (SPEC-002b-p2).`
- `cards.rs`: `//! Cards, card art and love statuses SQL on real local D1 (SPEC-002b-p3).`
- `daily.rs`: `//! Daily entries and daily metadata SQL on real local D1 (SPEC-002b-p4).`

### File: `admin/tests/d1_write/support.rs`
```rust
//! Helpers of the `d1_write` binary. `run_stmts` renders a write batch as SQL literals and
//! runs it as one `wrangler d1 execute --command`, which rolls every statement back when one
//! fails, like a D1 batch (spike of SPEC-002b-p1). Literals are not byte-identical to bound
//! parameters (integers are bound as REAL in the Worker); the admin smoke run of p5 covers
//! the bound path.

use backend_admin::adapters::d1_master_data::stmt::{parse_applied, SqlStmt};
use d1_local::{backend_dir, D1Local, Row};

/// The 12 master tables plus `audit_events`, for "nothing changed" snapshots.
pub const MASTER_TABLES: [&str; 13] = [
    "love_statuses",
    "categories",
    "situations",
    "suggestions",
    "positions",
    "cards",
    "card_meanings",
    "card_details",
    "card_art",
    "daily_meta",
    "daily_cards",
    "daily_love_texts",
    "audit_events",
];

/// A migrated database with `seed/build/seed.sql` loaded (run `make seed-build` first;
/// `make test-d1-write` does).
pub fn seeded_db(name: &str) -> D1Local {
    let seed_sql = backend_dir().join("seed").join("build").join("seed.sql");
    assert!(
        seed_sql.exists(),
        "{} is missing; run `make seed-build` (make test-d1-write does)",
        seed_sql.display()
    );
    let db = D1Local::migrated(name);
    db.exec_file(&seed_sql)
        .unwrap_or_else(|e| panic!("seed load failed: {e}"));
    db
}

/// Runs `stmts` as one script. `Ok` holds one row list per statement.
pub fn run_stmts(db: &D1Local, stmts: &[SqlStmt]) -> Result<Vec<Vec<Row>>, String> {
    let script: Vec<String> = stmts
        .iter()
        .map(|stmt| format!("{};", stmt.to_literal_sql()))
        .collect();
    db.exec(&script.join("\n"))
}

/// The `row_json` strings of one statement's rows.
pub fn row_json(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .map(|row| {
            row["row_json"]
                .as_str()
                .unwrap_or_else(|| panic!("row without TEXT row_json: {row:?}"))
                .to_string()
        })
        .collect()
}

/// Reads with the production parser whether an anchored batch, whose last statement is the
/// applied probe, was applied.
pub fn applied(sets: &[Vec<Row>]) -> bool {
    let probe = sets.last().expect("the batch returned result sets");
    parse_applied(&row_json(probe)).expect("applied probe row")
}

/// The `row_json` strings of each parameterless read statement, as a D1 batch returns them.
pub fn row_sets(db: &D1Local, statements: &[&str]) -> Vec<Vec<String>> {
    statements
        .iter()
        .map(|&sql| row_json(&db.query(sql)))
        .collect()
}

/// Test-only trigger that makes every audit insert fail (scenario 25 on real D1).
pub fn force_audit_failure(db: &D1Local) {
    db.query(
        "CREATE TRIGGER force_audit_failure BEFORE INSERT ON audit_events \
         BEGIN SELECT RAISE(ABORT, 'forced audit failure'); END",
    );
}

pub fn audit_rows(db: &D1Local) -> Vec<Row> {
    db.query("SELECT * FROM audit_events ORDER BY rowid")
}

pub fn snapshot(db: &D1Local) -> Vec<Vec<Row>> {
    db.snapshot(&MASTER_TABLES)
}
```

## 3. Tests

### File: `admin/tests/d1_write/engine.rs`
```rust
//! SPEC-002b-p1 on real local D1: the admin read batches on the full seed, and the anchored
//! write batch (audit after the main statement, anchored daily bump, applied probe), forced
//! audit failure and the backstop error classification.

use crate::support::{
    applied, audit_rows, force_audit_failure, row_sets, run_stmts, seeded_db, snapshot,
};
use backend_admin::adapters::d1_master_data::daily::daily_bump_stmt;
use backend_admin::adapters::d1_master_data::error_map::{
    classify_d1_error, WriteFailure, WriteKind,
};
use backend_admin::adapters::d1_master_data::stmt::{applied_probe_stmt, SqlParam, SqlStmt};
use backend_admin::master_data::daily_version::bump_version;
use backend_admin::master_data::read::{
    assemble_admin_card_art, assemble_admin_cards, assemble_admin_daily,
    assemble_admin_reading_config,
};
use backend_admin::master_data::write::{audit_stmt, new_audit_id, Action, AuditSpec, Entity, WriteCtx};
use backend_master_data::parse::{
    card_art_from_sets, daily_from_sets, reading_cards_from_sets, reading_config_from_sets,
};
use backend_master_data::sql::{
    CARD_ART_BATCH, DAILY_CARDS_BATCH, READING_CARDS_BATCH, READING_CONFIG_BATCH,
};
use d1_local::D1Local;
use serde_json::Value;
use std::collections::HashMap;

const UPDATE_POSITION_LABEL: &str = "UPDATE positions SET label = ?1 WHERE \"key\" = ?2";
const SET_DAILY_VERSION: &str = "UPDATE daily_meta SET version = ?1 WHERE id = 1";
const INSERT_CATEGORY: &str =
    "INSERT INTO categories (\"key\", label, icon, hint, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)";
const INSERT_SITUATION: &str =
    "INSERT INTO situations (\"key\", category, label, sort_order) VALUES (?1, ?2, ?3, ?4)";
const DELETE_CARD: &str = "DELETE FROM cards WHERE id = ?1";

fn ctx() -> WriteCtx {
    WriteCtx::new("u-admin", "req-1", 1_795_194_000) // Bangkok 2026-11-21
}

fn text(value: &str) -> SqlParam {
    SqlParam::Text(value.to_string())
}

/// Main statement, audit, anchored bump and probe for a position label update.
fn position_update_batch(key: &str, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Position,
        action: Action::Update,
        key: key.to_string(),
        changed_fields: vec!["label".to_string()],
    };
    vec![
        SqlStmt::new(UPDATE_POSITION_LABEL, vec![text("Changed"), text(key)]),
        audit_stmt(&ctx(), &spec, audit_id),
        daily_bump_stmt(&ctx().today, audit_id),
        applied_probe_stmt(audit_id),
    ]
}

fn daily_meta(db: &D1Local) -> (String, String) {
    let rows = db.query("SELECT version, updated FROM daily_meta WHERE id = 1");
    (
        rows[0]["version"].as_str().unwrap().to_string(),
        rows[0]["updated"].as_str().unwrap().to_string(),
    )
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn admin_read_batches_assemble_the_full_seed() {
    let db = seeded_db("admin_read_batches");

    let cards = assemble_admin_cards(
        reading_cards_from_sets(row_sets(&db, READING_CARDS_BATCH)).expect("card rows parse"),
    );
    assert_eq!(cards.len(), 78);
    assert!(cards.iter().all(|c| c.meanings.len() == 6 && c.details.len() == 6));
    assert_eq!(cards.iter().filter(|c| c.art.is_some()).count(), 74);

    let art = assemble_admin_card_art(
        card_art_from_sets(row_sets(&db, CARD_ART_BATCH)).expect("art rows parse"),
    );
    assert_eq!(art.len(), 74);
    let card_art: HashMap<&str, Option<&str>> = cards
        .iter()
        .map(|c| (c.id.as_str(), c.art.as_deref()))
        .collect();
    assert!(art
        .iter()
        .all(|a| card_art[a.id.as_str()] == Some(a.art.as_str())));

    let daily = assemble_admin_daily(
        daily_from_sets(row_sets(&db, DAILY_CARDS_BATCH)).expect("daily rows parse"),
    );
    assert_eq!(daily.cards.len(), 78);
    let seed: Value =
        serde_json::from_str(include_str!("../../../seed/daily.json")).expect("seed daily.json");
    let expected: HashMap<&str, Value> = seed["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["card_id"].as_str().unwrap(),
                c.get("missing_fields").cloned().unwrap_or(Value::Array(Vec::new())),
            )
        })
        .collect();
    for entry in &daily.cards {
        assert_eq!(
            serde_json::to_value(entry.missing_fields.as_ref().unwrap()).unwrap(),
            expected[entry.card_id.as_str()],
            "missing_fields of {}",
            entry.card_id
        );
    }

    let config = assemble_admin_reading_config(
        reading_config_from_sets(row_sets(&db, READING_CONFIG_BATCH)).expect("config rows parse"),
    );
    assert_eq!(config.categories.len(), 4);
    assert_eq!(config.situations.len(), 9);
    assert_eq!(config.suggestions.len(), 12);
    assert_eq!(config.positions.len(), 3);
    assert_eq!(config.love_statuses.len(), 6);
    assert!(config.situations.iter().all(|s| s.category.as_deref() != Some("love")));
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn anchored_update_writes_data_audit_and_bump_together() {
    let db = seeded_db("anchored_update_applied");
    let audit_id = new_audit_id();
    let sets = run_stmts(&db, &position_update_batch("past", &audit_id)).expect("batch runs");
    assert!(applied(&sets));

    let label = db.query("SELECT label FROM positions WHERE \"key\" = 'past'");
    assert_eq!(label[0]["label"], "Changed");
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["id"], audit_id.as_str());
    assert_eq!(audit[0]["actor_user_id"], "u-admin");
    assert_eq!(audit[0]["event_type"], "master_data.position.update");
    assert_eq!(audit[0]["target_id"], "past");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"position","key":"past","action":"update","changed_fields":["label"]}"#
    );
    assert_eq!(audit[0]["created_at"], 1_795_194_000_i64);
    assert_eq!(
        daily_meta(&db),
        ("daily-v1-draft-2026-11-21".to_string(), "2026-11-21".to_string())
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn anchored_update_of_a_missing_key_changes_nothing() {
    let db = seeded_db("anchored_update_missing");
    let before = snapshot(&db);
    let sets = run_stmts(&db, &position_update_batch("nope", &new_audit_id())).expect("batch runs");
    assert!(!applied(&sets));
    assert_eq!(snapshot(&db), before);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn forced_audit_failure_rolls_back_the_whole_batch() {
    let db = seeded_db("forced_audit_failure");
    force_audit_failure(&db);
    let before = snapshot(&db);
    let err = run_stmts(&db, &position_update_batch("past", &new_audit_id())).unwrap_err();
    assert!(err.contains("forced audit failure"), "{err}");
    assert_eq!(classify_d1_error(&err, WriteKind::Upsert), WriteFailure::Other);
    assert_eq!(snapshot(&db), before);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn constraint_errors_from_real_d1_classify() {
    let db = seeded_db("constraint_classification");
    let before = snapshot(&db);
    let duplicate = SqlStmt::new(
        INSERT_CATEGORY,
        vec![text("work"), text("Work"), text("*"), text("Hint"), SqlParam::Int(9)],
    );
    let err = run_stmts(&db, &[duplicate]).unwrap_err();
    assert_eq!(classify_d1_error(&err, WriteKind::Upsert), WriteFailure::Duplicate, "{err}");

    let missing = SqlStmt::new(
        INSERT_SITUATION,
        vec![text("zz_new"), text("nope"), text("Label"), SqlParam::Int(1)],
    );
    let err = run_stmts(&db, &[missing]).unwrap_err();
    assert_eq!(
        classify_d1_error(&err, WriteKind::Upsert),
        WriteFailure::MissingReference,
        "{err}"
    );

    let referenced = SqlStmt::new(DELETE_CARD, vec![text("the-fool")]);
    let err = run_stmts(&db, &[referenced]).unwrap_err();
    assert_eq!(
        classify_d1_error(&err, WriteKind::Delete),
        WriteFailure::ReferencedDelete,
        "{err}"
    );
    assert_eq!(snapshot(&db), before);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn daily_bump_sql_agrees_with_bump_version() {
    let db = seeded_db("daily_bump_agreement");
    for version in ["daily-v1-draft-2026-10-20", "daily-v1", "2026-10-20", ""] {
        run_stmts(&db, &[SqlStmt::new(SET_DAILY_VERSION, vec![text(version)])])
            .expect("version set");
        let sets = run_stmts(&db, &position_update_batch("past", &new_audit_id()))
            .expect("batch runs");
        assert!(applied(&sets));
        let (stored, updated) = daily_meta(&db);
        assert_eq!(stored, bump_version(version, "2026-11-21"), "version {version:?}");
        assert_eq!(updated, "2026-11-21");
    }
}
```
Every test carries the same ignore reason, as the code standards require for D1 tests.

## 4. Red
```bash
make seed-build
cargo test -p backend-admin --test d1_write -- --ignored --test-threads=1
```
Expected before the `d1-local` dev-dependency is added: FAIL to compile with `error[E0433]: failed to resolve: use of undeclared crate or module `d1_local``. After adding it, temporarily change `WHERE changes() = 1` in `admin/src/master_data/write.rs` to `WHERE 1 = 1` and rerun: `anchored_update_of_a_missing_key_changes_nothing` FAILS (the audit row and the daily bump persist for a missing key) and the other 5 pass. Restore the line.

## 5. Implementation

### File: `Makefile`
1. Append to the line `.PHONY: test-d1-read smoke-local` so it reads:
```make
.PHONY: test-d1-read smoke-local test-d1-write
```
2. Directly below the recipe-less line `test-d1: test-d1-read`, add:
```make

# Runs the admin master-data SQL (admin read batches, anchored write batch, daily bump, error
# classification) on isolated local D1 under target/tmp/d1 through the d1-local crate, with
# the real migrations and seed. Plans p2, p3 and p4 add their modules to the same binary.
test-d1-write: seed-build ## Run the admin master-data SQL against a real local D1 (SQLite)
	cargo test -p backend-admin --test d1_write -- --ignored --test-threads=1

test-d1: test-d1-write
```
The recipe line starts with a tab. CI already runs `make test-d1` in the `d1-tests` job, so no workflow change is needed.

## 6. Green + standards check
```bash
make test-d1-write
cargo test -p backend-admin
cargo fmt --all && cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make check
```
Expected: `make test-d1-write` ends with `test result: ok. 6 passed; 0 failed`; `cargo test -p backend-admin` shows the 6 `d1_write` tests as ignored; fmt, clippy and `make check` clean. Remove `backend/target/tmp/d1/` afterwards if disk space matters (it is gitignored under `target/`).
