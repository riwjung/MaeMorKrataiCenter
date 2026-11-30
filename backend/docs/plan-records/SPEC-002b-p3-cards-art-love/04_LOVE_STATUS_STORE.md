---
model: sonnet
effort: medium
reason: "Complete code supplied for two adapter files, same pattern as tasks 02 and 03; host unit tests only."
---

# Task 04: Love-status writes in the D1 and memory adapters

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first, including its Preflight and Cross-Plan Assumptions.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix.

**Preconditions:** tasks 01 and 02 are done. p1's `daily_bump_stmt(today, audit_id)` (`d1_master_data/daily.rs`) and `bump_version` (`master_data/daily_version.rs`) exist.

Lean environment (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Replace the whole content of `admin/src/adapters/d1_master_data/love_statuses.rs`
- [ ] Replace the whole content of `admin/src/adapters/memory_master_data/love_statuses.rs`
- [ ] Red, implement, green, standards check

Design (anchored batch; owner decision on estimate note 9):
- **Create** `[INSERT love_statuses, audit, daily bump (anchored)]`, `Upsert`. No child rows: an absent row reads as `null` in every card and daily map. A duplicate key fails the `INSERT` (409).
- **Update** read `[stored status, stored text count]`, `check_update`, then `[UPDATE love_statuses WHERE key, audit, daily bump]`. Missing key matches no row (404).
- **Delete** `[DELETE NULL rows from card_meanings, card_details, daily_love_texts, DELETE love_statuses, audit, daily bump]`, `WriteKind::Delete`. The `NULL`-row deletes run before the main statement and find nothing when the status is missing (p1 rule 4). A remaining non-`NULL` row fails the status `DELETE` on its foreign key: p1 maps it to 409 and the batch, `NULL`-row deletes included, rolls back. Without text, the seed's explicit `NULL` rows (22 daily `complicated` texts) no longer block the delete.
- The bump is p1's `daily_bump_stmt(&ctx.today, &audit_id)`, anchored on the audit row, always the last statement.
- Statements per request (auth 2 and probe included): create 2 + 4 = 6 (+2 read when not applied = 8); update 2 + 2 + 4 = 8 (+2 = 10); delete 2 + 7 = 9 (+2 = 11).

## 2. Harness
None.

## 3. Tests

### File: `admin/src/adapters/d1_master_data/love_statuses.rs` (step 1 of 2: KEEP p1's file as it is (header, imports and its three stubs) and APPEND this test module at the very end)
Do not delete anything: `adapters/d1_master_data/mod.rs` and the memory `mod.rs` call the p1 free functions of these files, and the lib must keep compiling at red so the HTTP scenario tests can run. Append the module after p1's last item.
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::d1_master_data::daily::DAILY_BUMP_SQL;
    use crate::master_data::write::AUDIT_AFTER_MAIN_SQL;

    fn ctx() -> WriteCtx {
        WriteCtx {
            actor_user_id: "u-admin".to_string(),
            request_id: "req-1".to_string(),
            now_secs: 1_795_219_200,
            today: "2026-11-21".to_string(),
        }
    }

    fn status() -> LoveStatusWrite {
        LoveStatusWrite {
            key: "widowed".to_string(),
            daily_label: "Daily".to_string(),
            reading_label: "Reading".to_string(),
            daily_sort_order: 70,
            reading_sort_order: 70,
        }
    }

    fn sqls(stmts: &[SqlStmt]) -> Vec<&'static str> {
        stmts.iter().map(|stmt| stmt.sql).collect()
    }

    #[test]
    fn every_batch_ends_with_audit_then_anchored_bump() {
        let create = love_status_create_stmts(&ctx(), &status(), "aud-1");
        assert_eq!(
            sqls(&create),
            vec![LOVE_STATUS_INSERT_SQL, AUDIT_AFTER_MAIN_SQL, DAILY_BUMP_SQL]
        );
        assert_eq!(
            create[2].params,
            vec![
                SqlParam::Text("2026-11-21".to_string()),
                SqlParam::Text("aud-1".to_string())
            ]
        );
        let update = love_status_update_stmts(&ctx(), &status(), Vec::new(), "aud-2");
        assert_eq!(
            sqls(&update),
            vec![LOVE_STATUS_UPDATE_SQL, AUDIT_AFTER_MAIN_SQL, DAILY_BUMP_SQL]
        );
        let delete = love_status_delete_stmts(&ctx(), "widowed", "aud-3");
        assert_eq!(
            sqls(&delete),
            vec![
                LOVE_STATUS_NULL_MEANINGS_DELETE_SQL,
                LOVE_STATUS_NULL_DETAILS_DELETE_SQL,
                LOVE_STATUS_NULL_DAILY_DELETE_SQL,
                LOVE_STATUS_DELETE_SQL,
                AUDIT_AFTER_MAIN_SQL,
                DAILY_BUMP_SQL
            ]
        );
    }

    #[test]
    fn null_row_deletes_touch_only_null_text() {
        for sql in [
            LOVE_STATUS_NULL_MEANINGS_DELETE_SQL,
            LOVE_STATUS_NULL_DETAILS_DELETE_SQL,
            LOVE_STATUS_NULL_DAILY_DELETE_SQL,
        ] {
            assert!(sql.ends_with("WHERE love_status = ?1 AND text IS NULL"), "{sql}");
        }
    }

    #[test]
    fn facts_parse_from_row_json_sets() {
        let stored = r#"{"key":"single","daily_label":"a","reading_label":"b","daily_sort_order":10,"reading_sort_order":10}"#;
        let facts = love_status_facts_from_sets(vec![
            vec![stored.to_string()],
            vec![r#"{"stored_texts":156}"#.to_string()],
        ])
        .unwrap();
        assert_eq!(facts.stored.map(|status| status.key), Some("single".to_string()));
        assert_eq!(facts.stored_texts, 156);
        let missing =
            love_status_facts_from_sets(vec![vec![], vec![r#"{"stored_texts":0}"#.to_string()]])
                .unwrap();
        assert!(missing.stored.is_none());
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib -- adapters::d1_master_data::love_statuses::
```
Expected: FAIL to compile with `error[E0425]: cannot find function love_status_create_stmts` (and the other builders and constants) and `error[E0433]: failed to resolve: use of undeclared type SqlParam` and `error[E0412]: cannot find type SqlStmt`. `WriteCtx` and `LoveStatusWrite` resolve through `use super::*` because p1's stubs and imports stay in the file, so the lib itself compiles. No test runs.

## 5. Implementation

### File: `admin/src/adapters/d1_master_data/love_statuses.rs` (step 2 of 2: REPLACE EVERYTHING above the `#[cfg(test)] mod tests` block (p1's header comment, imports and the three stubs) with this block)
```rust
//! Love-status writes on D1 (plan SPEC-002b-p3), as anchored batches that end with the audit
//! row and the daily `updated` / `version` bump. A delete removes the status's `NULL` text
//! rows first; a stored non-`NULL` text makes the status `DELETE` fail on its foreign key,
//! which rolls the batch back (409).

use super::cards::{not_applied, parse_row, text_param};
use super::daily::daily_bump_stmt;
use super::error_map::WriteKind;
use super::stmt::{SqlParam, SqlStmt};
use super::D1MasterData;
use crate::error::AppError;
use crate::master_data::card_rules::LoveStatusFacts;
use crate::master_data::model::LoveStatusWrite;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};
use serde::Deserialize;

pub const LOVE_STATUS_STORED_SQL: &str = r#"SELECT json_object('key', l."key", 'daily_label', l.daily_label, 'reading_label', l.reading_label, 'daily_sort_order', l.daily_sort_order, 'reading_sort_order', l.reading_sort_order) AS row_json FROM love_statuses l WHERE l."key" = ?1"#;
/// Always one row: the number of non-`NULL` texts that use love status `?1`.
pub const LOVE_STATUS_TEXTS_SQL: &str = r#"SELECT json_object('stored_texts', (SELECT count(*) FROM card_meanings WHERE love_status = ?1 AND text IS NOT NULL) + (SELECT count(*) FROM card_details WHERE love_status = ?1 AND text IS NOT NULL) + (SELECT count(*) FROM daily_love_texts WHERE love_status = ?1 AND text IS NOT NULL)) AS row_json"#;

pub const LOVE_STATUS_INSERT_SQL: &str = r#"INSERT INTO love_statuses ("key", daily_label, reading_label, daily_sort_order, reading_sort_order) VALUES (?1, ?2, ?3, ?4, ?5)"#;
pub const LOVE_STATUS_UPDATE_SQL: &str = r#"UPDATE love_statuses SET daily_label = ?2, reading_label = ?3, daily_sort_order = ?4, reading_sort_order = ?5 WHERE "key" = ?1"#;
/// Before the main delete; they find no row when the status is missing.
pub const LOVE_STATUS_NULL_MEANINGS_DELETE_SQL: &str =
    "DELETE FROM card_meanings WHERE love_status = ?1 AND text IS NULL";
pub const LOVE_STATUS_NULL_DETAILS_DELETE_SQL: &str =
    "DELETE FROM card_details WHERE love_status = ?1 AND text IS NULL";
pub const LOVE_STATUS_NULL_DAILY_DELETE_SQL: &str =
    "DELETE FROM daily_love_texts WHERE love_status = ?1 AND text IS NULL";
pub const LOVE_STATUS_DELETE_SQL: &str = r#"DELETE FROM love_statuses WHERE "key" = ?1"#;

fn status_params(status: &LoveStatusWrite) -> Vec<SqlParam> {
    vec![
        text_param(&status.key),
        text_param(&status.daily_label),
        text_param(&status.reading_label),
        SqlParam::Int(status.daily_sort_order),
        SqlParam::Int(status.reading_sort_order),
    ]
}

/// The audit row and the anchored daily bump that close every love-status batch.
fn audit_and_bump(
    ctx: &WriteCtx,
    action: Action,
    key: &str,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> [SqlStmt; 2] {
    let spec = AuditSpec {
        entity: Entity::LoveStatus,
        action,
        key: key.to_string(),
        changed_fields,
    };
    [
        audit_stmt(ctx, &spec, audit_id),
        daily_bump_stmt(&ctx.today, audit_id),
    ]
}

pub fn love_status_read_stmts(key: &str) -> Vec<SqlStmt> {
    vec![
        SqlStmt::new(LOVE_STATUS_STORED_SQL, vec![text_param(key)]),
        SqlStmt::new(LOVE_STATUS_TEXTS_SQL, vec![text_param(key)]),
    ]
}

#[derive(Deserialize)]
struct TextsRow {
    stored_texts: i64,
}

pub fn love_status_facts_from_sets(sets: Vec<Vec<String>>) -> Result<LoveStatusFacts, AppError> {
    let [stored, texts]: [Vec<String>; 2] = sets
        .try_into()
        .map_err(|_| AppError::internal("love status facts: expected 2 result sets"))?;
    let stored = stored
        .first()
        .map(|row| parse_row::<LoveStatusWrite>("love status", row))
        .transpose()?;
    let texts_row = texts
        .first()
        .ok_or_else(|| AppError::internal("love status facts: texts row missing"))?;
    let texts: TextsRow = parse_row("love status texts", texts_row)?;
    Ok(LoveStatusFacts {
        stored,
        stored_texts: texts.stored_texts,
    })
}

pub fn love_status_create_stmts(
    ctx: &WriteCtx,
    status: &LoveStatusWrite,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let fields = all_fields(status, &[]);
    let [audit, bump] = audit_and_bump(ctx, Action::Create, &status.key, fields, audit_id);
    vec![
        SqlStmt::new(LOVE_STATUS_INSERT_SQL, status_params(status)),
        audit,
        bump,
    ]
}

pub fn love_status_update_stmts(
    ctx: &WriteCtx,
    status: &LoveStatusWrite,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let [audit, bump] =
        audit_and_bump(ctx, Action::Update, &status.key, changed_fields, audit_id);
    vec![
        SqlStmt::new(LOVE_STATUS_UPDATE_SQL, status_params(status)),
        audit,
        bump,
    ]
}

pub fn love_status_delete_stmts(ctx: &WriteCtx, key: &str, audit_id: &str) -> Vec<SqlStmt> {
    let [audit, bump] = audit_and_bump(ctx, Action::Delete, key, Vec::new(), audit_id);
    vec![
        SqlStmt::new(LOVE_STATUS_NULL_MEANINGS_DELETE_SQL, vec![text_param(key)]),
        SqlStmt::new(LOVE_STATUS_NULL_DETAILS_DELETE_SQL, vec![text_param(key)]),
        SqlStmt::new(LOVE_STATUS_NULL_DAILY_DELETE_SQL, vec![text_param(key)]),
        SqlStmt::new(LOVE_STATUS_DELETE_SQL, vec![text_param(key)]),
        audit,
        bump,
    ]
}

async fn love_status_facts(db: &D1MasterData, key: &str) -> Result<LoveStatusFacts, AppError> {
    love_status_facts_from_sets(db.query_rows(love_status_read_stmts(key)).await?)
}

pub async fn create_love_status(
    db: &D1MasterData,
    ctx: &WriteCtx,
    status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    let audit_id = new_audit_id();
    let stmts = love_status_create_stmts(ctx, &status, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Ok(status);
    }
    let facts = love_status_facts(db, &status.key).await?;
    Err(not_applied(facts.check_create()))
}

pub async fn update_love_status(
    db: &D1MasterData,
    ctx: &WriteCtx,
    key: &str,
    status: LoveStatusWrite,
) -> Result<LoveStatusWrite, AppError> {
    let facts = love_status_facts(db, key).await?;
    facts.check_update()?;
    let stored = facts
        .stored
        .as_ref()
        .ok_or_else(|| AppError::not_found("Love status not found."))?;
    let audit_id = new_audit_id();
    let fields = changed_fields(stored, &status, &[]);
    let stmts = love_status_update_stmts(ctx, &status, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Ok(status);
    }
    let facts = love_status_facts(db, key).await?;
    Err(not_applied(facts.check_update()))
}

pub async fn delete_love_status(
    db: &D1MasterData,
ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = love_status_delete_stmts(ctx, key, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        return Ok(());
    }
    let facts = love_status_facts(db, key).await?;
    Err(not_applied(facts.check_delete()))
}

```

### File: `admin/src/adapters/memory_master_data/love_statuses.rs` (full content)
```rust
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
        state.love_statuses.insert(status.key.clone(), to_row(&status));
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

pub fn delete_love_status(store: &MemoryMasterData, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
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
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib -- adapters::d1_master_data::love_statuses::
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
! grep -n "allow(" admin/src/adapters/d1_master_data/love_statuses.rs admin/src/adapters/memory_master_data/love_statuses.rs
```
Expected: `test result: ok. 3 passed`. fmt `--check` prints nothing. Both clippy runs report no warnings. The grep prints nothing.
