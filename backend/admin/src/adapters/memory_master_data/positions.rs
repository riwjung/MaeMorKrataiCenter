//! Memory-adapter position writes (SPEC-002b p2). Same rules and audit rows as the D1 adapter; rows live in
//! p1's `MasterState`.

use super::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::PositionWrite;
use crate::master_data::write::{all_fields, changed_fields, Action, AuditSpec, Entity, WriteCtx};
use backend_master_data::rows::PositionRow;

fn to_write(row: &PositionRow) -> PositionWrite {
    PositionWrite {
        key: row.key.clone(),
        label: row.label.clone(),
        sort_order: row.sort_order,
    }
}

fn to_row(body: &PositionWrite) -> PositionRow {
    PositionRow {
        key: body.key.clone(),
        label: body.label.clone(),
        sort_order: body.sort_order,
    }
}

pub fn create_position(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    body: PositionWrite,
) -> Result<PositionWrite, AppError> {
    store.apply_write(ctx, |state| {
        if state.positions.contains_key(&body.key) {
            return Err(AppError::conflict("Position already exists."));
        }
        state.positions.insert(body.key.clone(), to_row(&body));
        let spec = AuditSpec {
            entity: Entity::Position,
            action: Action::Create,
            key: body.key.clone(),
            changed_fields: all_fields(&body, &[]),
        };
        Ok((body.clone(), vec![spec]))
    })
}

pub fn update_position(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    key: &str,
    body: PositionWrite,
) -> Result<PositionWrite, AppError> {
    if key != body.key {
        return Err(AppError::validation_failed("Path key and body key differ."));
    }
    store.apply_write(ctx, |state| {
        let Some(stored) = state.positions.get(key).map(to_write) else {
            return Err(AppError::not_found("Position not found."));
        };
        let fields = changed_fields(&stored, &body, &[]);
        state.positions.insert(body.key.clone(), to_row(&body));
        let spec = AuditSpec {
            entity: Entity::Position,
            action: Action::Update,
            key: body.key.clone(),
            changed_fields: fields,
        };
        Ok((body.clone(), vec![spec]))
    })
}

pub fn delete_position(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    key: &str,
) -> Result<(), AppError> {
    store.apply_write(ctx, |state| {
        if state.positions.remove(key).is_none() {
            return Err(AppError::not_found("Position not found."));
        }
        let spec = AuditSpec {
            entity: Entity::Position,
            action: Action::Delete,
            key: key.to_string(),
            changed_fields: Vec::new(),
        };
        Ok(((), vec![spec]))
    })
}
