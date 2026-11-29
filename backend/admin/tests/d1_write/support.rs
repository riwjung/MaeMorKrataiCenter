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
