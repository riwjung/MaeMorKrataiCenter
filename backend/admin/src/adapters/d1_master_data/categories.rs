//! D1 statements and store functions for categories (SPEC-002b p2).
//!
//! Every write is one of p1's anchored batches: the main statement first (one row changed when
//! valid), then `audit_stmt` (`WHERE changes() = 1`), run with `run_guarded`. `Ok(false)` means the
//! record does not exist (404); a duplicate key or a missing category fails the batch and p1's error
//! map answers 409 or 400.

use super::error_map::WriteKind;
use super::read;
use super::stmt::{SqlParam, SqlStmt};
use super::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::CategoryWrite;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};

const INSERT_CATEGORY_SQL: &str =
    r#"INSERT INTO categories ("key", label, icon, hint, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)"#;
const UPDATE_CATEGORY_SQL: &str =
    r#"UPDATE categories SET label = ?2, icon = ?3, hint = ?4, sort_order = ?5 WHERE "key" = ?1"#;
const DELETE_CATEGORY_SQL: &str = r#"DELETE FROM categories WHERE "key" = ?1"#;
const MOVE_SITUATIONS_SQL: &str = r#"UPDATE situations SET category = NULL WHERE category = ?1"#;
const MOVE_SUGGESTIONS_SQL: &str = r#"UPDATE suggestions SET category = NULL WHERE category = ?1"#;
/// One `update` audit row per situation of the category (`?1` actor, `?2` time, `?3` category key).
/// The id is a UUID-shaped string (version nibble 4) built from `randomblob`. The metadata equals
/// `AuditSpec::metadata_json()` for the same record; a D1 test compares both.
const AUDIT_MOVED_SITUATIONS_SQL: &str = r#"INSERT INTO audit_events (id, actor_user_id, event_type, target_id, metadata_json, created_at) SELECT lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4' || substr(lower(hex(randomblob(2))), 2) || '-' || substr('89ab', 1 + (random() & 3), 1) || substr(lower(hex(randomblob(2))), 2) || '-' || lower(hex(randomblob(6))), ?1, 'master_data.situation.update', s."key", json_object('entity', 'situation', 'key', s."key", 'action', 'update', 'changed_fields', json_array('category')), ?2 FROM situations s WHERE s.category = ?3 ORDER BY s.sort_order, s."key""#;
/// Same for the suggestions of the category, ordered by `sort_order` then id.
const AUDIT_MOVED_SUGGESTIONS_SQL: &str = r#"INSERT INTO audit_events (id, actor_user_id, event_type, target_id, metadata_json, created_at) SELECT lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4' || substr(lower(hex(randomblob(2))), 2) || '-' || substr('89ab', 1 + (random() & 3), 1) || substr(lower(hex(randomblob(2))), 2) || '-' || lower(hex(randomblob(6))), ?1, 'master_data.suggestion.update', s.id, json_object('entity', 'suggestion', 'key', s.id, 'action', 'update', 'changed_fields', json_array('category')), ?2 FROM suggestions s WHERE s.category = ?3 ORDER BY s.sort_order, s.id"#;

fn record_params(body: &CategoryWrite) -> Vec<SqlParam> {
    vec![
        SqlParam::Text(body.key.clone()),
        SqlParam::Text(body.label.clone()),
        SqlParam::Text(body.icon.clone()),
        SqlParam::Text(body.hint.clone()),
        SqlParam::Int(body.sort_order),
    ]
}

pub fn create_category_stmts(ctx: &WriteCtx, body: &CategoryWrite, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Category,
        action: Action::Create,
        key: body.key.clone(),
        changed_fields: all_fields(body, &[]),
    };
    vec![
        SqlStmt::new(INSERT_CATEGORY_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn update_category_stmts(
    ctx: &WriteCtx,
    body: &CategoryWrite,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Category,
        action: Action::Update,
        key: body.key.clone(),
        changed_fields,
    };
    vec![
        SqlStmt::new(UPDATE_CATEGORY_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

/// D10: writes one audit row per situation and suggestion of the category, moves them to
/// `category = NULL`, deletes the category (the main statement, index 4) and writes the category's
/// own delete row with `audit_stmt` (`WHERE changes() = 1`). Six statements whatever the number of
/// items. The first four statements are no-ops for a missing category (nothing references it), so a
/// 404 writes no row. `run_guarded` appends the applied probe.
pub fn delete_category_stmts(ctx: &WriteCtx, key: &str, audit_id: &str) -> Vec<SqlStmt> {
    let moved_params = || {
        vec![
            SqlParam::Text(ctx.actor_user_id.clone()),
            SqlParam::Int(i64::try_from(ctx.now_secs).unwrap_or(i64::MAX)),
            SqlParam::Text(key.to_string()),
        ]
    };
    let spec = AuditSpec {
        entity: Entity::Category,
        action: Action::Delete,
        key: key.to_string(),
        changed_fields: Vec::new(),
    };
    vec![
        SqlStmt::new(AUDIT_MOVED_SITUATIONS_SQL, moved_params()),
        SqlStmt::new(AUDIT_MOVED_SUGGESTIONS_SQL, moved_params()),
        SqlStmt::new(MOVE_SITUATIONS_SQL, vec![SqlParam::Text(key.to_string())]),
        SqlStmt::new(MOVE_SUGGESTIONS_SQL, vec![SqlParam::Text(key.to_string())]),
        SqlStmt::new(DELETE_CATEGORY_SQL, vec![SqlParam::Text(key.to_string())]),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub async fn create_category(
    db: &D1MasterData,
    ctx: &WriteCtx,
    body: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    let audit_id = new_audit_id();
    let stmts = create_category_stmts(ctx, &body, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::internal("create category was not applied"))
    }
}

pub async fn update_category(
    db: &D1MasterData,
    ctx: &WriteCtx,
    key: &str,
    body: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    if key != body.key {
        return Err(AppError::validation_failed("Path key and body key differ."));
    }
    let config = read::admin_reading_config(db).await?;
    let Some(stored) = config.categories.iter().find(|r| r.key == key) else {
        return Err(AppError::not_found("Category not found."));
    };
    let fields = changed_fields(stored, &body, &[]);
    let audit_id = new_audit_id();
    let stmts = update_category_stmts(ctx, &body, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::not_found("Category not found."))
    }
}

pub async fn delete_category(db: &D1MasterData, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = delete_category_stmts(ctx, key, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        Ok(())
    } else {
        Err(AppError::not_found("Category not found."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master_data::write::AUDIT_AFTER_MAIN_SQL;

    fn ctx() -> WriteCtx {
        WriteCtx {
            actor_user_id: "u-admin".to_string(),
            request_id: "req-test".to_string(),
            now_secs: 1_700_000_000,
            today: "2023-11-14".to_string(),
        }
    }

    fn category() -> CategoryWrite {
        CategoryWrite {
            key: "work".to_string(),
            label: "Work".to_string(),
            icon: "W".to_string(),
            hint: "Hint".to_string(),
            sort_order: 20,
        }
    }

    #[test]
    fn create_category_stmts_have_the_insert_then_the_anchored_audit_row() {
        let stmts = create_category_stmts(&ctx(), &category(), "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("INSERT INTO categories"));
        assert_eq!(stmts[0].params.len(), 5);
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
        assert_eq!(stmts[1].params.len(), 6);
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"category","key":"work","action":"create","changed_fields":["hint","icon","key","label","sort_order"]}"#
        ));
    }

    #[test]
    fn update_category_stmts_have_the_update_then_the_anchored_audit_row() {
        let stmts =
            update_category_stmts(&ctx(), &category(), vec!["label".to_string()], "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("UPDATE categories SET"));
        assert_eq!(stmts[0].params.len(), 5);
        assert!(matches!(
            &stmts[1].params[2],
            SqlParam::Text(t) if t == "master_data.category.update"
        ));
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"category","key":"work","action":"update","changed_fields":["label"]}"#
        ));
    }

    #[test]
    fn delete_category_stmts_run_the_moves_before_the_anchored_delete_in_six_statements() {
        let stmts = delete_category_stmts(&ctx(), "work", "audit-1");
        assert_eq!(stmts.len(), 6);
        assert!(stmts[0].sql.contains("'master_data.situation.update'"));
        assert!(stmts[0]
            .sql
            .contains("FROM situations s WHERE s.category = ?3"));
        assert!(stmts[1].sql.contains("'master_data.suggestion.update'"));
        assert!(stmts[1]
            .sql
            .contains("FROM suggestions s WHERE s.category = ?3"));
        assert!(stmts[2]
            .sql
            .starts_with("UPDATE situations SET category = NULL"));
        assert!(stmts[3]
            .sql
            .starts_with("UPDATE suggestions SET category = NULL"));
        assert!(stmts[4].sql.starts_with("DELETE FROM categories"));
        assert_eq!(stmts[5].sql, AUDIT_AFTER_MAIN_SQL);
        let counts: Vec<usize> = stmts.iter().map(|s| s.params.len()).collect();
        assert_eq!(counts, vec![3, 3, 1, 1, 1, 6]);
        assert!(matches!(
            &stmts[5].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"category","key":"work","action":"delete","changed_fields":[]}"#
        ));
    }
}
