//! Memory-adapter category writes (SPEC-002b p2). Same rules and audit rows as the D1 adapter; rows live in
//! p1's `MasterState`.

use super::MemoryMasterData;
use crate::error::AppError;
use crate::master_data::model::CategoryWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::{all_fields, changed_fields, Action, AuditSpec, Entity, WriteCtx};
use backend_master_data::rows::CategoryRow;

fn to_write(row: &CategoryRow) -> CategoryWrite {
    CategoryWrite {
        key: row.key.clone(),
        label: row.label.clone(),
        icon: row.icon.clone(),
        hint: row.hint.clone(),
        sort_order: row.sort_order,
    }
}

fn to_row(body: &CategoryWrite) -> CategoryRow {
    CategoryRow {
        key: body.key.clone(),
        label: body.label.clone(),
        icon: body.icon.clone(),
        hint: body.hint.clone(),
        sort_order: body.sort_order,
    }
}

pub fn create_category(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    body: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    store.apply_write(ctx, |state| {
        if state.categories.contains_key(&body.key) {
            return Err(AppError::conflict("Category already exists."));
        }
        state.categories.insert(body.key.clone(), to_row(&body));
        let spec = AuditSpec {
            entity: Entity::Category,
            action: Action::Create,
            key: body.key.clone(),
            changed_fields: all_fields(&body, &[]),
        };
        Ok((body.clone(), vec![spec]))
    })
}

pub fn update_category(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    key: &str,
    body: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    if key != body.key {
        return Err(AppError::validation_failed("Path key and body key differ."));
    }
    store.apply_write(ctx, |state| {
        let Some(stored) = state.categories.get(key).map(to_write) else {
            return Err(AppError::not_found("Category not found."));
        };
        let fields = changed_fields(&stored, &body, &[]);
        state.categories.insert(body.key.clone(), to_row(&body));
        let spec = AuditSpec {
            entity: Entity::Category,
            action: Action::Update,
            key: body.key.clone(),
            changed_fields: fields,
        };
        Ok((body.clone(), vec![spec]))
    })
}

/// p1's stub, unchanged: `mod.rs` still delegates here. Task 06 replaces it (and then removes the
/// `not_implemented` import).
pub fn delete_category(
    _store: &MemoryMasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_category"))
}
