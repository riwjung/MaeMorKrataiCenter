//! Card art entries on the memory adapter (SPEC-002b-p3 fills the stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::CardArtWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub fn create_card_art(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _art: CardArtWrite,
) -> Result<CardArtWrite, AppError> {
    Err(not_implemented("create_card_art"))
}

pub fn update_card_art(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
    _art: CardArtWrite,
) -> Result<CardArtWrite, AppError> {
    Err(not_implemented("update_card_art"))
}

pub fn delete_card_art(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_card_art"))
}
