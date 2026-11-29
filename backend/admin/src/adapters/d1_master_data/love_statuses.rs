//! Love-status writes on D1 (plan SPEC-002b-p3), as anchored batches that end with the audit
//! row and the daily `updated` / `version` bump. A delete removes the status's `NULL` text
//! rows first; a stored non-`NULL` text makes the status `DELETE` fail on its foreign key,
//! which rolls the batch back (409).

use super::cards::{not_applied, parse_row, text_param};
use super::daily::daily_bump_stmt;
use super::error_map::WriteKind;
use super::stmt::{SqlParam, SqlStmt};
use super::D1MasterData;
use crate::error::AppError;
use crate::master_data::card_rules::LoveStatusFacts;
use crate::master_data::model::LoveStatusWrite;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};
use serde::Deserialize;

pub const LOVE_STATUS_STORED_SQL: &str = r#"SELECT json_object('key', l."key", 'daily_label', l.daily_label, 'reading_label', l.reading_label, 'daily_sort_order', l.daily_sort_order, 'reading_sort_order', l.reading_sort_order) AS row_json FROM love_statuses l WHERE l."key" = ?1"#;
/// Always one row: the number of non-`NULL` texts that use love status `?1`.
pub const LOVE_STATUS_TEXTS_SQL: &str = r#"SELECT json_object('stored_texts', (SELECT count(*) FROM card_meanings WHERE love_status = ?1 AND text IS NOT NULL) + (SELECT count(*) FROM card_details WHERE love_status = ?1 AND text IS NOT NULL) + (SELECT count(*) FROM daily_love_texts WHERE love_status = ?1 AND text IS NOT NULL)) AS row_json"#;

pub const LOVE_STATUS_INSERT_SQL: &str = r#"INSERT INTO love_statuses ("key", daily_label, reading_label, daily_sort_order, reading_sort_order) VALUES (?1, ?2, ?3, ?4, ?5)"#;
pub const LOVE_STATUS_UPDATE_SQL: &str = r#"UPDATE love_statuses SET daily_label = ?2, reading_label = ?3, daily_sort_order = ?4, reading_sort_order = ?5 WHERE "key" = ?1"#;
/// Before the main delete; they find no row when the status is missing.
pub const LOVE_STATUS_NULL_MEANINGS_DELETE_SQL: &str =
    "DELETE FROM card_meanings WHERE love_status = ?1 AND text IS NULL";
pub const LOVE_STATUS_NULL_DETAILS_DELETE_SQL: &str =
    "DELETE FROM card_details WHERE love_status = ?1 AND text IS NULL";
pub const LOVE_STATUS_NULL_DAILY_DELETE_SQL: &str =
    "DELETE FROM daily_love_texts WHERE love_status = ?1 AND text IS NULL";
pub const LOVE_STATUS_DELETE_SQL: &str = r#"DELETE FROM love_statuses WHERE "key" = ?1"#;

fn status_params(status: &LoveStatusWrite) -> Vec<SqlParam> {
    vec![
        text_param(&status.key),
        text_param(&status.daily_label),
        text_param(&status.reading_label),
        SqlParam::Int(status.daily_sort_order),
        SqlParam::Int(status.reading_sort_order),
    ]
}

/// The audit row and the anchored daily bump that close every love-status batch.
fn audit_and_bump(
    ctx: &WriteCtx,
    action: Action,
    key: &str,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> [SqlStmt; 2] {
    let spec = AuditSpec {
        entity: Entity::LoveStatus,
        action,
        key: key.to_string(),
        changed_fields,
    };
    [
        audit_stmt(ctx, &spec, audit_id),
        daily_bump_stmt(&ctx.today, audit_id),
    ]
}

pub fn love_status_read_stmts(key: &str) -> Vec<SqlStmt> {
    vec![
        SqlStmt::new(LOVE_STATUS_STORED_SQL, vec![text_param(key)]),
        SqlStmt::new(LOVE_STATUS_TEXTS_SQL, vec![text_param(key)]),
    ]
}

#[derive(Deserialize)]
struct TextsRow {
    stored_texts: i64,
}

pub fn love_status_facts_from_sets(sets: Vec<Vec<String>>) -> Result<LoveStatusFacts, AppError> {
    let [stored, texts]: [Vec<String>; 2] = sets
        .try_into()
        .map_err(|_| AppError::internal("love status facts: expected 2 result sets"))?;
    let stored = stored
        .first()
        .map(|row| parse_row::<LoveStatusWrite>("love status", row))
        .transpose()?;
    let texts_row = texts
        .first()
        .ok_or_else(|| AppError::internal("love status facts: texts row missing"))?;
    let texts: TextsRow = parse_row("love status texts", texts_row)?;
    Ok(LoveStatusFacts {
        stored,
        stored_texts: texts.stored_texts,
    })
}

pub fn love_status_create_stmts(
    ctx: &WriteCtx,
    status: &LoveStatusWrite,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let fields = all_fields(status, &[]);
    let [audit, bump] = audit_and_bump(ctx, Action::Create, &status.key, fields, audit_id);
    vec![
        SqlStmt::new(LOVE_STATUS_INSERT_SQL, status_params(status)),
        audit,
        bump,
    ]
}

pub fn love_status_update_stmts(
    ctx: &WriteCtx,
    status: &LoveStatusWrite,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let [audit, bump] = audit_and_bump(ctx, Action::Update, &status.key, changed_fields, audit_id);
    vec![
        SqlStmt::new(LOVE_STATUS_UPDATE_SQL, status_params(status)),
        audit,
        bump,
    ]
}

pub fn love_status_delete_stmts(ctx: &WriteCtx, key: &str, audit_id: &str) -> Vec<SqlStmt> {
    let [audit, bump] = audit_and_bump(ctx, Action::Delete, key, Vec::new(), audit_id);
    vec![
        SqlStmt::new(LOVE_STATUS_NULL_MEANINGS_DELETE_SQL, vec![text_param(key)]),
        SqlStmt::new(LOVE_STATUS_NULL_DETAILS_DELETE_SQL, vec![text_param(key)]),
        SqlStmt::new(LOVE_STATUS_NULL_DAILY_DELETE_SQL, vec![text_param(key)]),
        SqlStmt::new(LOVE_STATUS_DELETE_SQL, vec![text_param(key)]),
        audit,
        bump,
    ]
}

async fn love_status_facts(db: &D1MasterData, key: &str) -> Result<LoveStatusFacts, AppError> {
    love_status_facts_from_sets(db.query_rows(love_status_read_stmts(key)).await?)
}

pub async fn create_love_status(
    db: &D1MasterData,
    ctx: &WriteCtx,
    status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    let audit_id = new_audit_id();
    let stmts = love_status_create_stmts(ctx, &status, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Ok(status);
    }
    let facts = love_status_facts(db, &status.key).await?;
    Err(not_applied(facts.check_create()))
}

pub async fn update_love_status(
    db: &D1MasterData,
    ctx: &WriteCtx,
    key: &str,
    status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    let facts = love_status_facts(db, key).await?;
    facts.check_update()?;
    let stored = facts
        .stored
        .as_ref()
        .ok_or_else(|| AppError::not_found("Love status not found."))?;
    let audit_id = new_audit_id();
    let fields = changed_fields(stored, &status, &[]);
    let stmts = love_status_update_stmts(ctx, &status, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Ok(status);
    }
    let facts = love_status_facts(db, key).await?;
    Err(not_applied(facts.check_update()))
}

pub async fn delete_love_status(
    db: &D1MasterData,
    ctx: &WriteCtx,
    key: &str,
) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = love_status_delete_stmts(ctx, key, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        return Ok(());
    }
    let facts = love_status_facts(db, key).await?;
    Err(not_applied(facts.check_delete()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::d1_master_data::daily::DAILY_BUMP_SQL;
    use crate::master_data::write::AUDIT_AFTER_MAIN_SQL;

    fn ctx() -> WriteCtx {
        WriteCtx {
            actor_user_id: "u-admin".to_string(),
            request_id: "req-1".to_string(),
            now_secs: 1_795_219_200,
            today: "2026-11-21".to_string(),
        }
    }

    fn status() -> LoveStatusWrite {
        LoveStatusWrite {
            key: "widowed".to_string(),
            daily_label: "Daily".to_string(),
            reading_label: "Reading".to_string(),
            daily_sort_order: 70,
            reading_sort_order: 70,
        }
    }

    fn sqls(stmts: &[SqlStmt]) -> Vec<&'static str> {
        stmts.iter().map(|stmt| stmt.sql).collect()
    }

    #[test]
    fn every_batch_ends_with_audit_then_anchored_bump() {
        let create = love_status_create_stmts(&ctx(), &status(), "aud-1");
        assert_eq!(
            sqls(&create),
            vec![LOVE_STATUS_INSERT_SQL, AUDIT_AFTER_MAIN_SQL, DAILY_BUMP_SQL]
        );
        assert_eq!(
            create[2].params,
            vec![
                SqlParam::Text("2026-11-21".to_string()),
                SqlParam::Text("aud-1".to_string())
            ]
        );
        let update = love_status_update_stmts(&ctx(), &status(), Vec::new(), "aud-2");
        assert_eq!(
            sqls(&update),
            vec![LOVE_STATUS_UPDATE_SQL, AUDIT_AFTER_MAIN_SQL, DAILY_BUMP_SQL]
        );
        let delete = love_status_delete_stmts(&ctx(), "widowed", "aud-3");
        assert_eq!(
            sqls(&delete),
            vec![
                LOVE_STATUS_NULL_MEANINGS_DELETE_SQL,
                LOVE_STATUS_NULL_DETAILS_DELETE_SQL,
                LOVE_STATUS_NULL_DAILY_DELETE_SQL,
                LOVE_STATUS_DELETE_SQL,
                AUDIT_AFTER_MAIN_SQL,
                DAILY_BUMP_SQL
            ]
        );
    }

    #[test]
    fn null_row_deletes_touch_only_null_text() {
        for sql in [
            LOVE_STATUS_NULL_MEANINGS_DELETE_SQL,
            LOVE_STATUS_NULL_DETAILS_DELETE_SQL,
            LOVE_STATUS_NULL_DAILY_DELETE_SQL,
        ] {
            assert!(
                sql.ends_with("WHERE love_status = ?1 AND text IS NULL"),
                "{sql}"
            );
        }
    }

    #[test]
    fn facts_parse_from_row_json_sets() {
        let stored = r#"{"key":"single","daily_label":"a","reading_label":"b","daily_sort_order":10,"reading_sort_order":10}"#;
        let facts = love_status_facts_from_sets(vec![
            vec![stored.to_string()],
            vec![r#"{"stored_texts":156}"#.to_string()],
        ])
        .unwrap();
        assert_eq!(
            facts.stored.map(|status| status.key),
            Some("single".to_string())
        );
        assert_eq!(facts.stored_texts, 156);
        let missing =
            love_status_facts_from_sets(vec![vec![], vec![r#"{"stored_texts":0}"#.to_string()]])
                .unwrap();
        assert!(missing.stored.is_none());
    }
}
