//! Admin GETs on D1 (task 06 replaces these stubs).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::{AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite};
use crate::master_data::store::not_implemented;

pub async fn admin_cards(_db: &D1MasterData) -> Result<Vec<CardWrite>, AppError> {
    Err(not_implemented("admin_cards"))
}

pub async fn admin_daily(_db: &D1MasterData) -> Result<AdminDailyDocument, AppError> {
    Err(not_implemented("admin_daily"))
}

pub async fn admin_card_art(_db: &D1MasterData) -> Result<Vec<CardArtWrite>, AppError> {
    Err(not_implemented("admin_card_art"))
}

pub async fn admin_reading_config(_db: &D1MasterData) -> Result<AdminReadingConfig, AppError> {
    Err(not_implemented("admin_reading_config"))
}
