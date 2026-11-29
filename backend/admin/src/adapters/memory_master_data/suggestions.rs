//! Memory-adapter suggestion writes (SPEC-002b p2). Same rules and audit rows as the D1 adapter; rows live in
//! p1's `MasterState`.

use super::{MasterState, MemoryMasterData};
use crate::error::AppError;
use crate::master_data::model::{SuggestionCreate, SuggestionRecord};
use crate::master_data::write::{all_fields, changed_fields, Action, AuditSpec, Entity, WriteCtx};
use backend_master_data::rows::SuggestionRow;
use uuid::Uuid;

fn to_write(row: &SuggestionRow) -> SuggestionRecord {
    SuggestionRecord {
        id: row.id.clone(),
        category: row.category.clone(),
        text: row.text.clone(),
        sort_order: row.sort_order,
    }
}

fn to_row(body: &SuggestionRecord) -> SuggestionRow {
    SuggestionRow {
        id: body.id.clone(),
        category: body.category.clone(),
        text: body.text.clone(),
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

pub fn create_suggestion(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    body: SuggestionCreate,
) -> Result<SuggestionRecord, AppError> {
    let body = SuggestionRecord {
        id: Uuid::new_v4().to_string(),
        category: body.category,
        text: body.text,
        sort_order: body.sort_order,
    };
    store.apply_write(ctx, |state| {
        if state.suggestions.contains_key(&body.id) {
            return Err(AppError::conflict("Suggestion already exists."));
        }
        require_category(state, &body.category)?;
        state.suggestions.insert(body.id.clone(), to_row(&body));
        let spec = AuditSpec {
            entity: Entity::Suggestion,
            action: Action::Create,
            key: body.id.clone(),
            changed_fields: all_fields(&body, &["id"]),
        };
        Ok((body.clone(), vec![spec]))
    })
}

pub fn update_suggestion(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    id: &str,
    body: SuggestionRecord,
) -> Result<SuggestionRecord, AppError> {
    if id != body.id {
        return Err(AppError::validation_failed("Path id and body id differ."));
    }
    store.apply_write(ctx, |state| {
        let Some(stored) = state.suggestions.get(id).map(to_write) else {
            return Err(AppError::not_found("Suggestion not found."));
        };
        let fields = changed_fields(&stored, &body, &[]);
        require_category(state, &body.category)?;
        state.suggestions.insert(body.id.clone(), to_row(&body));
        let spec = AuditSpec {
            entity: Entity::Suggestion,
            action: Action::Update,
            key: body.id.clone(),
            changed_fields: fields,
        };
        Ok((body.clone(), vec![spec]))
    })
}

pub fn delete_suggestion(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    id: &str,
) -> Result<(), AppError> {
    store.apply_write(ctx, |state| {
        if state.suggestions.remove(id).is_none() {
            return Err(AppError::not_found("Suggestion not found."));
        }
        let spec = AuditSpec {
            entity: Entity::Suggestion,
            action: Action::Delete,
            key: id.to_string(),
            changed_fields: Vec::new(),
        };
        Ok(((), vec![spec]))
    })
}
