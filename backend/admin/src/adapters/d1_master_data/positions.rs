//! 3-card positions (SPEC-002b-p2 fills the stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::PositionWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub async fn create_position(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _position: PositionWrite,
) -> Result<PositionWrite, AppError> {
    Err(not_implemented("create_position"))
}

pub async fn update_position(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
    _position: PositionWrite,
) -> Result<PositionWrite, AppError> {
    Err(not_implemented("update_position"))
}

pub async fn delete_position(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_position"))
}
