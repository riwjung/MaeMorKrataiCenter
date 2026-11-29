//! Love statuses on the memory adapter (SPEC-002b-p3 fills the stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::LoveStatusWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub fn create_love_status(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    Err(not_implemented("create_love_status"))
}

pub fn update_love_status(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _key: &str,
    _status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    Err(not_implemented("update_love_status"))
}

pub fn delete_love_status(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_love_status"))
}
