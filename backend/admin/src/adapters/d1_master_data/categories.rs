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
use crate::master_data::store::not_implemented;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};

const INSERT_CATEGORY_SQL: &str =
    r#"INSERT INTO categories ("key", label, icon, hint, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)"#;
const UPDATE_CATEGORY_SQL: &str =
    r#"UPDATE categories SET label = ?2, icon = ?3, hint = ?4, sort_order = ?5 WHERE "key" = ?1"#;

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

/// p1's stub, unchanged: `mod.rs` still delegates here. Task 06 replaces it (and then removes the
/// `not_implemented` import).
pub async fn delete_category(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_category"))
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
}
