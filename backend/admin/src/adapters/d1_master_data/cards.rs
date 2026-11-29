//! Cards with their `card_meanings` and `card_details` rows (SPEC-002b-p3 fills the stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::CardWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub async fn create_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _card: CardWrite,
) -> Result<CardWrite, AppError> {
    Err(not_implemented("create_card"))
}

pub async fn update_card(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _id: &str,
    _card: CardWrite,
) -> Result<CardWrite, AppError> {
    Err(not_implemented("update_card"))
}

pub async fn delete_card(_db: &D1MasterData, _ctx: &WriteCtx, _id: &str) -> Result<(), AppError> {
    Err(not_implemented("delete_card"))
}
