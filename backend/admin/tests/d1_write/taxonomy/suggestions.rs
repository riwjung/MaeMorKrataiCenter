use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::suggestions::{
    create_suggestion_stmts, delete_suggestion_stmts, update_suggestion_stmts,
};
use backend_admin::master_data::model::SuggestionRecord;

fn suggestion(id: &str, category: Option<&str>) -> SuggestionRecord {
    SuggestionRecord {
        id: id.to_string(),
        category: category.map(ToString::to_string),
        text: "A question".to_string(),
        sort_order: 40,
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_writes_the_row_and_one_audit_row() {
    let db = seeded_db("tax_sug_create");
    let id = "3f2b8c1e-5d4a-4c1b-9e7a-0a1b2c3d4e5f";
    run_stmts(
        &db,
        &create_suggestion_stmts(&ctx(), &suggestion(id, Some("work")), "audit-1"),
    )
    .expect("create applies");
    let rows = db.query(&format!(
        "SELECT category, text, sort_order FROM suggestions WHERE id = '{id}'"
    ));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["category"], "work");
    assert_eq!(rows[0]["sort_order"], 40);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.suggestion.create");
    assert_eq!(audit[0]["target_id"], id);
    assert_eq!(
        audit[0]["metadata_json"],
        format!(
            r#"{{"entity":"suggestion","key":"{id}","action":"create","changed_fields":["category","sort_order","text"]}}"#
        )
        .as_str()
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_a_missing_category_fails_the_foreign_key_and_rolls_back() {
    let db = seeded_db("tax_sug_fk");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(
        &db,
        &create_suggestion_stmts(&ctx(), &suggestion("new-1", Some("nope")), "audit-1"),
    )
    .expect_err("missing category must fail");
    assert!(err.contains("FOREIGN KEY constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_a_null_category_stores_null() {
    let db = seeded_db("tax_sug_null");
    run_stmts(
        &db,
        &create_suggestion_stmts(&ctx(), &suggestion("new-1", None), "audit-1"),
    )
    .expect("create applies");
    let rows = db.query("SELECT category FROM suggestions WHERE id = 'new-1'");
    assert!(rows[0]["category"].is_null());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_an_existing_id_is_rejected_and_rolls_back() {
    let db = seeded_db("tax_sug_duplicate");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(
        &db,
        &create_suggestion_stmts(&ctx(), &suggestion("work-1", Some("work")), "audit-1"),
    )
    .expect_err("duplicate id must fail");
    assert!(err.contains("UNIQUE constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_changes_the_row_and_audits_the_changed_fields() {
    let db = seeded_db("tax_sug_update");
    run_stmts(
        &db,
        &update_suggestion_stmts(
            &ctx(),
            &suggestion("work-1", Some("money")),
            vec![
                "category".to_string(),
                "sort_order".to_string(),
                "text".to_string(),
            ],
            "audit-1",
        ),
    )
    .expect("update applies");
    let rows = db.query("SELECT category, text, sort_order FROM suggestions WHERE id = 'work-1'");
    assert_eq!(rows[0]["category"], "money");
    assert_eq!(rows[0]["text"], "A question");
    assert_eq!(rows[0]["sort_order"], 40);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.suggestion.update");
    assert_eq!(audit[0]["target_id"], "work-1");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_of_a_missing_id_writes_nothing() {
    let db = seeded_db("tax_sug_update_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(
        &db,
        &update_suggestion_stmts(
            &ctx(),
            &suggestion("nope", None),
            vec!["text".to_string()],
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
    let db = seeded_db("tax_sug_delete");
    run_stmts(&db, &delete_suggestion_stmts(&ctx(), "work-1", "audit-1")).expect("delete applies");
    assert!(db
        .query("SELECT 1 AS n FROM suggestions WHERE id = 'work-1'")
        .is_empty());
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.suggestion.delete");
    assert_eq!(audit[0]["target_id"], "work-1");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_of_a_missing_id_writes_no_audit_row() {
    let db = seeded_db("tax_sug_delete_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &delete_suggestion_stmts(&ctx(), "nope", "audit-1")).expect("no SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_failing_audit_insert_rolls_back_the_create() {
    let db = seeded_db("tax_sug_create_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    assert!(run_stmts(
        &db,
        &create_suggestion_stmts(&ctx(), &suggestion("new-1", None), "audit-1")
    )
    .is_err());
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
}
