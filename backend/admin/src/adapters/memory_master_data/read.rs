//! Admin GETs on the memory adapter, through the same assembly as D1.

use crate::adapters::memory_master_data::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::{AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite};
use crate::master_data::read::{
    assemble_admin_card_art, assemble_admin_cards, assemble_admin_daily,
    assemble_admin_reading_config,
};
use backend_master_data::parse::RowsError;
use backend_master_data::rows::{CardArtRow, DailyRows, ReadingCardRows, ReadingConfigRows};

pub fn admin_cards(store: &MemoryMasterData) -> Result<Vec<CardWrite>, AppError> {
    store.read(|state| {
        assemble_admin_cards(ReadingCardRows {
            love_statuses: state.love_statuses.values().cloned().collect(),
            cards: state.cards.values().cloned().collect(),
        })
    })
}

pub fn admin_daily(store: &MemoryMasterData) -> Result<AdminDailyDocument, AppError> {
    store
        .read(|state| {
            state.daily_meta.clone().map(|meta| {
                assemble_admin_daily(DailyRows {
                    meta,
                    love_statuses: state.love_statuses.values().cloned().collect(),
                    cards: state.daily_cards.values().cloned().collect(),
                })
            })
        })?
        .ok_or_else(|| AppError::from(RowsError::MissingDailyMeta))
}

pub fn admin_card_art(store: &MemoryMasterData) -> Result<Vec<CardArtWrite>, AppError> {
    store.read(|state| {
        assemble_admin_card_art(
            state
                .card_art
                .values()
                .map(|art| CardArtRow {
                    sort_order: state
                        .cards
                        .get(&art.id)
                        .map_or(art.sort_order, |card| card.sort_order),
                    ..art.clone()
                })
                .collect(),
        )
    })
}

pub fn admin_reading_config(store: &MemoryMasterData) -> Result<AdminReadingConfig, AppError> {
    store.read(|state| {
        assemble_admin_reading_config(ReadingConfigRows {
            categories: state.categories.values().cloned().collect(),
            situations: state.situations.values().cloned().collect(),
            suggestions: state.suggestions.values().cloned().collect(),
            positions: state.positions.values().cloned().collect(),
            love_statuses: state.love_statuses.values().cloned().collect(),
        })
    })
}
