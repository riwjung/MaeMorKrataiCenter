//! Admin GETs on D1: the shared read batches of `backend_master_data::sql`, parsed by the
//! shared parsers and assembled into write shapes by `master_data::read`. Each GET is one
//! D1 batch (at most 5 statements; with auth, at most 7 queries per request).

use crate::adapters::d1_master_data::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::{AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite};
use crate::master_data::read::{
    assemble_admin_card_art, assemble_admin_cards, assemble_admin_daily,
    assemble_admin_reading_config,
};
use backend_master_data::parse::{
    card_art_from_sets, daily_from_sets, reading_cards_from_sets, reading_config_from_sets,
};
use backend_master_data::sql::{
    CARD_ART_BATCH, DAILY_CARDS_BATCH, READING_CARDS_BATCH, READING_CONFIG_BATCH,
};

pub async fn admin_cards(db: &D1MasterData) -> Result<Vec<CardWrite>, AppError> {
    let sets = db.run_static_read(READING_CARDS_BATCH).await?;
    Ok(assemble_admin_cards(reading_cards_from_sets(sets)?))
}

pub async fn admin_daily(db: &D1MasterData) -> Result<AdminDailyDocument, AppError> {
    let sets = db.run_static_read(DAILY_CARDS_BATCH).await?;
    Ok(assemble_admin_daily(daily_from_sets(sets)?))
}

pub async fn admin_card_art(db: &D1MasterData) -> Result<Vec<CardArtWrite>, AppError> {
    let sets = db.run_static_read(CARD_ART_BATCH).await?;
    Ok(assemble_admin_card_art(card_art_from_sets(sets)?))
}

pub async fn admin_reading_config(db: &D1MasterData) -> Result<AdminReadingConfig, AppError> {
    let sets = db.run_static_read(READING_CONFIG_BATCH).await?;
    Ok(assemble_admin_reading_config(reading_config_from_sets(
        sets,
    )?))
}
