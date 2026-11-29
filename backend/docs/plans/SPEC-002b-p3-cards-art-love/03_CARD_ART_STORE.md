---
model: sonnet
effort: medium
reason: "Complete code supplied for two adapter files, same pattern as task 02; host unit tests only."
---

# Task 03: Art entry writes in the D1 and memory adapters

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first, including its Preflight and Cross-Plan Assumptions.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix.

**Preconditions:** tasks 01 and 02 are done (`card_rules`, and the `pub(crate)` helpers `text_param`, `parse_row`, `not_applied` in `d1_master_data/cards.rs`).

Lean environment (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Replace the whole content of `admin/src/adapters/d1_master_data/card_art.rs`
- [ ] Replace the whole content of `admin/src/adapters/memory_master_data/card_art.rs`
- [ ] Red, implement, green, standards check

Design (anchored batch, as task 02):
- **Create** `[INSERT card_art ... SELECT ... WHERE EXISTS (card ?1 with art = ?2), audit]`, `WriteKind::Upsert`. A missing card, a card with `art: null` or a different `art` inserts nothing; the facts then give 400 `INVALID_REFERENCE` or 400 `VALIDATION_FAILED`. A duplicate entry fails the `INSERT` (409).
- **Update** read `[stored entry, card art]`, `check_update`, then `[UPDATE card_art ... WHERE card_id = ?1 AND EXISTS (card ?1 with art = ?2), audit]`. A missing entry or a mismatched `art` matches no row (404 or 400 from the facts).
- **Delete** `[DELETE card_art WHERE card_id = ?1, audit]`, `WriteKind::Delete`; missing is 404.
- Integer columns get `REAL` binds; `INSERT ... SELECT` and `UPDATE` store them through the column's `INTEGER` affinity, no comparison uses them.
- Statements per request (auth 2 and probe included): create 2 + 3 = 5 (+2 read when not applied = 7); update 2 + 2 + 3 = 7 (+2 = 9); delete 2 + 3 = 5 (+2 = 7).

## 2. Harness
None.

## 3. Tests

### File: `admin/src/adapters/d1_master_data/card_art.rs` (step 1 of 2: KEEP p1's file as it is (header, imports and its three stubs) and APPEND this test module at the very end)
Do not delete anything: `adapters/d1_master_data/mod.rs` and the memory `mod.rs` call the p1 free functions of these files, and the lib must keep compiling at red so the HTTP scenario tests can run. Append the module after p1's last item.
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::master_data::write::AUDIT_AFTER_MAIN_SQL;

    fn ctx() -> WriteCtx {
        WriteCtx {
            actor_user_id: "u-admin".to_string(),
            request_id: "req-1".to_string(),
            now_secs: 1_795_219_200,
            today: "2026-11-21".to_string(),
        }
    }

    fn entry() -> CardArtWrite {
        CardArtWrite {
            id: "the-fool".to_string(),
            art: "/cards/v3/the-fool-e11e1ee168a4.webp".to_string(),
            width: 637,
            height: 1024,
            rendered_width: 600,
            rendered_height: 965,
            sha256: "a".repeat(64),
            bytes: 51_234,
        }
    }

    #[test]
    fn create_update_delete_batches() {
        let create = card_art_create_stmts(&ctx(), &entry(), "aud-1");
        assert_eq!(create.len(), 2);
        assert_eq!(create[0].sql, CARD_ART_INSERT_SQL);
        assert_eq!(create[1].sql, AUDIT_AFTER_MAIN_SQL);
        assert_eq!(
            create[0].params,
            vec![
                SqlParam::Text("the-fool".to_string()),
                SqlParam::Text("/cards/v3/the-fool-e11e1ee168a4.webp".to_string()),
                SqlParam::Int(637),
                SqlParam::Int(1024),
                SqlParam::Int(600),
                SqlParam::Int(965),
                SqlParam::Int(51_234),
                SqlParam::Text("a".repeat(64)),
            ]
        );

        let update = card_art_update_stmts(&ctx(), &entry(), vec!["width".to_string()], "aud-2");
        assert_eq!(update.len(), 2);
        assert_eq!(update[0].sql, CARD_ART_UPDATE_SQL);
        assert_eq!(update[1].sql, AUDIT_AFTER_MAIN_SQL);

        let delete = card_art_delete_stmts(&ctx(), "the-fool", "aud-3");
        assert_eq!(delete.len(), 2);
        assert_eq!(delete[0].sql, CARD_ART_DELETE_SQL);
        assert_eq!(delete[1].sql, AUDIT_AFTER_MAIN_SQL);
    }

    #[test]
    fn main_statements_require_the_card_art_to_match() {
        for sql in [CARD_ART_INSERT_SQL, CARD_ART_UPDATE_SQL] {
            assert!(
                sql.contains("EXISTS (SELECT 1 FROM cards c WHERE c.id = ?1 AND c.art = ?2)"),
                "{sql}"
            );
        }
    }

    #[test]
    fn facts_parse_from_row_json_sets() {
        let stored = r#"{"id":"the-fool","art":"/cards/v3/the-fool-e11e1ee168a4.webp","width":637,"height":1024,"renderedWidth":600,"renderedHeight":965,"sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","bytes":51234}"#;
        let facts = card_art_facts_from_sets(vec![
            vec![stored.to_string()],
            vec![r#"{"art":"/cards/v3/the-fool-e11e1ee168a4.webp"}"#.to_string()],
        ])
        .unwrap();
        assert_eq!(facts.stored, Some(entry()));
        assert_eq!(
            facts.card_art,
            Some(Some("/cards/v3/the-fool-e11e1ee168a4.webp".to_string()))
        );
        let card_without_art =
            card_art_facts_from_sets(vec![vec![], vec![r#"{"art":null}"#.to_string()]]).unwrap();
        assert_eq!(card_without_art.card_art, Some(None));
        let no_card = card_art_facts_from_sets(vec![vec![], vec![]]).unwrap();
        assert_eq!(no_card.card_art, None);
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib -- adapters::d1_master_data::card_art::
```
Expected: FAIL to compile with `error[E0425]: cannot find function card_art_create_stmts` (and the other builders and constants) and `error[E0433]: failed to resolve: use of undeclared type SqlParam`. `CardArtWrite` and `WriteCtx` resolve through `use super::*` because p1's stubs and imports stay in the file, so the lib itself compiles. No test runs.

## 5. Implementation

### File: `admin/src/adapters/d1_master_data/card_art.rs` (step 2 of 2: REPLACE EVERYTHING above the `#[cfg(test)] mod tests` block (p1's header comment, imports and the three stubs) with this block)
```rust
//! Art entry writes on D1 (plan SPEC-002b-p3), as anchored batches. The main statement only
//! writes when the entry's `art` equals its card's `art`, so a concurrent card update cannot
//! leave them different.

use super::cards::{not_applied, parse_row, text_param};
use super::error_map::WriteKind;
use super::stmt::{SqlParam, SqlStmt};
use super::D1MasterData;
use crate::error::AppError;
use crate::master_data::card_rules::CardArtFacts;
use crate::master_data::model::CardArtWrite;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};
use serde::Deserialize;

/// The stored entry in `CardArtWrite` shape (JSON names `renderedWidth`, `renderedHeight`).
pub const CARD_ART_STORED_SQL: &str = r#"SELECT json_object('id', a.card_id, 'art', a.art, 'width', a.width, 'height', a.height, 'renderedWidth', a.rendered_width, 'renderedHeight', a.rendered_height, 'sha256', a.sha256, 'bytes', a.bytes) AS row_json FROM card_art a WHERE a.card_id = ?1"#;
/// No row when the card does not exist; `{"art":null}` when the card has no art.
pub const CARD_ART_CARD_SQL: &str =
    r#"SELECT json_object('art', c.art) AS row_json FROM cards c WHERE c.id = ?1"#;

/// Main statement of a create: inserts nothing unless card `?1` exists with art `?2`.
pub const CARD_ART_INSERT_SQL: &str = "INSERT INTO card_art (card_id, art, width, height, rendered_width, rendered_height, bytes, sha256) SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8 WHERE EXISTS (SELECT 1 FROM cards c WHERE c.id = ?1 AND c.art = ?2)";
/// Main statement of an update: matches no row when the entry is missing or the art differs.
pub const CARD_ART_UPDATE_SQL: &str = "UPDATE card_art SET art = ?2, width = ?3, height = ?4, rendered_width = ?5, rendered_height = ?6, bytes = ?7, sha256 = ?8 WHERE card_id = ?1 AND EXISTS (SELECT 1 FROM cards c WHERE c.id = ?1 AND c.art = ?2)";
pub const CARD_ART_DELETE_SQL: &str = "DELETE FROM card_art WHERE card_id = ?1";

fn entry_params(entry: &CardArtWrite) -> Vec<SqlParam> {
    vec![
        text_param(&entry.id),
        text_param(&entry.art),
        SqlParam::Int(entry.width),
        SqlParam::Int(entry.height),
        SqlParam::Int(entry.rendered_width),
        SqlParam::Int(entry.rendered_height),
        SqlParam::Int(entry.bytes),
        text_param(&entry.sha256),
    ]
}

fn audit(
    ctx: &WriteCtx,
    action: Action,
    key: &str,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> SqlStmt {
    let spec = AuditSpec {
        entity: Entity::CardArt,
        action,
        key: key.to_string(),
        changed_fields,
    };
    audit_stmt(ctx, &spec, audit_id)
}

pub fn card_art_read_stmts(id: &str) -> Vec<SqlStmt> {
    vec![
        SqlStmt::new(CARD_ART_STORED_SQL, vec![text_param(id)]),
        SqlStmt::new(CARD_ART_CARD_SQL, vec![text_param(id)]),
    ]
}

#[derive(Deserialize)]
struct CardArtOwnerRow {
    art: Option<String>,
}

pub fn card_art_facts_from_sets(sets: Vec<Vec<String>>) -> Result<CardArtFacts, AppError> {
    let [stored, card]: [Vec<String>; 2] = sets
        .try_into()
        .map_err(|_| AppError::internal("card art facts: expected 2 result sets"))?;
    let stored = stored
        .first()
        .map(|row| parse_row::<CardArtWrite>("card art", row))
        .transpose()?;
    let card_art = card
        .first()
        .map(|row| parse_row::<CardArtOwnerRow>("card art owner", row).map(|owner| owner.art))
        .transpose()?;
    Ok(CardArtFacts { stored, card_art })
}

pub fn card_art_create_stmts(ctx: &WriteCtx, entry: &CardArtWrite, audit_id: &str) -> Vec<SqlStmt> {
    vec![
        SqlStmt::new(CARD_ART_INSERT_SQL, entry_params(entry)),
        audit(ctx, Action::Create, &entry.id, all_fields(entry, &[]), audit_id),
    ]
}

pub fn card_art_update_stmts(
    ctx: &WriteCtx,
    entry: &CardArtWrite,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    vec![
        SqlStmt::new(CARD_ART_UPDATE_SQL, entry_params(entry)),
        audit(ctx, Action::Update, &entry.id, changed_fields, audit_id),
    ]
}

pub fn card_art_delete_stmts(ctx: &WriteCtx, id: &str, audit_id: &str) -> Vec<SqlStmt> {
    vec![
        SqlStmt::new(CARD_ART_DELETE_SQL, vec![text_param(id)]),
        audit(ctx, Action::Delete, id, Vec::new(), audit_id),
    ]
}

async fn card_art_facts(db: &D1MasterData, id: &str) -> Result<CardArtFacts, AppError> {
    card_art_facts_from_sets(db.query_rows(card_art_read_stmts(id)).await?)
}

pub async fn create_card_art(
    db: &D1MasterData,
    ctx: &WriteCtx,
    entry: CardArtWrite,
) -> Result<CardArtWrite, AppError> {
    let audit_id = new_audit_id();
    let stmts = card_art_create_stmts(ctx, &entry, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Ok(entry);
    }
    let facts = card_art_facts(db, &entry.id).await?;
    Err(not_applied(facts.check_create(&entry)))
}

pub async fn update_card_art(
    db: &D1MasterData,
    ctx: &WriteCtx,
    id: &str,
    entry: CardArtWrite,
) -> Result<CardArtWrite, AppError> {
    let facts = card_art_facts(db, id).await?;
    facts.check_update(&entry)?;
    let stored = facts
        .stored
        .as_ref()
        .ok_or_else(|| AppError::not_found("Art entry not found."))?;
    let audit_id = new_audit_id();
    let fields = changed_fields(stored, &entry, &[]);
    let stmts = card_art_update_stmts(ctx, &entry, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Ok(entry);
    }
    let facts = card_art_facts(db, id).await?;
    Err(not_applied(facts.check_update(&entry)))
}

pub async fn delete_card_art(
    db: &D1MasterData,
ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = card_art_delete_stmts(ctx, id, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        return Ok(());
    }
    let facts = card_art_facts(db, id).await?;
    Err(not_applied(facts.check_delete()))
}

```

### File: `admin/src/adapters/memory_master_data/card_art.rs` (full content)
```rust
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
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib -- adapters::d1_master_data::card_art::
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
! grep -n "allow(" admin/src/adapters/d1_master_data/card_art.rs admin/src/adapters/memory_master_data/card_art.rs
```
Expected: `test result: ok. 3 passed`. fmt `--check` prints nothing. Both clippy runs report no warnings. The grep prints nothing.
