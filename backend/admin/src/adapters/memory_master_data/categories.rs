//! Categories on the memory adapter (SPEC-002b-p2 fills the stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::CategoryWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub fn create_category(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _category: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    Err(not_implemented("create_category"))
}

pub fn update_category(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _key: &str,
    _category: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    Err(not_implemented("update_category"))
}

pub fn delete_category(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_category"))
}
