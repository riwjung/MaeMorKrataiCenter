use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::categories::{
    create_category_stmts, delete_category_stmts, update_category_stmts,
};
use backend_admin::adapters::d1_master_data::positions::{
    create_position_stmts, delete_position_stmts, update_position_stmts,
};
use backend_admin::adapters::d1_master_data::situations::{
    create_situation_stmts, delete_situation_stmts, update_situation_stmts,
};
use backend_admin::adapters::d1_master_data::stmt::SqlStmt;
use backend_admin::adapters::d1_master_data::suggestions::{
    create_suggestion_stmts, delete_suggestion_stmts, update_suggestion_stmts,
};
use backend_admin::master_data::model::{
    CategoryWrite, PositionWrite, SituationWrite, SuggestionRecord,
};

fn category(key: &str) -> CategoryWrite {
    CategoryWrite {
        key: key.to_string(),
        label: "Changed".to_string(),
        icon: "C".to_string(),
        hint: "Hint".to_string(),
        sort_order: 60,
    }
}

fn situation(key: &str) -> SituationWrite {
    SituationWrite {
        key: key.to_string(),
        category: Some("work".to_string()),
        label: "Changed".to_string(),
        sort_order: 60,
    }
}

fn suggestion(id: &str) -> SuggestionRecord {
    SuggestionRecord {
        id: id.to_string(),
        category: None,
        text: "Changed".to_string(),
        sort_order: 60,
    }
}

fn position(key: &str) -> PositionWrite {
    PositionWrite {
        key: key.to_string(),
        label: "Changed".to_string(),
        sort_order: 60,
    }
}

/// Every taxonomy write, aimed at records that exist in the seed (or are new for creates).
fn all_writes() -> Vec<(&'static str, Vec<SqlStmt>)> {
    let ctx = ctx();
    vec![
        (
            "create category",
            create_category_stmts(&ctx, &category("play"), "audit-1"),
        ),
        (
            "update category",
            update_category_stmts(
                &ctx,
                &category("work"),
                vec!["label".to_string()],
                "audit-1",
            ),
        ),
        (
            "delete category",
            delete_category_stmts(&ctx, "work", "audit-1"),
        ),
        (
            "create situation",
            create_situation_stmts(&ctx, &situation("side_job"), "audit-1"),
        ),
        (
            "update situation",
            update_situation_stmts(
                &ctx,
                &situation("current_job"),
                vec!["label".to_string()],
                "audit-1",
            ),
        ),
        (
            "delete situation",
            delete_situation_stmts(&ctx, "current_job", "audit-1"),
        ),
        (
            "create suggestion",
            create_suggestion_stmts(&ctx, &suggestion("new-1"), "audit-1"),
        ),
        (
            "update suggestion",
            update_suggestion_stmts(
                &ctx,
                &suggestion("work-1"),
                vec!["text".to_string()],
                "audit-1",
            ),
        ),
        (
            "delete suggestion",
            delete_suggestion_stmts(&ctx, "work-1", "audit-1"),
        ),
        (
            "create position",
            create_position_stmts(&ctx, &position("earlier"), "audit-1"),
        ),
        (
            "update position",
            update_position_stmts(
                &ctx,
                &position("past"),
                vec!["label".to_string()],
                "audit-1",
            ),
        ),
        (
            "delete position",
            delete_position_stmts(&ctx, "past", "audit-1"),
        ),
    ]
}

#[test]
fn statement_budget_of_every_taxonomy_write_stays_small() {
    for (name, stmts) in all_writes() {
        let expected = if name == "delete category" { 6 } else { 2 };
        assert_eq!(stmts.len(), expected, "{name}");
        assert!(stmts.len() <= 12, "{name}");
        for stmt in &stmts {
            assert!(!stmt.sql.is_empty(), "{name}");
            assert!(stmt.params.len() <= 6, "{name}");
        }
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_25_a_failing_audit_insert_rolls_back_every_taxonomy_write() {
    let db = seeded_db("tax_cross_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    for (name, stmts) in all_writes() {
        assert!(
            run_stmts(&db, &stmts).is_err(),
            "{name}: the forced audit failure must fail the batch"
        );
    }
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}
