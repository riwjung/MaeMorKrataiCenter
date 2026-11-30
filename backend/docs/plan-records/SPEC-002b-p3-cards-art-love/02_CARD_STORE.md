---
model: sonnet
effort: medium
reason: "Complete code supplied for two adapter files; host unit tests only, real-D1 proof is task 07."
---

# Task 02: Card writes in the D1 and memory adapters

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first, including its Preflight and Cross-Plan Assumptions.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If the error comes from a p1 name that differs from Cross-Plan Assumptions A1 to A8, report that instead of editing p1 files.

**Preconditions:** task 01 is done (`master_data::card_rules`). p1 is merged (write engine, `run_guarded`, `query_rows`, memory adapter).

Lean environment (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Replace the whole content of `admin/src/adapters/d1_master_data/cards.rs` (p1 creates it with stub inherent methods; p3 owns it)
- [ ] Replace the whole content of `admin/src/adapters/memory_master_data/cards.rs` (same)
- [ ] Red, implement, green, standards check

Design (p1's anchored batch from p1 battleground `04_WRITE_ENGINE_error-mapping`; p3 battleground `01-precondition-guards`):
- Every batch is: statements that are no-ops when the precondition fails, the **main statement** (changes exactly one row when the write is valid, zero otherwise; rules a constraint cannot express sit in its `WHERE`), `audit_stmt(ctx, spec, audit_id)` (`WHERE changes() = 1`), then statements anchored on `EXISTS (SELECT 1 FROM audit_events WHERE id = ?N)`. `run_guarded` appends the applied probe and returns `true` or `false`; batch errors arrive already classified (unique key 409, foreign key 400 on `Upsert` and 409 on `Delete`, anything else 503).
- **Create** `[INSERT cards ... WHERE no unknown love-status key, audit, INSERT card_meanings (anchored), INSERT card_details (anchored)]`, `WriteKind::Upsert`. A duplicate id fails the `INSERT` (409). An unknown key, also one whose value is `null`, makes the main statement insert nothing.
- **Update** read `[stored card, art entry / daily entry, love-status keys]`, `CardFacts::check_update`, then `[UPDATE cards ... WHERE id AND (art unchanged OR no art entry) AND no unknown key, audit, DELETE card_meanings (anchored), DELETE card_details (anchored), INSERT card_meanings (anchored), INSERT card_details (anchored)]`. An unchanged PUT still matches one row, so it is audited with `[]`.
- **Delete** `[DELETE card_meanings, DELETE card_details, DELETE cards, audit]`, `WriteKind::Delete`. The two child deletes find nothing when the card is missing (p1 rule 4). A daily or art entry fails the `DELETE cards` on its foreign key (409) and the batch rolls back.
- **Not applied** (`false`): the adapter reads the facts and returns the check's error (404, 409, 400). If no rule explains it (a concurrent change), 503 with nothing persisted.
- Audit fields: create `all_fields(&card, &[])`, update `changed_fields(&stored, &card, &[])` (p1 `write.rs`; absent and `null` map values are equal).
- Integers are bound as `D1Type::Real`; no statement compares a bound integer (`sort_order` is only stored).
- Statements per request (auth 2 and probe included): create 2 + 5 = 7 (+3 read when not applied = 10); update 2 + 3 + 7 = 12 (+3 = 15); delete 2 + 5 = 7 (+3 = 10).

`pub(crate)` helpers `text_param`, `json_param`, `parse_row` and `not_applied` defined here are reused by tasks 03 and 04 (`super::cards::...`).

## 2. Harness
None.

## 3. Tests

### File: `admin/src/adapters/d1_master_data/cards.rs` (step 1 of 2: KEEP p1's file as it is (header, imports and its three stubs) and APPEND this test module at the very end)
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

    fn card() -> CardWrite {
        CardWrite {
            id: "test-card".to_string(),
            name: "Test".to_string(),
            keyword: "kw".to_string(),
            art: None,
            meanings: BTreeMap::from([
                ("single".to_string(), Some("m".to_string())),
                ("crush".to_string(), None),
            ]),
            details: BTreeMap::new(),
            sort_order: 900,
        }
    }

    fn sqls(stmts: &[SqlStmt]) -> Vec<&'static str> {
        stmts.iter().map(|stmt| stmt.sql).collect()
    }

    #[test]
    fn create_batch_is_main_insert_audit_then_anchored_texts() {
        let stmts = card_create_stmts(&ctx(), &card(), "aud-1");
        assert_eq!(
            sqls(&stmts),
            vec![
                CARD_INSERT_SQL,
                AUDIT_AFTER_MAIN_SQL,
                CARD_MEANINGS_INSERT_SQL,
                CARD_DETAILS_INSERT_SQL
            ]
        );
        assert_eq!(
            stmts[0].params,
            vec![
                SqlParam::Text("test-card".to_string()),
                SqlParam::Text("Test".to_string()),
                SqlParam::Text("kw".to_string()),
                SqlParam::Null,
                SqlParam::Int(900),
                SqlParam::Text(r#"{"crush":null,"single":"m"}"#.to_string()),
                SqlParam::Text("{}".to_string()),
            ]
        );
        assert_eq!(
            stmts[2].params,
            vec![
                SqlParam::Text("test-card".to_string()),
                SqlParam::Text(r#"{"crush":null,"single":"m"}"#.to_string()),
                SqlParam::Text("aud-1".to_string()),
            ]
        );
    }

    #[test]
    fn update_batch_replaces_child_rows_after_the_audit() {
        let stmts = card_update_stmts(&ctx(), &card(), vec!["keyword".to_string()], "aud-2");
        assert_eq!(
            sqls(&stmts),
            vec![
                CARD_UPDATE_SQL,
                AUDIT_AFTER_MAIN_SQL,
                CARD_MEANINGS_CLEAR_SQL,
                CARD_DETAILS_CLEAR_SQL,
                CARD_MEANINGS_INSERT_SQL,
                CARD_DETAILS_INSERT_SQL
            ]
        );
        assert_eq!(
            stmts[2].params,
            vec![
                SqlParam::Text("test-card".to_string()),
                SqlParam::Text("aud-2".to_string())
            ]
        );
    }

    #[test]
    fn delete_batch_clears_child_rows_before_the_main_delete() {
        let stmts = card_delete_stmts(&ctx(), "test-card", "aud-3");
        assert_eq!(
            sqls(&stmts),
            vec![
                CARD_DELETE_MEANINGS_SQL,
                CARD_DELETE_DETAILS_SQL,
                CARD_DELETE_SQL,
                AUDIT_AFTER_MAIN_SQL
            ]
        );
    }

    #[test]
    fn anchored_statements_name_the_audit_row() {
        for sql in [
            CARD_MEANINGS_CLEAR_SQL,
            CARD_DETAILS_CLEAR_SQL,
            CARD_MEANINGS_INSERT_SQL,
            CARD_DETAILS_INSERT_SQL,
        ] {
            assert!(
                sql.contains("EXISTS (SELECT 1 FROM audit_events WHERE id = ?"),
                "{sql}"
            );
        }
    }

    #[test]
    fn facts_parse_from_row_json_sets() {
        let stored = r#"{"id":"the-fool","name":"The Fool","keyword":"kw","art":"/cards/v3/the-fool-e11e1ee168a4.webp","meanings":{"single":"m","complicated":null},"details":{},"sort_order":10}"#;
        let facts = card_facts_from_sets(vec![
            vec![stored.to_string()],
            vec![r#"{"art_entry":"/cards/v3/the-fool-e11e1ee168a4.webp","has_daily_entry":1}"#.to_string()],
            vec![r#"{"key":"single"}"#.to_string(), r#"{"key":"crush"}"#.to_string()],
        ])
        .unwrap();
        assert_eq!(
            facts.art_entry.as_deref(),
            Some("/cards/v3/the-fool-e11e1ee168a4.webp")
        );
        assert!(facts.has_daily_entry);
        assert_eq!(facts.love_status_keys.len(), 2);
        let card = facts.stored.unwrap();
        assert_eq!(card.meanings.get("complicated"), Some(&None));
        assert_eq!(card.sort_order, 10);

        let missing = card_facts_from_sets(vec![
            vec![],
            vec![r#"{"art_entry":null,"has_daily_entry":0}"#.to_string()],
            vec![],
        ])
        .unwrap();
        assert!(missing.stored.is_none() && missing.art_entry.is_none());
        assert!(!missing.has_daily_entry);
        assert!(card_facts_from_sets(vec![vec![]]).is_err());
    }

    #[test]
    fn not_applied_prefers_the_rule_and_otherwise_fails_closed() {
        assert_eq!(
            not_applied(Err(AppError::not_found("Card not found."))).code,
            "NOT_FOUND"
        );
        assert_eq!(not_applied(Ok(())).code, "SERVICE_UNAVAILABLE");
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib -- adapters::d1_master_data::cards::
```
Expected: FAIL to compile with `error[E0425]: cannot find function card_create_stmts` (and the other builders, SQL constants and `not_applied`) plus `error[E0433]: failed to resolve: use of undeclared type BTreeMap` (and `SqlParam`) and `error[E0412]: cannot find type SqlStmt`. `WriteCtx`, `CardWrite` and `AppError` resolve through `use super::*` because p1's stubs and imports stay in the file, so the lib itself compiles. No test runs.

## 5. Implementation

### File: `admin/src/adapters/d1_master_data/cards.rs` (step 2 of 2: REPLACE EVERYTHING above the `#[cfg(test)] mod tests` block (p1's header comment, imports and the three stubs) with this block)
```rust
//! Card writes on D1 (plan SPEC-002b-p3), as anchored batches (p1 write engine). The main
//! statement carries the rules a constraint cannot express; child text rows follow the audit
//! row and are anchored on it. Checks come from `master_data::card_rules`, shared with the
//! memory adapter.

use super::error_map::WriteKind;
use super::stmt::{SqlParam, SqlStmt};
use super::D1MasterData;
use crate::error::AppError;
use crate::master_data::card_rules::CardFacts;
use crate::master_data::model::CardWrite;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use std::collections::BTreeMap;

/// The stored card in `CardWrite` shape. Maps hold only stored rows (`NULL` text is `null`).
pub const CARD_STORED_SQL: &str = r#"SELECT json_object('id', c.id, 'name', c.name, 'keyword', c.keyword, 'art', c.art, 'meanings', json((SELECT json_group_object(m.love_status, m.text) FROM card_meanings m WHERE m.card_id = c.id)), 'details', json((SELECT json_group_object(d.love_status, d.text) FROM card_details d WHERE d.card_id = c.id)), 'sort_order', c.sort_order) AS row_json FROM cards c WHERE c.id = ?1"#;
/// Always one row: the art of the card's art entry (or null) and whether a daily entry exists.
pub const CARD_REFS_SQL: &str = r#"SELECT json_object('art_entry', (SELECT a.art FROM card_art a WHERE a.card_id = ?1), 'has_daily_entry', EXISTS (SELECT 1 FROM daily_cards d WHERE d.card_id = ?1)) AS row_json"#;
pub const LOVE_STATUS_KEYS_SQL: &str =
    r#"SELECT json_object('key', "key") AS row_json FROM love_statuses"#;

/// Main statement of a create: inserts nothing when a key of `?6` (meanings) or `?7`
/// (details) is not a love status, also when its value is `null`.
pub const CARD_INSERT_SQL: &str = r#"INSERT INTO cards (id, name, keyword, art, sort_order) SELECT ?1, ?2, ?3, ?4, ?5 WHERE NOT EXISTS (SELECT 1 FROM (SELECT key AS k FROM json_each(?6) UNION ALL SELECT key AS k FROM json_each(?7)) WHERE k NOT IN (SELECT "key" FROM love_statuses))"#;
/// Main statement of an update: matches no row when the card is missing, when `art` changes
/// while the card has an art entry, or when a map key is not a love status.
pub const CARD_UPDATE_SQL: &str = r#"UPDATE cards SET name = ?2, keyword = ?3, art = ?4, sort_order = ?5 WHERE id = ?1 AND (art IS ?4 OR NOT EXISTS (SELECT 1 FROM card_art a WHERE a.card_id = ?1)) AND NOT EXISTS (SELECT 1 FROM (SELECT key AS k FROM json_each(?6) UNION ALL SELECT key AS k FROM json_each(?7)) WHERE k NOT IN (SELECT "key" FROM love_statuses))"#;
/// Anchored on the audit id `?2`.
pub const CARD_MEANINGS_CLEAR_SQL: &str = "DELETE FROM card_meanings WHERE card_id = ?1 AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?2)";
pub const CARD_DETAILS_CLEAR_SQL: &str = "DELETE FROM card_details WHERE card_id = ?1 AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?2)";
/// `?2` is the JSON map (`null` values write no row); anchored on the audit id `?3`.
pub const CARD_MEANINGS_INSERT_SQL: &str = "INSERT INTO card_meanings (card_id, love_status, text) SELECT ?1, j.key, j.value FROM json_each(?2) j WHERE j.value IS NOT NULL AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?3)";
pub const CARD_DETAILS_INSERT_SQL: &str = "INSERT INTO card_details (card_id, love_status, text) SELECT ?1, j.key, j.value FROM json_each(?2) j WHERE j.value IS NOT NULL AND EXISTS (SELECT 1 FROM audit_events WHERE id = ?3)";
/// Before the main delete; they find no row when the card is missing.
pub const CARD_DELETE_MEANINGS_SQL: &str = "DELETE FROM card_meanings WHERE card_id = ?1";
pub const CARD_DELETE_DETAILS_SQL: &str = "DELETE FROM card_details WHERE card_id = ?1";
pub const CARD_DELETE_SQL: &str = "DELETE FROM cards WHERE id = ?1";

pub(crate) fn text_param(value: &str) -> SqlParam {
    SqlParam::Text(value.to_string())
}

pub(crate) fn json_param(map: &BTreeMap<String, Option<String>>) -> SqlParam {
    SqlParam::Text(serde_json::to_string(map).expect("a map of strings always serializes"))
}

pub(crate) fn parse_row<T: DeserializeOwned>(what: &str, row: &str) -> Result<T, AppError> {
    serde_json::from_str(row).map_err(|err| AppError::internal(format!("{what} row: {err}")))
}

/// The error for an anchored batch that wrote nothing: the rule that explains it, otherwise
/// 503 (a concurrent change; nothing was persisted).
pub(crate) fn not_applied(check: Result<(), AppError>) -> AppError {
    match check {
        Err(reason) => reason,
        Ok(()) => AppError::service_unavailable("write not applied and no rule explains it"),
    }
}

fn card_params(card: &CardWrite) -> Vec<SqlParam> {
    vec![
        text_param(&card.id),
        text_param(&card.name),
        text_param(&card.keyword),
        SqlParam::opt_text(card.art.as_deref()),
        SqlParam::Int(card.sort_order),
        json_param(&card.meanings),
        json_param(&card.details),
    ]
}

fn text_inserts(card: &CardWrite, audit_id: &str) -> [SqlStmt; 2] {
    [
        SqlStmt::new(
            CARD_MEANINGS_INSERT_SQL,
            vec![
                text_param(&card.id),
                json_param(&card.meanings),
                text_param(audit_id),
            ],
        ),
        SqlStmt::new(
            CARD_DETAILS_INSERT_SQL,
            vec![
                text_param(&card.id),
                json_param(&card.details),
                text_param(audit_id),
            ],
        ),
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
        entity: Entity::Card,
        action,
        key: key.to_string(),
        changed_fields,
    };
    audit_stmt(ctx, &spec, audit_id)
}

pub fn card_read_stmts(id: &str) -> Vec<SqlStmt> {
    vec![
        SqlStmt::new(CARD_STORED_SQL, vec![text_param(id)]),
        SqlStmt::new(CARD_REFS_SQL, vec![text_param(id)]),
        SqlStmt::new(LOVE_STATUS_KEYS_SQL, vec![]),
    ]
}

#[derive(Deserialize)]
struct CardRefsRow {
    art_entry: Option<String>,
    has_daily_entry: i64,
}

#[derive(Deserialize)]
struct KeyRow {
    key: String,
}

/// Parses the three `row_json` sets of `card_read_stmts`.
pub fn card_facts_from_sets(sets: Vec<Vec<String>>) -> Result<CardFacts, AppError> {
    let [stored, refs, keys]: [Vec<String>; 3] = sets
        .try_into()
        .map_err(|_| AppError::internal("card facts: expected 3 result sets"))?;
    let stored = stored
        .first()
        .map(|row| parse_row::<CardWrite>("card", row))
        .transpose()?;
    let refs_row = refs
        .first()
        .ok_or_else(|| AppError::internal("card facts: refs row missing"))?;
    let refs: CardRefsRow = parse_row("card refs", refs_row)?;
    let love_status_keys = keys
        .iter()
        .map(|row| parse_row::<KeyRow>("love status key", row).map(|parsed| parsed.key))
        .collect::<Result<_, _>>()?;
    Ok(CardFacts {
        stored,
        art_entry: refs.art_entry,
        has_daily_entry: refs.has_daily_entry != 0,
        love_status_keys,
    })
}

pub fn card_create_stmts(ctx: &WriteCtx, card: &CardWrite, audit_id: &str) -> Vec<SqlStmt> {
    let [meanings, details] = text_inserts(card, audit_id);
    vec![
        SqlStmt::new(CARD_INSERT_SQL, card_params(card)),
        audit(ctx, Action::Create, &card.id, all_fields(card, &[]), audit_id),
        meanings,
        details,
    ]
}

pub fn card_update_stmts(
    ctx: &WriteCtx,
    card: &CardWrite,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let anchor = || vec![text_param(&card.id), text_param(audit_id)];
    let [meanings, details] = text_inserts(card, audit_id);
    vec![
        SqlStmt::new(CARD_UPDATE_SQL, card_params(card)),
        audit(ctx, Action::Update, &card.id, changed_fields, audit_id),
        SqlStmt::new(CARD_MEANINGS_CLEAR_SQL, anchor()),
        SqlStmt::new(CARD_DETAILS_CLEAR_SQL, anchor()),
        meanings,
        details,
    ]
}

pub fn card_delete_stmts(ctx: &WriteCtx, id: &str, audit_id: &str) -> Vec<SqlStmt> {
    vec![
        SqlStmt::new(CARD_DELETE_MEANINGS_SQL, vec![text_param(id)]),
        SqlStmt::new(CARD_DELETE_DETAILS_SQL, vec![text_param(id)]),
        SqlStmt::new(CARD_DELETE_SQL, vec![text_param(id)]),
        audit(ctx, Action::Delete, id, Vec::new(), audit_id),
    ]
}

async fn card_facts(db: &D1MasterData, id: &str) -> Result<CardFacts, AppError> {
    card_facts_from_sets(db.query_rows(card_read_stmts(id)).await?)
}

pub async fn create_card(
    db: &D1MasterData,
    ctx: &WriteCtx,
    card: CardWrite,
) -> Result<CardWrite, AppError> {
    let audit_id = new_audit_id();
    let stmts = card_create_stmts(ctx, &card, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Ok(card);
    }
    let facts = card_facts(db, &card.id).await?;
    Err(not_applied(facts.check_create(&card)))
}

pub async fn update_card(
    db: &D1MasterData,
    ctx: &WriteCtx,
    id: &str,
    card: CardWrite,
) -> Result<CardWrite, AppError> {
    let facts = card_facts(db, id).await?;
    facts.check_update(&card)?;
    let stored = facts
        .stored
        .as_ref()
        .ok_or_else(|| AppError::not_found("Card not found."))?;
    let audit_id = new_audit_id();
    let fields = changed_fields(stored, &card, &[]);
    let stmts = card_update_stmts(ctx, &card, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        return Ok(card);
    }
    let facts = card_facts(db, id).await?;
    Err(not_applied(facts.check_update(&card)))
}

pub async fn delete_card(
    db: &D1MasterData,
ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = card_delete_stmts(ctx, id, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        return Ok(());
    }
    let facts = card_facts(db, id).await?;
    Err(not_applied(facts.check_delete()))
}

```

The handler already checked that the path id equals `card.id` (task 06), so `update_card` uses `id` for the reads and `card.id` in the statements; they are equal.

### File: `admin/src/adapters/memory_master_data/cards.rs` (full content; no test module, tasks 05 and 06 cover it through HTTP)
```rust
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
        meanings: row.meanings.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        details: row.details.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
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

pub fn create_card(store: &MemoryMasterData, ctx: &WriteCtx, card: CardWrite) -> Result<CardWrite, AppError> {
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
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib -- adapters::d1_master_data::cards::
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
! grep -n "allow(" admin/src/adapters/d1_master_data/cards.rs admin/src/adapters/memory_master_data/cards.rs
```
Expected: `test result: ok. 6 passed`. fmt `--check` prints nothing (run `cargo fmt --all` twice first). Both clippy runs report no warnings. The grep prints nothing.

If p1's trait impls do not delegate `create_card` / `update_card` / `delete_card` to the free functions of these two files (p1 task 05 creates them as stubs with the same names), report it as a p1 gap; do not add the delegation yourself.
