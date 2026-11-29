//! Art entry writes on the in-memory master data (plan SPEC-002b-p3). Same checks and audit
//! field lists as the D1 adapter. Rows are p1's `CardArtRow` values in `MasterState.card_art`
//! (`sort_order` is taken from the card when read, so it is stored as 0 here).

use super::{MasterState, MemoryMasterData};
use crate::error::AppError;
use crate::master_data::card_rules::CardArtFacts;
use crate::master_data::model::CardArtWrite;
use crate::master_data::write::{all_fields, changed_fields, Action, AuditSpec, Entity, WriteCtx};
use backend_master_data::rows::CardArtRow;

fn to_write(row: &CardArtRow) -> CardArtWrite {
    CardArtWrite {
        id: row.id.clone(),
        art: row.art.clone(),
        width: row.width,
        height: row.height,
        rendered_width: row.rendered_width,
        rendered_height: row.rendered_height,
        sha256: row.sha256.clone(),
        bytes: row.bytes,
    }
}

fn to_row(state: &MasterState, entry: &CardArtWrite) -> CardArtRow {
    CardArtRow {
        id: entry.id.clone(),
        art: entry.art.clone(),
        width: entry.width,
        height: entry.height,
        rendered_width: entry.rendered_width,
        rendered_height: entry.rendered_height,
        sha256: entry.sha256.clone(),
        bytes: entry.bytes,
        sort_order: state.cards.get(&entry.id).map_or(0, |card| card.sort_order),
    }
}

fn card_art_facts(state: &MasterState, id: &str) -> CardArtFacts {
    CardArtFacts {
        stored: state.card_art.get(id).map(to_write),
        card_art: state.cards.get(id).map(|card| card.art.clone()),
    }
}

fn audit(action: Action, key: &str, changed_fields: Vec<String>) -> AuditSpec {
    AuditSpec {
        entity: Entity::CardArt,
        action,
        key: key.to_string(),
        changed_fields,
    }
}

pub fn create_card_art(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    entry: CardArtWrite,
) -> Result<CardArtWrite, AppError> {
    store.apply_write(ctx, |state| {
        card_art_facts(state, &entry.id).check_create(&entry)?;
        let row = to_row(state, &entry);
        state.card_art.insert(entry.id.clone(), row);
        let spec = audit(Action::Create, &entry.id, all_fields(&entry, &[]));
        Ok((entry.clone(), vec![spec]))
    })
}

pub fn update_card_art(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    id: &str,
    entry: CardArtWrite,
) -> Result<CardArtWrite, AppError> {
    store.apply_write(ctx, |state| {
        let facts = card_art_facts(state, id);
        facts.check_update(&entry)?;
        let fields = facts
            .stored
            .as_ref()
            .map(|stored| changed_fields(stored, &entry, &[]))
            .unwrap_or_default();
        let row = to_row(state, &entry);
        state.card_art.insert(id.to_string(), row);
        Ok((entry.clone(), vec![audit(Action::Update, id, fields)]))
    })
}

pub fn delete_card_art(store: &MemoryMasterData, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
    store.apply_write(ctx, |state| {
        card_art_facts(state, id).check_delete()?;
        state.card_art.remove(id);
        Ok(((), vec![audit(Action::Delete, id, Vec::new())]))
    })
}
