//! Situations on the memory adapter (SPEC-002b-p2 fills the stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::SituationWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub fn create_situation(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _situation: SituationWrite,
) -> Result<SituationWrite, AppError> {
    Err(not_implemented("create_situation"))
}

pub fn update_situation(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _key: &str,
    _situation: SituationWrite,
) -> Result<SituationWrite, AppError> {
    Err(not_implemented("update_situation"))
}

pub fn delete_situation(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_situation"))
}
