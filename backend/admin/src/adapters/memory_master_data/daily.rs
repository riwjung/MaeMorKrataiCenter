//! Daily entries and metadata on the memory adapter (SPEC-002b-p4 fills the stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::{DailyCardWrite, DailyMetadata, DailyMetadataWrite};
use crate::master_data::store::not_implemented;
use crate::master_data::write::WriteCtx;

pub fn create_daily_card(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _entry: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    Err(not_implemented("create_daily_card"))
}

pub fn update_daily_card(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
    _entry: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    Err(not_implemented("update_daily_card"))
}

pub fn delete_daily_card(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _card_id: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_daily_card"))
}

pub fn update_daily_metadata(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _metadata: DailyMetadataWrite,
) -> Result<DailyMetadata, AppError> {
    Err(not_implemented("update_daily_metadata"))
}
