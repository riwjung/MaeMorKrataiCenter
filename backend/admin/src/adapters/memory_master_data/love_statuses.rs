//! Love-status writes on the in-memory master data (plan SPEC-002b-p3). Mirrors the D1 batch:
//! `NULL` text rows of a deleted status go, a stored text blocks the delete (409), and every
//! write bumps the daily `updated` / `version` through `MasterState::bump_daily` (the same
//! `bump_version` rule). Rows are p1's `LoveStatusRow` values in `MasterState.love_statuses`.

use super::{MasterState, MemoryMasterData};
use crate::error::AppError;
use crate::master_data::card_rules::LoveStatusFacts;
use crate::master_data::model::LoveStatusWrite;
use crate::master_data::write::{all_fields, changed_fields, Action, AuditSpec, Entity, WriteCtx};
use backend_master_data::rows::{LoveStatusRow, TextMap};

fn to_write(row: &LoveStatusRow) -> LoveStatusWrite {
    LoveStatusWrite {
        key: row.key.clone(),
        daily_label: row.daily_label.clone(),
        reading_label: row.reading_label.clone(),
        daily_sort_order: row.daily_sort_order,
        reading_sort_order: row.reading_sort_order,
    }
}

fn to_row(status: &LoveStatusWrite) -> LoveStatusRow {
    LoveStatusRow {
        key: status.key.clone(),
        daily_label: status.daily_label.clone(),
        reading_label: status.reading_label.clone(),
        daily_sort_order: status.daily_sort_order,
        reading_sort_order: status.reading_sort_order,
    }
}

fn has_text(map: &TextMap, key: &str) -> bool {
    matches!(map.get(key), Some(Some(_)))
}

fn love_status_facts(state: &MasterState, key: &str) -> LoveStatusFacts {
    let card_texts: usize = state
        .cards
        .values()
        .map(|card| {
            usize::from(has_text(&card.meanings, key)) + usize::from(has_text(&card.details, key))
        })
        .sum();
    let daily_texts = state
        .daily_cards
        .values()
        .filter(|entry| has_text(&entry.love_by_status, key))
        .count();
    LoveStatusFacts {
        stored: state.love_statuses.get(key).map(to_write),
        stored_texts: i64::try_from(card_texts + daily_texts).unwrap_or(i64::MAX),
    }
}

/// Drops the `NULL` row of `key`; the caller already refused the delete if a text exists.
fn remove_null_row(map: &mut TextMap, key: &str) {
    if matches!(map.get(key), Some(None)) {
        map.remove(key);
    }
}

fn audit(action: Action, key: &str, changed_fields: Vec<String>) -> AuditSpec {
    AuditSpec {
        entity: Entity::LoveStatus,
        action,
        key: key.to_string(),
        changed_fields,
    }
}

pub fn create_love_status(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    store.apply_write(ctx, |state| {
        love_status_facts(state, &status.key).check_create()?;
        state
            .love_statuses
            .insert(status.key.clone(), to_row(&status));
        state.bump_daily(&ctx.today);
        let spec = audit(Action::Create, &status.key, all_fields(&status, &[]));
        Ok((status.clone(), vec![spec]))
    })
}

pub fn update_love_status(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    key: &str,
    status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    store.apply_write(ctx, |state| {
        let facts = love_status_facts(state, key);
        facts.check_update()?;
        let fields = facts
            .stored
            .as_ref()
            .map(|stored| changed_fields(stored, &status, &[]))
            .unwrap_or_default();
        state.love_statuses.insert(key.to_string(), to_row(&status));
        state.bump_daily(&ctx.today);
        Ok((status.clone(), vec![audit(Action::Update, key, fields)]))
    })
}

pub fn delete_love_status(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    key: &str,
) -> Result<(), AppError> {
    store.apply_write(ctx, |state| {
        love_status_facts(state, key).check_delete()?;
        for card in state.cards.values_mut() {
            remove_null_row(&mut card.meanings, key);
            remove_null_row(&mut card.details, key);
        }
        for entry in state.daily_cards.values_mut() {
            remove_null_row(&mut entry.love_by_status, key);
        }
        state.love_statuses.remove(key);
        state.bump_daily(&ctx.today);
        Ok(((), vec![audit(Action::Delete, key, Vec::new())]))
    })
}
