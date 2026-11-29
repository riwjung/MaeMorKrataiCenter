//! D1 statements and store functions for suggested questions. The server assigns a UUIDv4 id on create; seeded ids (`love-1`) and generated ids share the table (SPEC-002b p2).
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
use crate::master_data::model::{SuggestionCreate, SuggestionRecord};
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};
use uuid::Uuid;

const INSERT_SUGGESTION_SQL: &str =
    r#"INSERT INTO suggestions (id, category, text, sort_order) VALUES (?1, ?2, ?3, ?4)"#;
const UPDATE_SUGGESTION_SQL: &str =
    r#"UPDATE suggestions SET category = ?2, text = ?3, sort_order = ?4 WHERE id = ?1"#;
const DELETE_SUGGESTION_SQL: &str = r#"DELETE FROM suggestions WHERE id = ?1"#;

fn record_params(body: &SuggestionRecord) -> Vec<SqlParam> {
    vec![
        SqlParam::Text(body.id.clone()),
        SqlParam::opt_text(body.category.as_deref()),
        SqlParam::Text(body.text.clone()),
        SqlParam::Int(body.sort_order),
    ]
}

pub fn create_suggestion_stmts(
    ctx: &WriteCtx,
    body: &SuggestionRecord,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Suggestion,
        action: Action::Create,
        key: body.id.clone(),
        changed_fields: all_fields(body, &["id"]),
    };
    vec![
        SqlStmt::new(INSERT_SUGGESTION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn update_suggestion_stmts(
    ctx: &WriteCtx,
    body: &SuggestionRecord,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Suggestion,
        action: Action::Update,
        key: body.id.clone(),
        changed_fields,
    };
    vec![
        SqlStmt::new(UPDATE_SUGGESTION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn delete_suggestion_stmts(ctx: &WriteCtx, id: &str, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Suggestion,
        action: Action::Delete,
        key: id.to_string(),
        changed_fields: Vec::new(),
    };
    vec![
        SqlStmt::new(DELETE_SUGGESTION_SQL, vec![SqlParam::Text(id.to_string())]),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub async fn create_suggestion(
    db: &D1MasterData,
    ctx: &WriteCtx,
    body: SuggestionCreate,
) -> Result<SuggestionRecord, AppError> {
    let record = SuggestionRecord {
        id: Uuid::new_v4().to_string(),
        category: body.category,
        text: body.text,
        sort_order: body.sort_order,
    };
    let audit_id = new_audit_id();
    let stmts = create_suggestion_stmts(ctx, &record, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(record)
    } else {
        Err(AppError::internal("create suggestion was not applied"))
    }
}

pub async fn update_suggestion(
    db: &D1MasterData,
    ctx: &WriteCtx,
    id: &str,
    body: SuggestionRecord,
) -> Result<SuggestionRecord, AppError> {
    if id != body.id {
        return Err(AppError::validation_failed("Path id and body id differ."));
    }
    let config = read::admin_reading_config(db).await?;
    let Some(stored) = config.suggestions.iter().find(|r| r.id == id) else {
        return Err(AppError::not_found("Suggestion not found."));
    };
    let fields = changed_fields(stored, &body, &[]);
    let audit_id = new_audit_id();
    let stmts = update_suggestion_stmts(ctx, &body, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::not_found("Suggestion not found."))
    }
}

pub async fn delete_suggestion(
    db: &D1MasterData,
    ctx: &WriteCtx,
    id: &str,
) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = delete_suggestion_stmts(ctx, id, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        Ok(())
    } else {
        Err(AppError::not_found("Suggestion not found."))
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

    fn record() -> SuggestionRecord {
        SuggestionRecord {
            id: "work-1".to_string(),
            category: None,
            text: "Question".to_string(),
            sort_order: 10,
        }
    }

    #[test]
    fn create_suggestion_stmts_bind_the_id_first_and_a_null_category_as_null() {
        let stmts = create_suggestion_stmts(&ctx(), &record(), "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("INSERT INTO suggestions"));
        assert!(matches!(&stmts[0].params[0], SqlParam::Text(t) if t == "work-1"));
        assert!(matches!(stmts[0].params[1], SqlParam::Null));
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"suggestion","key":"work-1","action":"create","changed_fields":["category","sort_order","text"]}"#
        ));
    }

    #[test]
    fn update_suggestion_stmts_have_the_update_then_the_anchored_audit_row() {
        let stmts = update_suggestion_stmts(&ctx(), &record(), vec!["text".to_string()], "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("UPDATE suggestions SET"));
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"suggestion","key":"work-1","action":"update","changed_fields":["text"]}"#
        ));
    }

    #[test]
    fn delete_suggestion_stmts_run_the_delete_then_the_anchored_audit_row() {
        let stmts = delete_suggestion_stmts(&ctx(), "x", "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("DELETE FROM suggestions"));
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
    }
}
