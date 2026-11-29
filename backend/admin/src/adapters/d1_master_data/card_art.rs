//! Card art entries (SPEC-002b-p3 fills the stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::CardArtWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub async fn create_card_art(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _art: CardArtWrite,
) -> Result<CardArtWrite, AppError> {
    Err(not_implemented("create_card_art"))
}

pub async fn update_card_art(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
    _art: CardArtWrite,
) -> Result<CardArtWrite, AppError> {
    Err(not_implemented("update_card_art"))
}

pub async fn delete_card_art(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_card_art"))
}
