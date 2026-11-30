---
model: sonnet
effort: medium
reason: "Complete code and tests supplied; the daily rules run on p1's in-memory state with the shared pure functions."
---

# Task 03: Memory adapter for daily writes

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If the error is a p1 name or signature that differs from the p1 Interface Ledger (task 05), report that instead of editing p1 files.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Preflight: `admin/src/adapters/memory_master_data/daily.rs` exists (p1 stub holding the four `pub fn` stubs with the trait-method names) and `MemoryMasterData` has `apply_write`, `snapshot`, `replace_state`, `fail_audit`, `db_down` (p1 task 05): `grep -n "pub fn apply_write\|pub fn snapshot\|pub fn replace_state" admin/src/adapters/memory_master_data/mod.rs` and `grep -n "daily::create_daily_card\|daily::update_daily_card\|daily::delete_daily_card\|daily::update_daily_metadata" admin/src/adapters/memory_master_data/mod.rs`. Stop and report if not.
- [ ] Append the test module `write_tests` to `daily.rs`, see red, replace the four stub functions with the production block, green, standards check

Design: the rules are written as functions over `&mut MasterState` that return the response and the `AuditSpec` list. `MemoryMasterData::apply_write` (p1) clones the state, runs the function, applies the fault hooks, appends the audit events and swaps the state in only on success, so a failing write leaves nothing behind, like a D1 batch. The state holds p1's shared-crate rows (`DailyCardRow` with flat text fields and a `love_by_status` `HashMap`, `DailyMetaRow`); private `to_row` / `to_write` helpers convert to and from `DailyCardWrite`. The memory adapter mirrors D1: an unknown card or love-status key is `INVALID_REFERENCE`, an existing entry on create is `CONFLICT`, a missing entry on update or delete is `NOT_FOUND`, and stored entries never keep `null` texts (`storage_form` before `to_row`). The daily bump is p1's `MasterState::bump_daily` (same `bump_version` rule as `DAILY_BUMP_SQL`).

## 2. Harness
None.

## 3. Tests

### File: `admin/src/adapters/memory_master_data/daily.rs` (append at the end of the file)
```rust
#[cfg(test)]
mod write_tests {
    use super::*;
    use axum::http::StatusCode;
    use serde_json::json;
    use std::sync::atomic::Ordering;

    fn ctx() -> WriteCtx {
        WriteCtx {
            actor_user_id: "admin-1".to_string(),
            request_id: "req-1".to_string(),
            now_secs: 1_795_237_200,
            today: "2026-11-21".to_string(),
        }
    }

    fn seeded() -> MemoryMasterData {
        let master = MemoryMasterData::seeded();
        let mut state = master.snapshot();
        let meta = state.daily_meta.as_mut().expect("the fixture needs a daily meta row");
        meta.version = "daily-v1-draft-2026-10-20".to_string();
        meta.updated = "2026-10-20".to_string();
        assert!(!state.daily_cards.is_empty(), "the fixture needs a daily entry");
        assert!(state.love_statuses.len() >= 2, "the fixture needs two love statuses");
        master.replace_state(state);
        master
    }

    fn meta(state: &MasterState) -> &DailyMetaRow {
        state.daily_meta.as_ref().expect("daily meta row")
    }

    fn first_entry(state: &MasterState) -> DailyCardWrite {
        to_write(state.daily_cards.values().next().expect("a daily entry"))
    }

    #[test]
    fn create_for_an_unknown_card_is_invalid_reference_and_changes_nothing() {
        let master = seeded();
        let mut state = master.snapshot();
        let mut body = first_entry(&state);
        body.card_id = "x-card".to_string();
        let err = create_in(&mut state, &ctx(), &body).unwrap_err();
        assert_eq!(err.status, StatusCode::BAD_REQUEST);
        assert_eq!(err.code, "INVALID_REFERENCE");
        assert_eq!(meta(&state).version, "daily-v1-draft-2026-10-20");
    }

    #[test]
    fn create_on_an_existing_entry_is_a_conflict() {
        let master = seeded();
        let mut state = master.snapshot();
        let body = first_entry(&state);
        let err = create_in(&mut state, &ctx(), &body).unwrap_err();
        assert_eq!(err.status, StatusCode::CONFLICT);
        assert_eq!(err.code, "CONFLICT");
    }

    #[test]
    fn delete_then_create_round_trips_and_bumps_the_version_date() {
        let master = seeded();
        let mut state = master.snapshot();
        let entry = first_entry(&state);
        let ((), audits) = delete_in(&mut state, &ctx(), &entry.card_id).unwrap();
        assert_eq!(audits[0].event_type(), "master_data.daily_card.delete");
        assert!(audits[0].changed_fields.is_empty());
        assert!(!state.daily_cards.contains_key(&entry.card_id));
        assert_eq!(meta(&state).version, "daily-v1-draft-2026-11-21");
        assert_eq!(meta(&state).updated, "2026-11-21");

        let (record, audits) = create_in(&mut state, &ctx(), &entry).unwrap();
        assert_eq!(audits[0].event_type(), "master_data.daily_card.create");
        assert_eq!(audits[0].changed_fields[0], "approved_for_web");
        assert_eq!(
            record.content.love_by_status.len(),
            state.love_statuses.len()
        );
        let stored = to_write(state.daily_cards.get(&entry.card_id).unwrap());
        assert_eq!(stored.missing_fields, None);
        assert!(state.daily_cards[&entry.card_id]
            .love_by_status
            .values()
            .all(Option::is_some));
    }

    #[test]
    fn update_for_unknown_entry_is_not_found() {
        let master = seeded();
        let mut state = master.snapshot();
        let body = first_entry(&state);
        let err = update_in(&mut state, &ctx(), "x-card", &body).unwrap_err();
        assert_eq!(err.status, StatusCode::NOT_FOUND);
        assert_eq!(err.code, "NOT_FOUND");
        assert_eq!(meta(&state).version, "daily-v1-draft-2026-10-20");
    }

    #[test]
    fn update_with_an_unknown_love_key_is_invalid_reference_even_for_null() {
        let master = seeded();
        let mut state = master.snapshot();
        let mut body = first_entry(&state);
        body.content.love_by_status.insert("widowed".to_string(), None);
        let err = update_in(&mut state, &ctx(), &body.card_id.clone(), &body).unwrap_err();
        assert_eq!(err.code, "INVALID_REFERENCE");
        assert_eq!(meta(&state).version, "daily-v1-draft-2026-10-20");
    }

    #[test]
    fn unchanged_update_lists_no_fields_and_still_bumps() {
        let master = seeded();
        let mut state = master.snapshot();
        let body = first_entry(&state);
        let (record, audits) = update_in(&mut state, &ctx(), &body.card_id.clone(), &body).unwrap();
        assert_eq!(audits[0].event_type(), "master_data.daily_card.update");
        assert!(audits[0].changed_fields.is_empty());
        assert_eq!(meta(&state).version, "daily-v1-draft-2026-11-21");
        assert!(record.missing_fields.is_some());
    }

    #[test]
    fn update_stores_changes_and_names_them() {
        let master = seeded();
        let mut state = master.snapshot();
        let mut body = first_entry(&state);
        body.name = "Renamed".to_string();
        body.sort_order += 1;
        let (record, audits) = update_in(&mut state, &ctx(), &body.card_id.clone(), &body).unwrap();
        assert_eq!(audits[0].changed_fields, vec!["name", "sort_order"]);
        assert_eq!(record.name, "Renamed");
        assert_eq!(state.daily_cards[&body.card_id].name, "Renamed");
    }

    #[test]
    fn delete_of_a_missing_entry_is_not_found_and_audits_nothing() {
        let master = seeded();
        let mut state = master.snapshot();
        let err = delete_in(&mut state, &ctx(), "x-card").unwrap_err();
        assert_eq!(err.code, "NOT_FOUND");
        assert_eq!(meta(&state).version, "daily-v1-draft-2026-10-20");
    }

    #[test]
    fn metadata_update_names_changed_fields_and_audits_key_one() {
        let master = seeded();
        let mut state = master.snapshot();
        let current = meta(&state).clone();
        let body: DailyMetadataWrite = serde_json::from_value(json!({
            "schema_version": current.schema_version,
            "status": "live-status",
            "scope": current.scope,
            "auto_fallback_to_general_or_spread": current.auto_fallback_to_general_or_spread
        }))
        .unwrap();
        let (response, audits) = metadata_in(&mut state, &ctx(), &body).unwrap();
        assert_eq!(audits[0].event_type(), "master_data.daily_metadata.update");
        assert_eq!(audits[0].key, "1");
        assert_eq!(audits[0].changed_fields, vec!["status"]);
        assert_eq!(response.status, "live-status");
        assert_eq!(response.version, "daily-v1-draft-2026-11-21");
        assert_eq!(response.updated, "2026-11-21");
    }

    #[test]
    fn a_failing_audit_or_a_down_database_leaves_the_state_unchanged() {
        let master = seeded();
        let before = meta(&master.snapshot()).version.clone();
        let entry_count = master.snapshot().daily_cards.len();
        let entry = first_entry(&master.snapshot());
        master.fail_audit.store(true, Ordering::SeqCst);
        let err = update_daily_card(&master, &ctx(), &entry.card_id, entry.clone()).unwrap_err();
        assert_eq!(err.status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(meta(&master.snapshot()).version, before);
        master.fail_audit.store(false, Ordering::SeqCst);
        master.db_down.store(true, Ordering::SeqCst);
        let err = delete_daily_card(&master, &ctx(), &entry.card_id).unwrap_err();
        assert_eq!(err.status, StatusCode::SERVICE_UNAVAILABLE);
        let after = master.snapshot();
        assert_eq!(after.daily_cards.len(), entry_count);
        assert!(after.daily_cards.contains_key(&entry.card_id));
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib adapters::memory_master_data::daily
```
Expected: FAIL to compile with `cannot find function 'create_in' in this scope`, `cannot find function 'update_in'`, `cannot find function 'delete_in'`, `cannot find function 'metadata_in'`, `cannot find function 'to_write'`. The module has 10 tests. If it fails for another reason (unresolved p1 imports), stop and report.

## 5. Implementation

### File: `admin/src/adapters/memory_master_data/daily.rs` (replace p1's four stub functions with the production block below; keep the test module)

Imports (replace the stub's import block; the test module uses `super::*`):
```rust
use super::{MasterState, MemoryMasterData};
use crate::error::AppError;
use crate::master_data::daily_diff::{
    changed_fields_on_create, changed_fields_on_metadata_update, changed_fields_on_update,
    daily_card_record, storage_form, unknown_love_key,
};
use crate::master_data::model::{
    DailyCardWrite, DailyContent, DailyMetadata, DailyMetadataWrite, DailyVariants,
};
use crate::master_data::write::{Action, AuditSpec, Entity, WriteCtx};
use backend_master_data::rows::{DailyCardRow, DailyMetaRow};
use std::collections::HashMap;
```

Block:
```rust
// ---- Daily entry and metadata writes (SPEC-002b p4) ----------------------------------------

fn to_write(row: &DailyCardRow) -> DailyCardWrite {
    DailyCardWrite {
        card_id: row.card_id.clone(),
        name: row.name.clone(),
        arcana: row.arcana.clone(),
        reading_mode: row.reading_mode.clone(),
        time_horizon: row.time_horizon.clone(),
        orientation: row.orientation.clone(),
        content_status: row.content_status.clone(),
        approved_for_web: row.approved_for_web,
        missing_fields: None,
        variants: DailyVariants {
            summary_theme: row.summary_theme.clone(),
            overview_theme: row.overview_theme.clone(),
        },
        content: DailyContent {
            theme: row.theme.clone(),
            overview: row.overview.clone(),
            work: row.work.clone(),
            money: row.money.clone(),
            love_by_status: row
                .love_by_status
                .iter()
                .map(|(key, text)| (key.clone(), text.clone()))
                .collect(),
            rabbit_message: row.rabbit_message.clone(),
            colors: row.colors.clone(),
            affirmation: row.affirmation.clone(),
        },
        sort_order: row.sort_order,
    }
}

/// The row of an entry; texts that are `null` are not stored (`storage_form`).
fn to_row(body: &DailyCardWrite) -> DailyCardRow {
    let stored = storage_form(body);
    DailyCardRow {
        card_id: stored.card_id,
        name: stored.name,
        arcana: stored.arcana,
        reading_mode: stored.reading_mode,
        time_horizon: stored.time_horizon,
        orientation: stored.orientation,
        content_status: stored.content_status,
        approved_for_web: stored.approved_for_web,
        theme: stored.content.theme,
        overview: stored.content.overview,
        work: stored.content.work,
        money: stored.content.money,
        rabbit_message: stored.content.rabbit_message,
        colors: stored.content.colors,
        affirmation: stored.content.affirmation,
        summary_theme: stored.variants.summary_theme,
        overview_theme: stored.variants.overview_theme,
        sort_order: stored.sort_order,
        love_by_status: stored
            .content
            .love_by_status
            .into_iter()
            .collect::<HashMap<_, _>>(),
    }
}

fn meta_of(row: &DailyMetaRow) -> DailyMetadata {
    DailyMetadata {
        schema_version: row.schema_version,
        version: row.version.clone(),
        updated: row.updated.clone(),
        status: row.status.clone(),
        scope: row.scope.clone(),
        auto_fallback_to_general_or_spread: row.auto_fallback_to_general_or_spread,
    }
}

/// Love-status keys in daily order (`daily_sort_order`, then key), as the D1 read returns them.
fn daily_love_keys(state: &MasterState) -> Vec<String> {
    let mut statuses: Vec<_> = state.love_statuses.values().collect();
    statuses.sort_by(|a, b| {
        a.daily_sort_order
            .cmp(&b.daily_sort_order)
            .then_with(|| a.key.cmp(&b.key))
    });
    statuses.into_iter().map(|status| status.key.clone()).collect()
}

fn entry_not_found() -> AppError {
    AppError::not_found("Daily card entry not found.")
}

fn check_love_keys(body: &DailyCardWrite, keys: &[String]) -> Result<(), AppError> {
    match unknown_love_key(body, keys) {
        Some(key) => Err(AppError::invalid_reference(format!(
            "content.love_by_status has an unknown love status key: {key}"
        ))),
        None => Ok(()),
    }
}

fn audit(action: Action, key: &str, changed_fields: Vec<String>) -> Vec<AuditSpec> {
    vec![AuditSpec {
        entity: Entity::DailyCard,
        action,
        key: key.to_string(),
        changed_fields,
    }]
}

pub(super) fn create_in(
    state: &mut MasterState,
    ctx: &WriteCtx,
    body: &DailyCardWrite,
) -> Result<(DailyCardWrite, Vec<AuditSpec>), AppError> {
    if !state.cards.contains_key(&body.card_id) {
        return Err(AppError::invalid_reference("card_id does not exist."));
    }
    if state.daily_cards.contains_key(&body.card_id) {
        return Err(AppError::conflict("A daily entry for this card already exists."));
    }
    let keys = daily_love_keys(state);
    check_love_keys(body, &keys)?;
    state.daily_cards.insert(body.card_id.clone(), to_row(body));
    state.bump_daily(&ctx.today);
    let audits = audit(Action::Create, &body.card_id, changed_fields_on_create(body));
    Ok((daily_card_record(body, &keys), audits))
}

pub(super) fn update_in(
    state: &mut MasterState,
    ctx: &WriteCtx,
    id: &str,
    body: &DailyCardWrite,
) -> Result<(DailyCardWrite, Vec<AuditSpec>), AppError> {
    let stored = state
        .daily_cards
        .get(id)
        .map(to_write)
        .ok_or_else(entry_not_found)?;
    let keys = daily_love_keys(state);
    check_love_keys(body, &keys)?;
    let changed = changed_fields_on_update(&stored, body);
    state.daily_cards.insert(id.to_string(), to_row(body));
    state.bump_daily(&ctx.today);
    Ok((daily_card_record(body, &keys), audit(Action::Update, id, changed)))
}

pub(super) fn delete_in(
    state: &mut MasterState,
    ctx: &WriteCtx,
    id: &str,
) -> Result<((), Vec<AuditSpec>), AppError> {
    if state.daily_cards.remove(id).is_none() {
        return Err(entry_not_found());
    }
    state.bump_daily(&ctx.today);
    Ok(((), audit(Action::Delete, id, Vec::new())))
}

pub(super) fn metadata_in(
    state: &mut MasterState,
    ctx: &WriteCtx,
    body: &DailyMetadataWrite,
) -> Result<(DailyMetadata, Vec<AuditSpec>), AppError> {
    let changed = {
        let row = state
            .daily_meta
            .as_ref()
            .ok_or_else(|| AppError::internal("daily metadata row is missing"))?;
        changed_fields_on_metadata_update(&meta_of(row), body)
    };
    if let Some(row) = state.daily_meta.as_mut() {
        row.schema_version = body.schema_version;
        row.status = body.status.clone();
        row.scope = body.scope.clone();
        row.auto_fallback_to_general_or_spread = body.auto_fallback_to_general_or_spread;
    }
    state.bump_daily(&ctx.today);
    let current = state
        .daily_meta
        .as_ref()
        .map(meta_of)
        .ok_or_else(|| AppError::internal("daily metadata row is missing"))?;
    let audits = vec![AuditSpec {
        entity: Entity::DailyMetadata,
        action: Action::Update,
        key: "1".to_string(),
        changed_fields: changed,
    }];
    Ok((current, audits))
}

// Entry points. The `MasterDataStore` impl in `mod.rs` delegates to these (p1 task 05).

pub fn create_daily_card(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    body: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    store.apply_write(ctx, |state| create_in(state, ctx, &body))
}

pub fn update_daily_card(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    id: &str,
    body: DailyCardWrite,
) -> Result<DailyCardWrite, AppError> {
    store.apply_write(ctx, |state| update_in(state, ctx, id, &body))
}

pub fn delete_daily_card(store: &MemoryMasterData, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
    store.apply_write(ctx, |state| delete_in(state, ctx, id))
}

pub fn update_daily_metadata(
    store: &MemoryMasterData,
    ctx: &WriteCtx,
    body: DailyMetadataWrite,
) -> Result<DailyMetadata, AppError> {
    store.apply_write(ctx, |state| metadata_in(state, ctx, &body))
}
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib adapters::memory_master_data::daily
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make check
grep -n "allow(" admin/src/adapters/memory_master_data/daily.rs
```
Expected: the 10 `write_tests` pass. `fmt --check` prints nothing, clippy and `make check` report no warnings or errors, the grep prints nothing.
