use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::positions::{
    create_position_stmts, delete_position_stmts, update_position_stmts,
};
use backend_admin::master_data::model::PositionWrite;

fn position(key: &str) -> PositionWrite {
    PositionWrite {
        key: key.to_string(),
        label: "Before".to_string(),
        sort_order: 5,
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_writes_the_row_and_one_audit_row() {
    let db = seeded_db("tax_pos_create");
    run_stmts(
        &db,
        &create_position_stmts(&ctx(), &position("earlier"), "audit-1"),
    )
    .expect("create applies");
    let rows = db.query(r#"SELECT label, sort_order FROM positions WHERE "key" = 'earlier'"#);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["label"], "Before");
    assert_eq!(rows[0]["sort_order"], 5);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.position.create");
    assert_eq!(audit[0]["target_id"], "earlier");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"position","key":"earlier","action":"create","changed_fields":["key","label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_an_existing_key_is_rejected_and_rolls_back() {
    let db = seeded_db("tax_pos_duplicate");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(
        &db,
        &create_position_stmts(&ctx(), &position("past"), "audit-1"),
    )
    .expect_err("duplicate key must fail");
    assert!(err.contains("UNIQUE constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_changes_the_row_and_audits_the_changed_fields() {
    let db = seeded_db("tax_pos_update");
    run_stmts(
        &db,
        &update_position_stmts(
            &ctx(),
            &position("past"),
            vec!["label".to_string(), "sort_order".to_string()],
            "audit-1",
        ),
    )
    .expect("update applies");
    let rows = db.query(r#"SELECT label, sort_order FROM positions WHERE "key" = 'past'"#);
    assert_eq!(rows[0]["label"], "Before");
    assert_eq!(rows[0]["sort_order"], 5);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"position","key":"past","action":"update","changed_fields":["label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_of_a_missing_key_writes_nothing() {
    let db = seeded_db("tax_pos_update_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(
        &db,
        &update_position_stmts(
            &ctx(),
            &position("nope"),
            vec!["label".to_string()],
            "audit-1",
        ),
    )
    .expect("an update that matches no row is not an SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_removes_the_row_and_writes_one_audit_row() {
    let db = seeded_db("tax_pos_delete");
    run_stmts(&db, &delete_position_stmts(&ctx(), "past", "audit-1")).expect("delete applies");
    assert!(db
        .query(r#"SELECT 1 AS n FROM positions WHERE "key" = 'past'"#)
        .is_empty());
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.position.delete");
    assert_eq!(audit[0]["target_id"], "past");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_of_a_missing_key_writes_no_audit_row() {
    let db = seeded_db("tax_pos_delete_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &delete_position_stmts(&ctx(), "nope", "audit-1")).expect("no SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_failing_audit_insert_rolls_back_the_update() {
    let db = seeded_db("tax_pos_update_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    assert!(run_stmts(
        &db,
        &update_position_stmts(
            &ctx(),
            &position("past"),
            vec!["label".to_string()],
            "audit-1"
        )
    )
    .is_err());
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
}
