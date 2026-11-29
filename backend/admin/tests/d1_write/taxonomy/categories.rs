use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::categories::{
    create_category_stmts, delete_category_stmts, update_category_stmts,
};
use backend_admin::master_data::model::CategoryWrite;
use backend_admin::master_data::write::{Action, AuditSpec, Entity};
use std::collections::HashSet;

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

fn assert_uuid_shaped(id: &str) {
    let bytes = id.as_bytes();
    assert_eq!(bytes.len(), 36, "id: {id}");
    for index in [8, 13, 18, 23] {
        assert_eq!(bytes[index], b'-', "id: {id}");
    }
    assert_eq!(bytes[14], b'4', "id: {id}");
    assert!(
        id.chars().all(|c| c == '-' || c.is_ascii_hexdigit()),
        "id: {id}"
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_21_deleting_work_writes_seven_audit_rows_and_uncategorizes_its_items() {
    let db = seeded_db("tax_cat_delete_work");
    run_stmts(&db, &delete_category_stmts(&ctx(), "work", "audit-1")).expect("delete applies");

    assert!(db
        .query(r#"SELECT 1 AS n FROM categories WHERE "key" = 'work'"#)
        .is_empty());
    let uncategorized_situations =
        db.query("SELECT COUNT(*) AS n FROM situations WHERE category IS NULL");
    assert_eq!(uncategorized_situations[0]["n"], 3);
    let uncategorized_suggestions =
        db.query("SELECT COUNT(*) AS n FROM suggestions WHERE category IS NULL");
    assert_eq!(uncategorized_suggestions[0]["n"], 3);
    let money = db.query("SELECT COUNT(*) AS n FROM situations WHERE category = 'money'");
    assert_eq!(money[0]["n"], 3);

    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 7);
    let targets = [
        "current_job",
        "job_seeking",
        "own_business",
        "work-1",
        "work-2",
        "work-3",
        "work",
    ];
    for (row, target) in audit.iter().zip(targets) {
        assert_eq!(row["target_id"], target);
        assert_eq!(row["actor_user_id"], "u-admin");
        assert_eq!(row["created_at"], 1_700_000_000);
    }
    for row in &audit[..3] {
        assert_eq!(row["event_type"], "master_data.situation.update");
    }
    for row in &audit[3..6] {
        assert_eq!(row["event_type"], "master_data.suggestion.update");
    }
    assert_eq!(audit[6]["event_type"], "master_data.category.delete");

    // The SQL-built metadata is byte-identical to the Rust-built metadata.
    for (row, target) in audit[..3].iter().zip(&targets[..3]) {
        let spec = AuditSpec {
            entity: Entity::Situation,
            action: Action::Update,
            key: (*target).to_string(),
            changed_fields: vec!["category".to_string()],
        };
        assert_eq!(
            row["metadata_json"],
            spec.metadata_json().to_string().as_str()
        );
    }
    for (row, target) in audit[3..6].iter().zip(&targets[3..6]) {
        let spec = AuditSpec {
            entity: Entity::Suggestion,
            action: Action::Update,
            key: (*target).to_string(),
            changed_fields: vec!["category".to_string()],
        };
        assert_eq!(
            row["metadata_json"],
            spec.metadata_json().to_string().as_str()
        );
    }
    let delete_spec = AuditSpec {
        entity: Entity::Category,
        action: Action::Delete,
        key: "work".to_string(),
        changed_fields: Vec::new(),
    };
    assert_eq!(
        audit[6]["metadata_json"],
        delete_spec.metadata_json().to_string().as_str()
    );

    let ids: HashSet<String> = audit
        .iter()
        .map(|row| row["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids.len(), 7, "audit ids must be distinct");
    // The six moved-item rows get `randomblob` UUIDs; the category's own row uses the passed id.
    for row in &audit[..6] {
        assert_uuid_shaped(row["id"].as_str().unwrap());
    }
    assert_eq!(audit[6]["id"], "audit-1");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_22_deleting_love_moves_love_suggestions_and_keeps_love_statuses_and_texts() {
    let db = seeded_db("tax_cat_delete_love");
    let texts = [
        "love_statuses",
        "card_meanings",
        "card_details",
        "daily_love_texts",
    ];
    let before = db.snapshot(&texts);
    run_stmts(&db, &delete_category_stmts(&ctx(), "love", "audit-1")).expect("delete applies");

    assert!(db
        .query(r#"SELECT 1 AS n FROM categories WHERE "key" = 'love'"#)
        .is_empty());
    let moved = db.query("SELECT id FROM suggestions WHERE category IS NULL ORDER BY id");
    let ids: Vec<&str> = moved.iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["love-1", "love-2", "love-3"]);
    let situations = db.query("SELECT COUNT(*) AS n FROM situations WHERE category IS NULL");
    assert_eq!(situations[0]["n"], 0);
    assert_eq!(db.snapshot(&texts), before);

    let audit = audit_rows(&db);
    let targets: Vec<&str> = audit
        .iter()
        .map(|r| r["target_id"].as_str().unwrap())
        .collect();
    assert_eq!(targets, ["love-1", "love-2", "love-3", "love"]);

    run_stmts(
        &db,
        &create_category_stmts(&ctx(), &category("love"), "audit-2"),
    )
    .expect("love can be created again");
    let again = db.query(r#"SELECT 1 AS n FROM categories WHERE "key" = 'love'"#);
    assert_eq!(again.len(), 1);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn deleting_a_missing_category_writes_nothing() {
    let db = seeded_db("tax_cat_delete_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &delete_category_stmts(&ctx(), "nope", "audit-1")).expect("no SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_failing_audit_insert_rolls_back_the_whole_delete() {
    let db = seeded_db("tax_cat_delete_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    assert!(run_stmts(&db, &delete_category_stmts(&ctx(), "work", "audit-1")).is_err());
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_plain_delete_of_a_referenced_category_violates_the_foreign_key() {
    let db = seeded_db("tax_cat_delete_fk");
    db.assert_rejected(
        r#"DELETE FROM categories WHERE "key" = 'work'"#,
        "FOREIGN KEY constraint failed",
    );
}
