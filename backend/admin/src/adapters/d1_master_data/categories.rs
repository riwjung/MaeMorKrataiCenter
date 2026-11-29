//! Categories, including the D10 delete (SPEC-002b-p2 fills the stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::CategoryWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub async fn create_category(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _category: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    Err(not_implemented("create_category"))
}

pub async fn update_category(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
    _category: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    Err(not_implemented("update_category"))
}

pub async fn delete_category(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_category"))
}
