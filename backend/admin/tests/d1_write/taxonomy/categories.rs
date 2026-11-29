use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::categories::{
    create_category_stmts, update_category_stmts,
};
use backend_admin::master_data::model::CategoryWrite;

fn category(key: &str) -> CategoryWrite {
    CategoryWrite {
        key: key.to_string(),
        label: "Play".to_string(),
        icon: "P".to_string(),
        hint: "Hint".to_string(),
        sort_order: 50,
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_writes_the_row_and_one_audit_row() {
    let db = seeded_db("tax_cat_create");
    run_stmts(
        &db,
        &create_category_stmts(&ctx(), &category("play"), "audit-1"),
    )
    .expect("create applies");

    let rows =
        db.query(r#"SELECT label, icon, hint, sort_order FROM categories WHERE "key" = 'play'"#);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["label"], "Play");
    assert_eq!(rows[0]["sort_order"], 50);

    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.category.create");
    assert_eq!(audit[0]["target_id"], "play");
    assert_eq!(audit[0]["actor_user_id"], "u-admin");
    assert_eq!(audit[0]["created_at"], 1_700_000_000);
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"category","key":"play","action":"create","changed_fields":["hint","icon","key","label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_an_existing_key_is_rejected_and_rolls_back() {
    let db = seeded_db("tax_cat_duplicate");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(
        &db,
        &create_category_stmts(&ctx(), &category("work"), "audit-1"),
    )
    .expect_err("duplicate key must fail");
    assert!(err.contains("UNIQUE constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_writes_the_row_and_the_audit_row() {
    let db = seeded_db("tax_cat_update");
    let body = category("work");
    run_stmts(
        &db,
        &update_category_stmts(
            &ctx(),
            &body,
            vec![
                "hint".to_string(),
                "icon".to_string(),
                "label".to_string(),
                "sort_order".to_string(),
            ],
            "audit-1",
        ),
    )
    .expect("update applies");

    let rows =
        db.query(r#"SELECT label, icon, hint, sort_order FROM categories WHERE "key" = 'work'"#);
    assert_eq!(rows[0]["label"], "Play");
    assert_eq!(rows[0]["icon"], "P");
    assert_eq!(rows[0]["sort_order"], 50);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.category.update");
    assert_eq!(audit[0]["target_id"], "work");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"category","key":"work","action":"update","changed_fields":["hint","icon","label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_of_a_missing_key_writes_no_row_and_no_audit_row() {
    let db = seeded_db("tax_cat_update_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(
        &db,
        &update_category_stmts(
            &ctx(),
            &category("nope"),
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
fn a_failing_audit_insert_rolls_back_the_update() {
    let db = seeded_db("tax_cat_update_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    let result = run_stmts(
        &db,
        &update_category_stmts(
            &ctx(),
            &category("work"),
            vec!["label".to_string()],
            "audit-1",
        ),
    );
    assert!(
        result.is_err(),
        "the forced audit failure must fail the batch"
    );
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}
