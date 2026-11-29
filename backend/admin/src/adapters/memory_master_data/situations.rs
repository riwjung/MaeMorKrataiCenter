//! Memory-adapter situation writes (SPEC-002b p2). Same rules and audit rows as the D1 adapter; rows live in
//! p1's `MasterState`.

use super::{MasterState, MemoryMasterData};
use crate::error::AppError;
use crate::master_data::model::SituationWrite;
use crate::master_data::write::{all_fields, changed_fields, Action, AuditSpec, Entity, WriteCtx};
use backend_master_data::rows::SituationRow;

fn to_write(row: &SituationRow) -> SituationWrite {
    SituationWrite {
        key: row.key.clone(),
        category: row.category.clone(),
        label: row.label.clone(),
        sort_order: row.sort_order,
    }
}

fn to_row(body: &SituationWrite) -> SituationRow {
    SituationRow {
        key: body.key.clone(),
        category: body.category.clone(),
        label: body.label.clone(),
        sort_order: body.sort_order,
    }
}

fn require_category(state: &MasterState, category: &Option<String>) -> Result<(), AppError> {
    match category {
        Some(key) if !state.categories.contains_key(key) => {
            Err(AppError::invalid_reference("Category does not exist."))
        }
        _ => Ok(()),
    }
}

pub fn create_situation(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    body: SituationWrite,
) -> Result<SituationWrite, AppError> {
    store.apply_write(ctx, |state| {
        if state.situations.contains_key(&body.key) {
            return Err(AppError::conflict("Situation already exists."));
        }
        require_category(state, &body.category)?;
        state.situations.insert(body.key.clone(), to_row(&body));
        let spec = AuditSpec {
            entity: Entity::Situation,
            action: Action::Create,
            key: body.key.clone(),
            changed_fields: all_fields(&body, &[]),
        };
        Ok((body.clone(), vec![spec]))
    })
}

pub fn update_situation(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    key: &str,
    body: SituationWrite,
) -> Result<SituationWrite, AppError> {
    if key != body.key {
        return Err(AppError::validation_failed("Path key and body key differ."));
    }
    store.apply_write(ctx, |state| {
        let Some(stored) = state.situations.get(key).map(to_write) else {
            return Err(AppError::not_found("Situation not found."));
        };
        let fields = changed_fields(&stored, &body, &[]);
        require_category(state, &body.category)?;
        state.situations.insert(body.key.clone(), to_row(&body));
        let spec = AuditSpec {
            entity: Entity::Situation,
            action: Action::Update,
            key: body.key.clone(),
            changed_fields: fields,
        };
        Ok((body.clone(), vec![spec]))
    })
}

pub fn delete_situation(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    key: &str,
) -> Result<(), AppError> {
    store.apply_write(ctx, |state| {
        if state.situations.remove(key).is_none() {
            return Err(AppError::not_found("Situation not found."));
        }
        let spec = AuditSpec {
            entity: Entity::Situation,
            action: Action::Delete,
            key: key.to_string(),
            changed_fields: Vec::new(),
        };
        Ok(((), vec![spec]))
    })
}
