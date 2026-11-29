//! Daily entries and daily metadata (SPEC-002b-p4 adds the entity code below the bump).
//! The bump is shared with love-status writes (SPEC-002b-p3), so SPEC-002b-p1 owns it.

use crate::adapters::d1_master_data::stmt::{SqlParam, SqlStmt};
use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::{DailyCardWrite, DailyMetadata, DailyMetadataWrite};
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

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

pub async fn create_daily_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _entry: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    Err(not_implemented("create_daily_card"))
}

pub async fn update_daily_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
    _entry: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    Err(not_implemented("update_daily_card"))
}

pub async fn delete_daily_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_daily_card"))
}

pub async fn update_daily_metadata(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _metadata: DailyMetadataWrite,
) -> Result<DailyMetadata, AppError> {
    Err(not_implemented("update_daily_metadata"))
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
