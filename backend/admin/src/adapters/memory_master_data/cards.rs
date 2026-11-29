//! Cards on the memory adapter (SPEC-002b-p3 fills the stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::CardWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub fn create_card(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _card: CardWrite,
) -> Result<CardWrite, AppError> {
    Err(not_implemented("create_card"))
}

pub fn update_card(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _id: &str,
    _card: CardWrite,
) -> Result<CardWrite, AppError> {
    Err(not_implemented("update_card"))
}

pub fn delete_card(_store: &MemoryMasterData, _ctx: &WriteCtx, _id: &str) -> Result<(), AppError> {
    Err(not_implemented("delete_card"))
}
