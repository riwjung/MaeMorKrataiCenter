//! Suggested questions; admin-created ids are UUIDv4 (SPEC-002b-p2 fills the stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::{SuggestionCreate, SuggestionRecord};
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub async fn create_suggestion(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _suggestion: SuggestionCreate,
) -> Result<SuggestionRecord, AppError> {
    Err(not_implemented("create_suggestion"))
}

pub async fn update_suggestion(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _id: &str,
    _suggestion: SuggestionRecord,
) -> Result<SuggestionRecord, AppError> {
    Err(not_implemented("update_suggestion"))
}

pub async fn delete_suggestion(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _id: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_suggestion"))
}
