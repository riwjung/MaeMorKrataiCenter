//! Admin GETs on the memory adapter (task 06 replaces these stubs).

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::{AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite};
use crate::master_data::store::not_implemented;

pub fn admin_cards(_store: &MemoryMasterData) -> Result<Vec<CardWrite>, AppError> {
    Err(not_implemented("admin_cards"))
}

pub fn admin_daily(_store: &MemoryMasterData) -> Result<AdminDailyDocument, AppError> {
    Err(not_implemented("admin_daily"))
}

pub fn admin_card_art(_store: &MemoryMasterData) -> Result<Vec<CardArtWrite>, AppError> {
    Err(not_implemented("admin_card_art"))
}

pub fn admin_reading_config(_store: &MemoryMasterData) -> Result<AdminReadingConfig, AppError> {
    Err(not_implemented("admin_reading_config"))
}
