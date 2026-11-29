//! Situations of non-love categories (SPEC-002b-p2 fills the stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::SituationWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub async fn create_situation(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _situation: SituationWrite,
) -> Result<SituationWrite, AppError> {
    Err(not_implemented("create_situation"))
}

pub async fn update_situation(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
    _situation: SituationWrite,
) -> Result<SituationWrite, AppError> {
    Err(not_implemented("update_situation"))
}

pub async fn delete_situation(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_situation"))
}
