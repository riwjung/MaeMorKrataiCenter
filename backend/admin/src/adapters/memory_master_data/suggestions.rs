//! Suggestions on the memory adapter (SPEC-002b-p2 fills the stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::{SuggestionCreate, SuggestionRecord};
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub fn create_suggestion(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _suggestion: SuggestionCreate,
) -> Result<SuggestionRecord, AppError> {
    Err(not_implemented("create_suggestion"))
}

pub fn update_suggestion(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _id: &str,
    _suggestion: SuggestionRecord,
) -> Result<SuggestionRecord, AppError> {
    Err(not_implemented("update_suggestion"))
}

pub fn delete_suggestion(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _id: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_suggestion"))
}
