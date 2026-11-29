//! Daily entries and daily metadata (SPEC-002b-p4 adds the entity code below the bump).
//! The bump is shared with love-status writes (SPEC-002b-p3), so SPEC-002b-p1 owns it.

use super::error_map::WriteKind;
use super::stmt::{SqlParam, SqlStmt};
use super::D1MasterData;
use crate::error::AppError;
use crate::master_data::daily_diff::{
    changed_fields_on_create, changed_fields_on_metadata_update, changed_fields_on_update,
    daily_card_record, unknown_love_key,
};
use crate::master_data::daily_version::bump_version;
use crate::master_data::model::{DailyCardWrite, DailyMetadata, DailyMetadataWrite};
use crate::master_data::write::{audit_stmt, new_audit_id, Action, AuditSpec, Entity, WriteCtx};
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeMap;

/// Sets daily `updated` to `?1` and the trailing `-YYYY-MM-DD` of `version` to `-?1`
/// (appended when missing). Anchored on the audit id `?2`, so it runs only when the write
/// it belongs to was applied. Same rule as `master_data::daily_version::bump_version`.
pub const DAILY_BUMP_SQL: &str = "UPDATE daily_meta SET updated = ?1, version = CASE WHEN version GLOB '*-[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]' THEN substr(version, 1, length(version) - 10) || ?1 ELSE version || '-' || ?1 END WHERE id = 1 AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?2)";

/// Last data statement of every daily-entry, daily-metadata and love-status batch.
pub fn daily_bump_stmt(today: &str, audit_id: &str) -> SqlStmt {
    SqlStmt::new(
        DAILY_BUMP_SQL,
        vec![
            SqlParam::Text(today.to_string()),
            SqlParam::Text(audit_id.to_string()),
        ],
    )
}

// ---- Daily entry and metadata writes (SPEC-002b p4) ----------------------------------------
// Anchored batch (p1): main statement, audit statement, then statements that end their WHERE with
// EXISTS (SELECT 1 FROM audit_events WHERE id = ?N) bound to the audit id. Integer and boolean
// parameters go through CAST(... AS INTEGER) because the adapter binds numbers as D1 `Real`.
// Text parameters are never part of the SQL text.

/// Reads the stored entry as one `row_json` (zero rows when it does not exist). `?1` is the card id.
pub const DAILY_ENTRY_READ_SQL: &str = r#"SELECT json_object('card_id', d.card_id, 'name', d.name, 'arcana', d.arcana, 'reading_mode', d.reading_mode, 'time_horizon', d.time_horizon, 'orientation', d.orientation, 'content_status', d.content_status, 'approved_for_web', d.approved_for_web, 'theme', d.theme, 'overview', d.overview, 'work', d.work, 'money', d.money, 'rabbit_message', d.rabbit_message, 'colors', d.colors, 'affirmation', d.affirmation, 'summary_theme', d.summary_theme, 'overview_theme', d.overview_theme, 'sort_order', d.sort_order, 'love_by_status', json((SELECT json_group_object(t.love_status, t.text) FROM daily_love_texts t WHERE t.card_id = d.card_id))) AS row_json FROM daily_cards d WHERE d.card_id = ?1"#;

/// Current love-status keys in daily order (`daily_sort_order`, then key).
pub const DAILY_LOVE_KEYS_SQL: &str = r#"SELECT json_object('key', "key", 'daily_sort_order', daily_sort_order) AS row_json FROM love_statuses ORDER BY daily_sort_order, "key""#;

pub const DAILY_META_READ_SQL: &str = r#"SELECT json_object('schema_version', schema_version, 'version', version, 'updated', updated, 'status', status, 'scope', scope, 'auto_fallback_to_general_or_spread', auto_fallback_to_general_or_spread) AS row_json FROM daily_meta WHERE id = 1"#;

/// Main statement of a create. Parameters `?1..?18`: card_id, name, arcana, reading_mode,
/// time_horizon, orientation, content_status, approved_for_web, theme, overview, work, money,
/// rabbit_message, colors, affirmation, summary_theme, overview_theme, sort_order. A foreign key
/// rejects an unknown card, the primary key rejects an existing entry.
pub const DAILY_INSERT_SQL: &str = "INSERT INTO daily_cards (card_id, name, arcana, reading_mode, \
time_horizon, orientation, content_status, approved_for_web, theme, overview, work, money, \
rabbit_message, colors, affirmation, summary_theme, overview_theme, sort_order) VALUES (?1, ?2, \
?3, ?4, ?5, ?6, ?7, CAST(?8 AS INTEGER), ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, \
CAST(?18 AS INTEGER))";

/// Main statement of an update, same parameter order as `DAILY_INSERT_SQL`. It changes 0 rows
/// when the entry does not exist, so the audit row, the texts and the bump do not run.
pub const DAILY_UPDATE_SQL: &str = "UPDATE daily_cards SET name = ?2, arcana = ?3, \
reading_mode = ?4, time_horizon = ?5, orientation = ?6, content_status = ?7, \
approved_for_web = CAST(?8 AS INTEGER), theme = ?9, overview = ?10, work = ?11, money = ?12, \
rabbit_message = ?13, colors = ?14, affirmation = ?15, summary_theme = ?16, \
overview_theme = ?17, sort_order = CAST(?18 AS INTEGER) WHERE card_id = ?1";

/// Delete flow, runs before `DAILY_DELETE_SQL` (text rows reference the entry). Not anchored: it
/// removes rows only when the entry exists, and the whole batch is atomic.
pub const DAILY_TEXTS_DELETE_SQL: &str = "DELETE FROM daily_love_texts WHERE card_id = ?1";

/// Update flow: `?1` card id, `?2` audit id. Runs only when the update was applied.
pub const DAILY_TEXTS_REPLACE_SQL: &str = "DELETE FROM daily_love_texts WHERE card_id = ?1 \
AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?2)";

/// `?1` card id, `?2` the love-status map as JSON text, `?3` audit id. One row per non-null text.
pub const DAILY_TEXTS_INSERT_SQL: &str =
    "INSERT INTO daily_love_texts (card_id, love_status, text) \
SELECT ?1, j.key, j.value FROM json_each(?2) AS j WHERE j.value IS NOT NULL \
AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?3)";

/// Main statement of a delete; `?1` card id. It changes 0 rows when the entry does not exist.
pub const DAILY_DELETE_SQL: &str = "DELETE FROM daily_cards WHERE card_id = ?1";

/// Main statement of a metadata PUT: `?1` schema_version, `?2` status, `?3` scope, `?4` flag.
pub const DAILY_META_UPDATE_SQL: &str =
    "UPDATE daily_meta SET schema_version = CAST(?1 AS INTEGER), \
status = ?2, scope = ?3, auto_fallback_to_general_or_spread = CAST(?4 AS INTEGER) WHERE id = 1";

pub fn entry_read_stmt(card_id: &str) -> SqlStmt {
    SqlStmt::new(DAILY_ENTRY_READ_SQL, vec![text(card_id)])
}

pub fn keys_read_stmt() -> SqlStmt {
    SqlStmt::new(DAILY_LOVE_KEYS_SQL, Vec::new())
}

pub fn meta_read_stmt() -> SqlStmt {
    SqlStmt::new(DAILY_META_READ_SQL, Vec::new())
}

fn text(value: &str) -> SqlParam {
    SqlParam::Text(value.to_string())
}

fn optional(value: &Option<String>) -> SqlParam {
    match value {
        Some(value) => SqlParam::Text(value.clone()),
        None => SqlParam::Null,
    }
}

fn entry_params(body: &DailyCardWrite) -> Vec<SqlParam> {
    vec![
        text(&body.card_id),
        text(&body.name),
        text(&body.arcana),
        text(&body.reading_mode),
        text(&body.time_horizon),
        text(&body.orientation),
        text(&body.content_status),
        SqlParam::Int(i64::from(body.approved_for_web)),
        text(&body.content.theme),
        text(&body.content.overview),
        text(&body.content.work),
        text(&body.content.money),
        text(&body.content.rabbit_message),
        text(&body.content.colors),
        text(&body.content.affirmation),
        optional(&body.variants.summary_theme),
        optional(&body.variants.overview_theme),
        SqlParam::Int(body.sort_order),
    ]
}

fn love_texts_stmt(body: &DailyCardWrite, audit_id: &str) -> Result<SqlStmt, AppError> {
    let map = serde_json::to_string(&body.content.love_by_status)
        .map_err(|e| AppError::internal(format!("love text map encode error: {e}")))?;
    Ok(SqlStmt::new(
        DAILY_TEXTS_INSERT_SQL,
        vec![text(&body.card_id), SqlParam::Text(map), text(audit_id)],
    ))
}

fn check_love_keys(body: &DailyCardWrite, love_keys: &[String]) -> Result<(), AppError> {
    match unknown_love_key(body, love_keys) {
        Some(key) => Err(AppError::invalid_reference(format!(
            "content.love_by_status has an unknown love status key: {key}"
        ))),
        None => Ok(()),
    }
}

fn entry_not_found() -> AppError {
    AppError::not_found("Daily card entry not found.")
}

/// Statements of one daily entry write and the record the request returns.
pub struct CardPlan {
    pub stmts: Vec<SqlStmt>,
    pub record: DailyCardWrite,
}

pub fn plan_create(
    ctx: &WriteCtx,
    body: &DailyCardWrite,
    love_keys: &[String],
    audit_id: &str,
) -> Result<CardPlan, AppError> {
    check_love_keys(body, love_keys)?;
    let audit = AuditSpec {
        entity: Entity::DailyCard,
        action: Action::Create,
        key: body.card_id.clone(),
        changed_fields: changed_fields_on_create(body),
    };
    Ok(CardPlan {
        stmts: vec![
            SqlStmt::new(DAILY_INSERT_SQL, entry_params(body)),
            audit_stmt(ctx, &audit, audit_id),
            love_texts_stmt(body, audit_id)?,
            daily_bump_stmt(&ctx.today, audit_id),
        ],
        record: daily_card_record(body, love_keys),
    })
}

pub fn plan_update(
    ctx: &WriteCtx,
    body: &DailyCardWrite,
    stored: &DailyCardWrite,
    love_keys: &[String],
    audit_id: &str,
) -> Result<CardPlan, AppError> {
    check_love_keys(body, love_keys)?;
    let audit = AuditSpec {
        entity: Entity::DailyCard,
        action: Action::Update,
        key: body.card_id.clone(),
        changed_fields: changed_fields_on_update(stored, body),
    };
    Ok(CardPlan {
        stmts: vec![
            SqlStmt::new(DAILY_UPDATE_SQL, entry_params(body)),
            audit_stmt(ctx, &audit, audit_id),
            SqlStmt::new(
                DAILY_TEXTS_REPLACE_SQL,
                vec![text(&body.card_id), text(audit_id)],
            ),
            love_texts_stmt(body, audit_id)?,
            daily_bump_stmt(&ctx.today, audit_id),
        ],
        record: daily_card_record(body, love_keys),
    })
}

pub fn plan_delete(ctx: &WriteCtx, card_id: &str, audit_id: &str) -> Vec<SqlStmt> {
    let audit = AuditSpec {
        entity: Entity::DailyCard,
        action: Action::Delete,
        key: card_id.to_string(),
        changed_fields: Vec::new(),
    };
    vec![
        SqlStmt::new(DAILY_TEXTS_DELETE_SQL, vec![text(card_id)]),
        SqlStmt::new(DAILY_DELETE_SQL, vec![text(card_id)]),
        audit_stmt(ctx, &audit, audit_id),
        daily_bump_stmt(&ctx.today, audit_id),
    ]
}

/// Statements and the response of a metadata PUT. `version` and `updated` come from the bump rule.
pub fn plan_metadata(
    ctx: &WriteCtx,
    body: &DailyMetadataWrite,
    stored: &DailyMetadata,
    audit_id: &str,
) -> (Vec<SqlStmt>, DailyMetadata) {
    let audit = AuditSpec {
        entity: Entity::DailyMetadata,
        action: Action::Update,
        key: "1".to_string(),
        changed_fields: changed_fields_on_metadata_update(stored, body),
    };
    let stmts = vec![
        SqlStmt::new(
            DAILY_META_UPDATE_SQL,
            vec![
                SqlParam::Int(body.schema_version),
                text(&body.status),
                text(&body.scope),
                SqlParam::Int(i64::from(body.auto_fallback_to_general_or_spread)),
            ],
        ),
        audit_stmt(ctx, &audit, audit_id),
        daily_bump_stmt(&ctx.today, audit_id),
    ];
    let response = DailyMetadata {
        schema_version: body.schema_version,
        version: bump_version(&stored.version, &ctx.today),
        updated: ctx.today.clone(),
        status: body.status.clone(),
        scope: body.scope.clone(),
        auto_fallback_to_general_or_spread: body.auto_fallback_to_general_or_spread,
    };
    (stmts, response)
}

#[derive(Deserialize)]
struct EntryRow {
    card_id: String,
    name: String,
    arcana: String,
    reading_mode: String,
    time_horizon: String,
    orientation: String,
    content_status: String,
    approved_for_web: i64,
    theme: String,
    overview: String,
    work: String,
    money: String,
    rabbit_message: String,
    colors: String,
    affirmation: String,
    summary_theme: Option<String>,
    overview_theme: Option<String>,
    sort_order: i64,
    love_by_status: BTreeMap<String, Option<String>>,
}

#[derive(Deserialize)]
struct KeyRow {
    key: String,
}

#[derive(Deserialize)]
struct MetaRow {
    schema_version: i64,
    version: String,
    updated: String,
    status: String,
    scope: String,
    auto_fallback_to_general_or_spread: i64,
}

fn decode_error(what: &str, error: impl std::fmt::Display) -> AppError {
    AppError::internal(format!("daily {what} row decode error: {error}"))
}

/// The stored entry in write shape (love map as stored, no `missing_fields`), or `None`.
pub fn parse_entry(rows: &[String]) -> Result<Option<DailyCardWrite>, AppError> {
    let Some(row_json) = rows.first() else {
        return Ok(None);
    };
    let row: EntryRow = serde_json::from_str(row_json).map_err(|e| decode_error("entry", e))?;
    let value = json!({
        "card_id": row.card_id,
        "name": row.name,
        "arcana": row.arcana,
        "reading_mode": row.reading_mode,
        "time_horizon": row.time_horizon,
        "orientation": row.orientation,
        "content_status": row.content_status,
        "approved_for_web": row.approved_for_web != 0,
        "variants": {
            "summary_theme": row.summary_theme,
            "overview_theme": row.overview_theme,
        },
        "content": {
            "theme": row.theme,
            "overview": row.overview,
            "work": row.work,
            "money": row.money,
            "love_by_status": row.love_by_status,
            "rabbit_message": row.rabbit_message,
            "colors": row.colors,
            "affirmation": row.affirmation,
        },
        "sort_order": row.sort_order,
    });
    serde_json::from_value(value)
        .map(Some)
        .map_err(|e| decode_error("entry", e))
}

pub fn parse_keys(rows: &[String]) -> Result<Vec<String>, AppError> {
    rows.iter()
        .map(|row| {
            serde_json::from_str::<KeyRow>(row)
                .map(|parsed| parsed.key)
                .map_err(|e| decode_error("love status", e))
        })
        .collect()
}

pub fn parse_meta(rows: &[String]) -> Result<Option<DailyMetadata>, AppError> {
    let Some(row_json) = rows.first() else {
        return Ok(None);
    };
    let row: MetaRow = serde_json::from_str(row_json).map_err(|e| decode_error("meta", e))?;
    Ok(Some(DailyMetadata {
        schema_version: row.schema_version,
        version: row.version,
        updated: row.updated,
        status: row.status,
        scope: row.scope,
        auto_fallback_to_general_or_spread: row.auto_fallback_to_general_or_spread != 0,
    }))
}

fn two_sets(sets: Vec<Vec<String>>) -> Result<[Vec<String>; 2], AppError> {
    let count = sets.len();
    sets.try_into()
        .map_err(|_| AppError::internal(format!("expected 2 D1 result sets, got {count}")))
}

fn one_set(sets: Vec<Vec<String>>) -> Result<Vec<String>, AppError> {
    let count = sets.len();
    let [rows]: [Vec<String>; 1] = sets
        .try_into()
        .map_err(|_| AppError::internal(format!("expected 1 D1 result set, got {count}")))?;
    Ok(rows)
}

// Entry points. The `MasterDataStore` impl in `mod.rs` delegates to these (A9).

pub async fn create_daily_card(
    db: &D1MasterData,
    ctx: &WriteCtx,
    body: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    let keys = parse_keys(&one_set(db.query_rows(vec![keys_read_stmt()]).await?)?)?;
    let audit_id = new_audit_id();
    let CardPlan { stmts, record } = plan_create(ctx, &body, &keys, &audit_id)?;
    if !db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Err(AppError::internal("daily entry create was not applied"));
    }
    Ok(record)
}

pub async fn update_daily_card(
    db: &D1MasterData,
    ctx: &WriteCtx,
    id: &str,
    body: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    let [entry, keys] = two_sets(
        db.query_rows(vec![entry_read_stmt(id), keys_read_stmt()])
            .await?,
    )?;
    let stored = parse_entry(&entry)?.ok_or_else(entry_not_found)?;
    let audit_id = new_audit_id();
    let CardPlan { stmts, record } =
        plan_update(ctx, &body, &stored, &parse_keys(&keys)?, &audit_id)?;
    if !db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Err(entry_not_found());
    }
    Ok(record)
}

pub async fn delete_daily_card(
    db: &D1MasterData,
    ctx: &WriteCtx,
    id: &str,
) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = plan_delete(ctx, id, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        Ok(())
    } else {
        Err(entry_not_found())
    }
}

pub async fn update_daily_metadata(
    db: &D1MasterData,
    ctx: &WriteCtx,
    body: DailyMetadataWrite,
) -> Result<DailyMetadata, AppError> {
    let meta = one_set(db.query_rows(vec![meta_read_stmt()]).await?)?;
    let stored = parse_meta(&meta)?
        .ok_or_else(|| AppError::service_unavailable("daily_meta row missing; run the seed"))?;
    let audit_id = new_audit_id();
    let (stmts, response) = plan_metadata(ctx, &body, &stored, &audit_id);
    if !db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Err(AppError::internal("daily metadata update was not applied"));
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bump_binds_today_and_is_anchored_on_the_audit_id() {
        let stmt = daily_bump_stmt("2026-11-21", "aud-1");
        assert_eq!(stmt.sql, DAILY_BUMP_SQL);
        assert!(stmt
            .sql
            .ends_with("EXISTS (SELECT 1 FROM audit_events WHERE id = ?2)"));
        assert_eq!(
            stmt.params,
            vec![
                SqlParam::Text("2026-11-21".to_string()),
                SqlParam::Text("aud-1".to_string())
            ]
        );
    }
}

#[cfg(test)]
mod write_tests {
    use super::*;
    use axum::http::StatusCode;
    use serde_json::{json, Value};

    const AUDIT_ID: &str = "aud-1";

    fn ctx() -> WriteCtx {
        WriteCtx {
            actor_user_id: "admin-1".to_string(),
            request_id: "req-1".to_string(),
            now_secs: 1_795_237_200,
            today: "2026-11-21".to_string(),
        }
    }

    fn sample_json() -> Value {
        json!({
            "card_id": "the-fool",
            "name": "The Fool",
            "arcana": "major",
            "reading_mode": "daily_single",
            "time_horizon": "today",
            "orientation": "upright_only",
            "content_status": "draft",
            "approved_for_web": false,
            "variants": {"summary_theme": "s", "overview_theme": null},
            "content": {
                "theme": "t",
                "overview": "o",
                "work": "w",
                "money": "m",
                "love_by_status": {"single": "a", "crush": null},
                "rabbit_message": "r",
                "colors": "c",
                "affirmation": "f"
            },
            "sort_order": 3
        })
    }

    fn sample() -> DailyCardWrite {
        serde_json::from_value(sample_json()).unwrap()
    }

    fn love_keys() -> Vec<String> {
        ["single", "crush", "complicated"]
            .iter()
            .map(|key| key.to_string())
            .collect()
    }

    fn has_text_param(stmt: &SqlStmt, needle: &str) -> bool {
        stmt.params
            .iter()
            .any(|param| matches!(param, SqlParam::Text(text) if text.contains(needle)))
    }

    fn last_param_is_audit_id(stmt: &SqlStmt) -> bool {
        matches!(stmt.params.last(), Some(SqlParam::Text(id)) if id.as_str() == AUDIT_ID)
    }

    fn highest_placeholder(sql: &str) -> usize {
        let mut highest = 0;
        let mut chars = sql.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '?' {
                continue;
            }
            let mut digits = String::new();
            while let Some(d) = chars.peek().filter(|d| d.is_ascii_digit()) {
                digits.push(*d);
                chars.next();
            }
            highest = highest.max(digits.parse::<usize>().unwrap());
        }
        highest
    }

    fn metadata_stored() -> DailyMetadata {
        serde_json::from_value(json!({
            "schema_version": 1,
            "version": "daily-v1-draft-2026-10-20",
            "updated": "2026-10-20",
            "status": "draft",
            "scope": "daily",
            "auto_fallback_to_general_or_spread": true
        }))
        .unwrap()
    }

    fn metadata_body(status: &str) -> DailyMetadataWrite {
        serde_json::from_value(json!({
            "schema_version": 1,
            "status": status,
            "scope": "daily",
            "auto_fallback_to_general_or_spread": true
        }))
        .unwrap()
    }

    #[test]
    fn create_plan_is_main_audit_anchored_texts_anchored_bump() {
        let plan = plan_create(&ctx(), &sample(), &love_keys(), AUDIT_ID).unwrap();
        assert_eq!(plan.stmts.len(), 4);
        assert_eq!(plan.stmts[0].sql, DAILY_INSERT_SQL);
        assert!(plan.stmts[1].sql.contains("audit_events"));
        assert!(has_text_param(&plan.stmts[1], AUDIT_ID));
        assert_eq!(plan.stmts[2].sql, DAILY_TEXTS_INSERT_SQL);
        assert!(last_param_is_audit_id(&plan.stmts[2]));
        assert_eq!(plan.stmts[3].sql, DAILY_BUMP_SQL);
        assert!(last_param_is_audit_id(&plan.stmts[3]));
    }

    #[test]
    fn update_and_delete_plans_follow_the_anchored_order() {
        let update = plan_update(&ctx(), &sample(), &sample(), &love_keys(), AUDIT_ID).unwrap();
        assert_eq!(update.stmts.len(), 5);
        assert_eq!(update.stmts[0].sql, DAILY_UPDATE_SQL);
        assert!(update.stmts[1].sql.contains("audit_events"));
        assert_eq!(update.stmts[2].sql, DAILY_TEXTS_REPLACE_SQL);
        assert!(last_param_is_audit_id(&update.stmts[2]));
        assert_eq!(update.stmts[3].sql, DAILY_TEXTS_INSERT_SQL);
        assert_eq!(update.stmts[4].sql, DAILY_BUMP_SQL);
        let delete = plan_delete(&ctx(), "the-fool", AUDIT_ID);
        assert_eq!(delete.len(), 4);
        assert_eq!(delete[0].sql, DAILY_TEXTS_DELETE_SQL);
        assert_eq!(delete[1].sql, DAILY_DELETE_SQL);
        assert!(delete[2].sql.contains("audit_events"));
        assert_eq!(delete[3].sql, DAILY_BUMP_SQL);
    }

    #[test]
    fn statement_budget_stays_far_below_the_limit() {
        let create = plan_create(&ctx(), &sample(), &love_keys(), AUDIT_ID).unwrap();
        let update = plan_update(&ctx(), &sample(), &sample(), &love_keys(), AUDIT_ID).unwrap();
        let delete = plan_delete(&ctx(), "the-fool", AUDIT_ID);
        let (meta_stmts, _) =
            plan_metadata(&ctx(), &metadata_body("live"), &metadata_stored(), AUDIT_ID);
        assert_eq!(meta_stmts.len(), 3);
        // Auth costs 2, the read batch 2 (update) or 1, the applied probe 1.
        let worst = [
            create.stmts.len() + 1,
            update.stmts.len() + 2,
            delete.len(),
            meta_stmts.len() + 1,
        ]
        .into_iter()
        .max()
        .unwrap();
        assert_eq!(worst, 7);
        assert!(2 + worst < 12, "worst case is {} statements", 2 + worst + 1);
    }

    #[test]
    fn every_statement_binds_exactly_its_placeholders() {
        let create = plan_create(&ctx(), &sample(), &love_keys(), AUDIT_ID).unwrap();
        let update = plan_update(&ctx(), &sample(), &sample(), &love_keys(), AUDIT_ID).unwrap();
        let delete = plan_delete(&ctx(), "the-fool", AUDIT_ID);
        let (meta, _) = plan_metadata(&ctx(), &metadata_body("live"), &metadata_stored(), AUDIT_ID);
        let reads = [
            entry_read_stmt("the-fool"),
            keys_read_stmt(),
            meta_read_stmt(),
        ];
        for stmt in create
            .stmts
            .iter()
            .chain(update.stmts.iter())
            .chain(delete.iter())
            .chain(meta.iter())
            .chain(reads.iter())
        {
            assert_eq!(
                highest_placeholder(stmt.sql),
                stmt.params.len(),
                "{}",
                stmt.sql
            );
        }
        assert_eq!(create.stmts[0].params.len(), 18);
        assert_eq!(update.stmts[0].params.len(), 18);
    }

    #[test]
    fn love_texts_travel_as_one_json_parameter_and_null_entries_are_skipped_by_sql() {
        let plan = plan_create(&ctx(), &sample(), &love_keys(), AUDIT_ID).unwrap();
        assert!(matches!(
            &plan.stmts[2].params[1],
            SqlParam::Text(json) if json.as_str() == r#"{"crush":null,"single":"a"}"#
        ));
        assert!(DAILY_TEXTS_INSERT_SQL.contains("j.value IS NOT NULL"));
        assert!(
            DAILY_TEXTS_INSERT_SQL.contains("EXISTS (SELECT 1 FROM audit_events WHERE id = ?3)")
        );
    }

    #[test]
    fn submitted_values_never_reach_the_sql_text() {
        let mut body = sample();
        body.name = "'); DROP TABLE cards;--".to_string();
        let plan = plan_create(&ctx(), &body, &love_keys(), AUDIT_ID).unwrap();
        for stmt in &plan.stmts {
            assert!(!stmt.sql.contains("DROP TABLE"));
            assert!(!stmt.sql.contains("the-fool"));
        }
        assert!(has_text_param(&plan.stmts[0], "DROP TABLE cards"));
    }

    #[test]
    fn audit_rows_carry_field_names_only() {
        let mut body = sample();
        body.name = "SECRET-NAME".to_string();
        let update = plan_update(&ctx(), &body, &sample(), &love_keys(), AUDIT_ID).unwrap();
        let audit = &update.stmts[1];
        assert!(has_text_param(audit, r#""changed_fields":["name"]"#));
        assert!(!has_text_param(audit, "SECRET-NAME"));
        let delete = plan_delete(&ctx(), "the-fool", AUDIT_ID);
        assert!(has_text_param(&delete[2], r#""action":"delete""#));
        assert!(has_text_param(&delete[2], r#""changed_fields":[]"#));
        assert!(has_text_param(&delete[2], "daily_card"));
    }

    #[test]
    fn unknown_love_status_key_is_invalid_reference_even_with_a_null_text() {
        let mut body = sample();
        body.content
            .love_by_status
            .insert("widowed".to_string(), None);
        for result in [
            plan_create(&ctx(), &body, &love_keys(), AUDIT_ID).map(|_| ()),
            plan_update(&ctx(), &body, &sample(), &love_keys(), AUDIT_ID).map(|_| ()),
        ] {
            let err = result.unwrap_err();
            assert_eq!(err.status, StatusCode::BAD_REQUEST);
            assert_eq!(err.code, "INVALID_REFERENCE");
        }
    }

    #[test]
    fn the_response_record_has_every_love_key_and_computed_missing_fields() {
        let plan = plan_create(&ctx(), &sample(), &love_keys(), AUDIT_ID).unwrap();
        assert_eq!(plan.record.content.love_by_status.len(), 3);
        assert_eq!(
            plan.record.missing_fields,
            Some(vec![
                "content.love_by_status.crush".to_string(),
                "content.love_by_status.complicated".to_string(),
            ])
        );
    }

    #[test]
    fn stored_entry_rows_parse_as_sqlite_json_object_writes_them() {
        let row = r#"{"card_id":"the-fool","name":"The Fool","arcana":"major","reading_mode":"daily_single","time_horizon":"today","orientation":"upright_only","content_status":"draft","approved_for_web":0,"theme":"t","overview":"o","work":"w","money":"m","rabbit_message":"r","colors":"c","affirmation":"f","summary_theme":"s","overview_theme":null,"sort_order":3,"love_by_status":{"single":"a","complicated":null}}"#;
        let stored = parse_entry(&[row.to_string()]).unwrap().unwrap();
        assert_eq!(stored.card_id, "the-fool");
        assert!(!stored.approved_for_web);
        assert_eq!(stored.sort_order, 3);
        assert_eq!(stored.variants.overview_theme, None);
        assert_eq!(stored.missing_fields, None);
        assert_eq!(
            stored.content.love_by_status.get("complicated"),
            Some(&None)
        );
        assert_eq!(parse_entry(&[]).unwrap(), None);
        assert!(parse_entry(&["not json".to_string()]).is_err());
    }

    #[test]
    fn keys_and_meta_rows_parse() {
        let keys = parse_keys(&[
            r#"{"key":"single","daily_sort_order":0}"#.to_string(),
            r#"{"key":"crush","daily_sort_order":1}"#.to_string(),
        ])
        .unwrap();
        assert_eq!(keys, vec!["single".to_string(), "crush".to_string()]);
        let meta = parse_meta(&[r#"{"schema_version":1,"version":"daily-v1","updated":"2026-10-20","status":"draft","scope":"daily","auto_fallback_to_general_or_spread":1}"#.to_string()])
            .unwrap()
            .unwrap();
        assert_eq!(meta.version, "daily-v1");
        assert!(meta.auto_fallback_to_general_or_spread);
        assert_eq!(parse_meta(&[]).unwrap(), None);
    }

    #[test]
    fn metadata_plan_sets_the_bumped_version_and_audits_key_one() {
        let (stmts, response) =
            plan_metadata(&ctx(), &metadata_body("live"), &metadata_stored(), AUDIT_ID);
        assert_eq!(stmts.len(), 3);
        assert_eq!(stmts[0].sql, DAILY_META_UPDATE_SQL);
        assert_eq!(stmts[2].sql, DAILY_BUMP_SQL);
        assert_eq!(response.version, "daily-v1-draft-2026-11-21");
        assert_eq!(response.updated, "2026-11-21");
        assert_eq!(response.status, "live");
        assert!(has_text_param(&stmts[1], r#""key":"1""#));
        assert!(has_text_param(&stmts[1], r#""changed_fields":["status"]"#));
        let (same, _) = plan_metadata(
            &ctx(),
            &metadata_body("draft"),
            &metadata_stored(),
            AUDIT_ID,
        );
        assert!(has_text_param(&same[1], r#""changed_fields":[]"#));
    }

    #[test]
    fn read_statements_are_static_and_take_the_card_id_as_a_parameter() {
        let stmt = entry_read_stmt("the-fool");
        assert!(!stmt.sql.contains("the-fool"));
        assert!(matches!(&stmt.params[..], [SqlParam::Text(id)] if id.as_str() == "the-fool"));
        assert!(keys_read_stmt().params.is_empty());
        assert!(meta_read_stmt().params.is_empty());
    }
}
