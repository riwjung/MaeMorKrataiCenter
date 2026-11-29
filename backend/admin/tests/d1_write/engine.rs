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
use backend_admin::master_data::write::{
    audit_stmt, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};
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
    assert!(cards
        .iter()
        .all(|c| c.meanings.len() == 6 && c.details.len() == 6));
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
                c.get("missing_fields")
                    .cloned()
                    .unwrap_or(Value::Array(Vec::new())),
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
    assert!(config
        .situations
        .iter()
        .all(|s| s.category.as_deref() != Some("love")));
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
        (
            "daily-v1-draft-2026-11-21".to_string(),
            "2026-11-21".to_string()
        )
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
    assert_eq!(
        classify_d1_error(&err, WriteKind::Upsert),
        WriteFailure::Other
    );
    assert_eq!(snapshot(&db), before);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn constraint_errors_from_real_d1_classify() {
    let db = seeded_db("constraint_classification");
    let before = snapshot(&db);
    let duplicate = SqlStmt::new(
        INSERT_CATEGORY,
        vec![
            text("work"),
            text("Work"),
            text("*"),
            text("Hint"),
            SqlParam::Int(9),
        ],
    );
    let err = run_stmts(&db, &[duplicate]).unwrap_err();
    assert_eq!(
        classify_d1_error(&err, WriteKind::Upsert),
        WriteFailure::Duplicate,
        "{err}"
    );

    let missing = SqlStmt::new(
        INSERT_SITUATION,
        vec![
            text("zz_new"),
            text("nope"),
            text("Label"),
            SqlParam::Int(1),
        ],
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
        let sets =
            run_stmts(&db, &position_update_batch("past", &new_audit_id())).expect("batch runs");
        assert!(applied(&sets));
        let (stored, updated) = daily_meta(&db);
        assert_eq!(
            stored,
            bump_version(version, "2026-11-21"),
            "version {version:?}"
        );
        assert_eq!(updated, "2026-11-21");
    }
}
