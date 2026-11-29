//! D1 statements and store functions for situations. Love situations are derived from love statuses and never stored; the validator rejects `category: love` (SPEC-002b p2).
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
use crate::master_data::model::SituationWrite;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};

const INSERT_SITUATION_SQL: &str =
    r#"INSERT INTO situations ("key", category, label, sort_order) VALUES (?1, ?2, ?3, ?4)"#;
const UPDATE_SITUATION_SQL: &str =
    r#"UPDATE situations SET category = ?2, label = ?3, sort_order = ?4 WHERE "key" = ?1"#;
const DELETE_SITUATION_SQL: &str = r#"DELETE FROM situations WHERE "key" = ?1"#;

fn record_params(body: &SituationWrite) -> Vec<SqlParam> {
    vec![
        SqlParam::Text(body.key.clone()),
        SqlParam::opt_text(body.category.as_deref()),
        SqlParam::Text(body.label.clone()),
        SqlParam::Int(body.sort_order),
    ]
}

pub fn create_situation_stmts(
    ctx: &WriteCtx,
    body: &SituationWrite,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Situation,
        action: Action::Create,
        key: body.key.clone(),
        changed_fields: all_fields(body, &[]),
    };
    vec![
        SqlStmt::new(INSERT_SITUATION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn update_situation_stmts(
    ctx: &WriteCtx,
    body: &SituationWrite,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Situation,
        action: Action::Update,
        key: body.key.clone(),
        changed_fields,
    };
    vec![
        SqlStmt::new(UPDATE_SITUATION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn delete_situation_stmts(ctx: &WriteCtx, key: &str, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Situation,
        action: Action::Delete,
        key: key.to_string(),
        changed_fields: Vec::new(),
    };
    vec![
        SqlStmt::new(DELETE_SITUATION_SQL, vec![SqlParam::Text(key.to_string())]),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub async fn create_situation(
    db: &D1MasterData,
    ctx: &WriteCtx,
    body: SituationWrite,
) -> Result<SituationWrite, AppError> {
    let audit_id = new_audit_id();
    let stmts = create_situation_stmts(ctx, &body, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::internal("create situation was not applied"))
    }
}

pub async fn update_situation(
    db: &D1MasterData,
    ctx: &WriteCtx,
    key: &str,
    body: SituationWrite,
) -> Result<SituationWrite, AppError> {
    if key != body.key {
        return Err(AppError::validation_failed("Path key and body key differ."));
    }
    let config = read::admin_reading_config(db).await?;
    let Some(stored) = config.situations.iter().find(|r| r.key == key) else {
        return Err(AppError::not_found("Situation not found."));
    };
    let fields = changed_fields(stored, &body, &[]);
    let audit_id = new_audit_id();
    let stmts = update_situation_stmts(ctx, &body, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::not_found("Situation not found."))
    }
}

pub async fn delete_situation(
    db: &D1MasterData,
    ctx: &WriteCtx,
    key: &str,
) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = delete_situation_stmts(ctx, key, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        Ok(())
    } else {
        Err(AppError::not_found("Situation not found."))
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

    fn situation() -> SituationWrite {
        SituationWrite {
            key: "current_job".to_string(),
            category: None,
            label: "Job".to_string(),
            sort_order: 10,
        }
    }

    #[test]
    fn create_situation_stmts_bind_a_null_category_as_null() {
        let stmts = create_situation_stmts(&ctx(), &situation(), "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("INSERT INTO situations"));
        assert!(matches!(stmts[0].params[1], SqlParam::Null));
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
    }

    #[test]
    fn update_situation_stmts_have_the_update_then_the_anchored_audit_row() {
        let stmts = update_situation_stmts(
            &ctx(),
            &situation(),
            vec!["category".to_string()],
            "audit-1",
        );
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("UPDATE situations SET"));
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"situation","key":"current_job","action":"update","changed_fields":["category"]}"#
        ));
    }

    #[test]
    fn delete_situation_stmts_run_the_delete_then_the_anchored_audit_row() {
        let stmts = delete_situation_stmts(&ctx(), "x", "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("DELETE FROM situations"));
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
    }
}
