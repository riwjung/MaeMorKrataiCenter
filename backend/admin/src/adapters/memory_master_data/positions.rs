//! Positions on the memory adapter (SPEC-002b-p2 fills the stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::PositionWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub fn create_position(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _position: PositionWrite,
) -> Result<PositionWrite, AppError> {
    Err(not_implemented("create_position"))
}

pub fn update_position(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _key: &str,
    _position: PositionWrite,
) -> Result<PositionWrite, AppError> {
    Err(not_implemented("update_position"))
}

pub fn delete_position(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_position"))
}
