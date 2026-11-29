use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::situations::{
    create_situation_stmts, delete_situation_stmts, update_situation_stmts,
};
use backend_admin::master_data::model::SituationWrite;

fn situation(key: &str, category: Option<&str>) -> SituationWrite {
    SituationWrite {
        key: key.to_string(),
        category: category.map(ToString::to_string),
        label: "Job".to_string(),
        sort_order: 40,
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_writes_the_row_and_one_audit_row() {
    let db = seeded_db("tax_sit_create");
    run_stmts(
        &db,
        &create_situation_stmts(&ctx(), &situation("side_job", Some("work")), "audit-1"),
    )
    .expect("create applies");
    let rows =
        db.query(r#"SELECT category, label, sort_order FROM situations WHERE "key" = 'side_job'"#);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["category"], "work");
    assert_eq!(rows[0]["sort_order"], 40);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.situation.create");
    assert_eq!(audit[0]["target_id"], "side_job");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"situation","key":"side_job","action":"create","changed_fields":["category","key","label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_a_missing_category_fails_the_foreign_key_and_rolls_back() {
    let db = seeded_db("tax_sit_fk");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(
        &db,
        &create_situation_stmts(&ctx(), &situation("side_job", Some("nope")), "audit-1"),
    )
    .expect_err("missing category must fail");
    assert!(err.contains("FOREIGN KEY constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_a_null_category_stores_null() {
    let db = seeded_db("tax_sit_null");
    run_stmts(
        &db,
        &create_situation_stmts(&ctx(), &situation("side_job", None), "audit-1"),
    )
    .expect("create applies");
    let rows = db.query(r#"SELECT category FROM situations WHERE "key" = 'side_job'"#);
    assert!(rows[0]["category"].is_null());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_an_existing_key_is_rejected_and_rolls_back() {
    let db = seeded_db("tax_sit_duplicate");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(
        &db,
        &create_situation_stmts(&ctx(), &situation("current_job", Some("work")), "audit-1"),
    )
    .expect_err("duplicate key must fail");
    assert!(err.contains("UNIQUE constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_moves_the_category_and_audits_it() {
    let db = seeded_db("tax_sit_update");
    run_stmts(
        &db,
        &update_situation_stmts(
            &ctx(),
            &situation("current_job", Some("money")),
            vec![
                "category".to_string(),
                "label".to_string(),
                "sort_order".to_string(),
            ],
            "audit-1",
        ),
    )
    .expect("update applies");
    let rows = db
        .query(r#"SELECT category, label, sort_order FROM situations WHERE "key" = 'current_job'"#);
    assert_eq!(rows[0]["category"], "money");
    assert_eq!(rows[0]["label"], "Job");
    assert_eq!(rows[0]["sort_order"], 40);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.situation.update");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_of_a_missing_key_writes_nothing() {
    let db = seeded_db("tax_sit_update_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(
        &db,
        &update_situation_stmts(
            &ctx(),
            &situation("nope", None),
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
    let db = seeded_db("tax_sit_delete");
    run_stmts(
        &db,
        &delete_situation_stmts(&ctx(), "current_job", "audit-1"),
    )
    .expect("delete applies");
    assert!(db
        .query(r#"SELECT 1 AS n FROM situations WHERE "key" = 'current_job'"#)
        .is_empty());
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.situation.delete");
    assert_eq!(audit[0]["target_id"], "current_job");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"situation","key":"current_job","action":"delete","changed_fields":[]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_of_a_missing_key_writes_no_audit_row() {
    let db = seeded_db("tax_sit_delete_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &delete_situation_stmts(&ctx(), "nope", "audit-1")).expect("no SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_failing_audit_insert_rolls_back_the_delete() {
    let db = seeded_db("tax_sit_delete_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    assert!(run_stmts(
        &db,
        &delete_situation_stmts(&ctx(), "current_job", "audit-1")
    )
    .is_err());
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
}
