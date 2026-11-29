//! Card writes on the in-memory master data (plan SPEC-002b-p3). Same checks and audit field
//! lists as the D1 adapter. `apply_write` applies the change to a clone and keeps it only when the
//! whole write succeeds, like a D1 batch. Rows are p1's `CardRow` values in `MasterState.cards`.

use super::{MasterState, MemoryMasterData};
use crate::error::AppError;
use crate::master_data::card_rules::CardFacts;
use crate::master_data::model::CardWrite;
use crate::master_data::write::{all_fields, changed_fields, Action, AuditSpec, Entity, WriteCtx};
use backend_master_data::rows::CardRow;
use std::collections::HashMap;

fn to_write(row: &CardRow) -> CardWrite {
    CardWrite {
        id: row.id.clone(),
        name: row.name.clone(),
        keyword: row.keyword.clone(),
        art: row.art.clone(),
        meanings: row
            .meanings
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        details: row
            .details
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        sort_order: row.sort_order,
    }
}

/// Only keys with text are kept, as the D1 adapter writes no `NULL` rows.
fn to_row(card: &CardWrite) -> CardRow {
    let kept = |map: &std::collections::BTreeMap<String, Option<String>>| -> HashMap<String, Option<String>> {
        map.iter()
            .filter(|(_, text)| text.is_some())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    };
    CardRow {
        id: card.id.clone(),
        name: card.name.clone(),
        keyword: card.keyword.clone(),
        art: card.art.clone(),
        sort_order: card.sort_order,
        meanings: kept(&card.meanings),
        details: kept(&card.details),
    }
}

fn card_facts(state: &MasterState, id: &str) -> CardFacts {
    CardFacts {
        stored: state.cards.get(id).map(to_write),
        art_entry: state.card_art.get(id).map(|entry| entry.art.clone()),
        has_daily_entry: state.daily_cards.contains_key(id),
        love_status_keys: state.love_statuses.keys().cloned().collect(),
    }
}

fn audit(action: Action, key: &str, changed_fields: Vec<String>) -> AuditSpec {
    AuditSpec {
        entity: Entity::Card,
        action,
        key: key.to_string(),
        changed_fields,
    }
}

pub fn create_card(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    card: CardWrite,
) -> Result<CardWrite, AppError> {
    store.apply_write(ctx, |state| {
        card_facts(state, &card.id).check_create(&card)?;
        state.cards.insert(card.id.clone(), to_row(&card));
        let spec = audit(Action::Create, &card.id, all_fields(&card, &[]));
        Ok((card.clone(), vec![spec]))
    })
}

pub fn update_card(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    id: &str,
    card: CardWrite,
) -> Result<CardWrite, AppError> {
    store.apply_write(ctx, |state| {
        let facts = card_facts(state, id);
        facts.check_update(&card)?;
        let fields = facts
            .stored
            .as_ref()
            .map(|stored| changed_fields(stored, &card, &[]))
            .unwrap_or_default();
        state.cards.insert(id.to_string(), to_row(&card));
        Ok((card.clone(), vec![audit(Action::Update, id, fields)]))
    })
}

pub fn delete_card(store: &MemoryMasterData, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
    store.apply_write(ctx, |state| {
        card_facts(state, id).check_delete()?;
        state.cards.remove(id);
        Ok(((), vec![audit(Action::Delete, id, Vec::new())]))
    })
}
