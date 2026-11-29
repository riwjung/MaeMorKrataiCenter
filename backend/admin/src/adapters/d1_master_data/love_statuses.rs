//! Love statuses, with the stored-text guard and the daily bump (SPEC-002b-p3 fills the stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::LoveStatusWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub async fn create_love_status(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    Err(not_implemented("create_love_status"))
}

pub async fn update_love_status(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
    _status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    Err(not_implemented("update_love_status"))
}

pub async fn delete_love_status(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_love_status"))
}
