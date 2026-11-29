---
model: sonnet
effort: medium
reason: "Complete code supplied; the simplest entity (no references), same pattern as tasks 02 and 03."
---

# Task 05: Positions (POST, PUT, DELETE)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```
Precondition: tasks 02 to 04 are done.

## 1. Action Items
- [ ] Add `mod positions;` to `admin/tests/spec_002b/taxonomy.rs` and `admin/tests/d1_write/taxonomy.rs`; create both `taxonomy/positions.rs` test files
- [ ] Replace `admin/src/adapters/d1_master_data/positions.rs`, `admin/src/adapters/memory_master_data/positions.rs`, `admin/src/master_data/routes/positions.rs`
- [ ] Red, implement, green, standards check

Statement budget: create 2, update 1 read batch (at most 6) plus 2, delete 2. Largest total 10 with auth. Positions have no foreign keys, so a delete is never `409`.

## 2. Harness

### File: `admin/tests/spec_002b/taxonomy.rs` (exact diff)
```diff
 mod situations;
 mod suggestions;
+mod positions;
```

### File: `admin/tests/d1_write/taxonomy.rs` (exact diff)
```diff
 mod situations;
 mod suggestions;
+mod positions;
```

## 3. Tests

### File: `admin/tests/spec_002b/taxonomy/positions.rs` (new)
```rust
use super::{call, find, harness, master_audits, reading_config};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn position(key: &str) -> Value {
    json!({"key": key, "label": "Before", "sort_order": 5})
}

#[test]
fn create_returns_201_and_audits_every_field() {
    common::block_on(async {
        let h = harness().await;
        let (status, headers, saved) = call(
            &h,
            Method::POST,
            "/v1/admin/positions",
            Some(position("zz_pos")),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        common::assert_no_store(&headers);
        assert_eq!(saved, position("zz_pos"));
        let audits = master_audits(&h);
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].event_type, "master_data.position.create");
        assert_eq!(audits[0].target_id.as_deref(), Some("zz_pos"));
        assert_eq!(
            audits[0].metadata_json,
            r#"{"entity":"position","key":"zz_pos","action":"create","changed_fields":["key","label","sort_order"]}"#
        );
        let config = reading_config(&h).await;
        assert!(find(&config["positions"], "key", "zz_pos").is_some());
    });
}

#[test]
fn create_with_an_existing_key_is_409() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/positions", Some(position("zz_pos"))).await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();
        let (status, _, body) = call(
            &h,
            Method::POST,
            "/v1/admin/positions",
            Some(position("zz_pos")),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["code"], "CONFLICT");
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn invalid_payloads_are_400_and_change_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let cases = vec![
            json!({"key": "zz_pos", "label": "", "sort_order": 1}),
            json!({"key": "zz_pos", "label": "a\u{0007}b", "sort_order": 1}),
            json!({"key": "zz_pos", "label": "ok", "sort_order": 10001}),
            json!({"key": "zz_pos", "label": "ok", "sort_order": 1, "extra": true}),
            json!({"key": "Zz Pos", "label": "ok", "sort_order": 1}),
            json!({"label": "ok", "sort_order": 1}),
        ];
        for case in cases {
            let (status, _, body) =
                call(&h, Method::POST, "/v1/admin/positions", Some(case.clone())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "payload: {case}");
            assert_eq!(body["code"], "VALIDATION_FAILED", "payload: {case}");
        }
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn put_updates_the_record_and_audits_only_changed_fields() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/positions", Some(position("zz_pos"))).await;
        let mut changed = position("zz_pos");
        changed["label"] = json!("After");
        let (status, _, saved) = call(
            &h,
            Method::PUT,
            "/v1/admin/positions/zz_pos",
            Some(changed.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved, changed);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            r#"{"entity":"position","key":"zz_pos","action":"update","changed_fields":["label"]}"#
        );
    });
}

#[test]
fn scenario_26_put_back_of_a_read_position_is_unchanged_and_audited_with_no_fields() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/positions", Some(position("zz_pos"))).await;
        let config = reading_config(&h).await;
        let record = find(&config["positions"], "key", "zz_pos").unwrap().clone();
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/positions/zz_pos",
            Some(record.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, record);
        assert_eq!(reading_config(&h).await, config);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            r#"{"entity":"position","key":"zz_pos","action":"update","changed_fields":[]}"#
        );
    });
}

#[test]
fn put_with_a_body_key_that_differs_from_the_path_is_400() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/positions", Some(position("zz_pos"))).await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/positions/zz_pos",
            Some(position("zz_other")),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
    });
}

#[test]
fn put_to_an_unknown_key_is_404() {
    common::block_on(async {
        let h = harness().await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/positions/zz_nope",
            Some(position("zz_nope")),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn delete_returns_204_audits_and_removes_the_record() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/positions", Some(position("zz_pos"))).await;
        let (status, headers, _) =
            call(&h, Method::DELETE, "/v1/admin/positions/zz_pos", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        common::assert_no_store(&headers);
        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.position.delete");
        assert_eq!(
            last.metadata_json,
            r#"{"entity":"position","key":"zz_pos","action":"delete","changed_fields":[]}"#
        );
        let config = reading_config(&h).await;
        assert!(find(&config["positions"], "key", "zz_pos").is_none());
    });
}

#[test]
fn delete_of_an_unknown_key_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let (status, _, body) =
            call(&h, Method::DELETE, "/v1/admin/positions/zz_nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}
```

### File: `admin/tests/d1_write/taxonomy/positions.rs` (new)
```rust
use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::positions::{
    create_position_stmts, delete_position_stmts, update_position_stmts,
};
use backend_admin::master_data::model::PositionWrite;

fn position(key: &str) -> PositionWrite {
    PositionWrite {
        key: key.to_string(),
        label: "Before".to_string(),
        sort_order: 5,
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_writes_the_row_and_one_audit_row() {
    let db = seeded_db("tax_pos_create");
    run_stmts(&db, &create_position_stmts(&ctx(), &position("earlier"), "audit-1")).expect("create applies");
    let rows = db.query(r#"SELECT label, sort_order FROM positions WHERE "key" = 'earlier'"#);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["label"], "Before");
    assert_eq!(rows[0]["sort_order"], 5);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.position.create");
    assert_eq!(audit[0]["target_id"], "earlier");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"position","key":"earlier","action":"create","changed_fields":["key","label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_an_existing_key_is_rejected_and_rolls_back() {
    let db = seeded_db("tax_pos_duplicate");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(&db, &create_position_stmts(&ctx(), &position("past"), "audit-1"))
        .expect_err("duplicate key must fail");
    assert!(err.contains("UNIQUE constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_changes_the_row_and_audits_the_changed_fields() {
    let db = seeded_db("tax_pos_update");
    run_stmts(
        &db,
        &update_position_stmts(&ctx(), &position("past"), vec!["label".to_string(), "sort_order".to_string()], "audit-1"),
    )
    .expect("update applies");
    let rows = db.query(r#"SELECT label, sort_order FROM positions WHERE "key" = 'past'"#);
    assert_eq!(rows[0]["label"], "Before");
    assert_eq!(rows[0]["sort_order"], 5);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"position","key":"past","action":"update","changed_fields":["label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_of_a_missing_key_writes_nothing() {
    let db = seeded_db("tax_pos_update_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &update_position_stmts(&ctx(), &position("nope"), vec!["label".to_string()], "audit-1"))
        .expect("an update that matches no row is not an SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_removes_the_row_and_writes_one_audit_row() {
    let db = seeded_db("tax_pos_delete");
    run_stmts(&db, &delete_position_stmts(&ctx(), "past", "audit-1")).expect("delete applies");
    assert!(db
        .query(r#"SELECT 1 AS n FROM positions WHERE "key" = 'past'"#)
        .is_empty());
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.position.delete");
    assert_eq!(audit[0]["target_id"], "past");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_of_a_missing_key_writes_no_audit_row() {
    let db = seeded_db("tax_pos_delete_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &delete_position_stmts(&ctx(), "nope", "audit-1")).expect("no SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_failing_audit_insert_rolls_back_the_update() {
    let db = seeded_db("tax_pos_update_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    assert!(run_stmts(&db, &update_position_stmts(&ctx(), &position("past"), vec!["label".to_string()], "audit-1")).is_err());
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
}
```

### File: `admin/src/adapters/d1_master_data/positions.rs` (step 1 of 2: KEEP p1's file as it is (header, imports and its three stubs) and APPEND this test module at the very end)
Do not delete anything: `adapters/d1_master_data/mod.rs` and the memory `mod.rs` call the p1 free functions of these files, and the lib must keep compiling at red so the HTTP scenario tests can run. Append the module after p1's last item.
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::master_data::write::AUDIT_AFTER_MAIN_SQL;

    fn ctx() -> WriteCtx {
        WriteCtx {
            actor_user_id: "u-admin".to_string(),
            request_id: "req-test".to_string(),
            now_secs: 1_700_000_000,
            today: "2023-11-14".to_string(),
        }
    }

    fn position() -> PositionWrite {
        PositionWrite {
            key: "past".to_string(),
            label: "Past".to_string(),
            sort_order: 10,
        }
    }

    #[test]
    fn create_position_stmts_have_the_insert_then_the_anchored_audit_row() {
        let stmts = create_position_stmts(&ctx(), &position(), "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("INSERT INTO positions"));
        assert_eq!(stmts[0].params.len(), 3);
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"position","key":"past","action":"create","changed_fields":["key","label","sort_order"]}"#
        ));
    }

    #[test]
    fn update_position_stmts_have_the_update_then_the_anchored_audit_row() {
        let stmts = update_position_stmts(&ctx(), &position(), vec!["label".to_string()], "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("UPDATE positions SET"));
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"position","key":"past","action":"update","changed_fields":["label"]}"#
        ));
    }

    #[test]
    fn delete_position_stmts_run_the_delete_then_the_anchored_audit_row() {
        let stmts = delete_position_stmts(&ctx(), "x", "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("DELETE FROM positions"));
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib positions
cargo test -p backend-admin --test d1_write taxonomy::positions --no-run
cargo test -p backend-admin --test spec_002b taxonomy::positions
```
Expected: the first FAILS to compile with `error[E0425]: cannot find function create_position_stmts in this scope` (also `update_position_stmts`, `delete_position_stmts`) and `error[E0433]: failed to resolve: use of undeclared type SqlParam` (the tests use it, the production block imports it). The lib itself compiles (p1's stubs stay), so the third command can run. The second FAILS to compile with `error[E0432]: unresolved import backend_admin::adapters::d1_master_data::positions::create_position_stmts`. The third runs and reports **7 failed, 2 passed**: `put_to_an_unknown_key_is_404` and `delete_of_an_unknown_key_is_404_and_writes_nothing` pass by accident because the unrouted paths answer 404 `NOT_FOUND`.

## 5. Implementation

### File: `admin/src/adapters/d1_master_data/positions.rs` (step 2 of 2: REPLACE EVERYTHING above the `#[cfg(test)] mod tests` block (p1's header comment, imports and the three stubs) with this block)
```rust
//! D1 statements and store functions for 3-card positions (SPEC-002b p2).
//!
//! Every write is one of p1's anchored batches: the main statement first (one row changed when
//! valid), then `audit_stmt` (`WHERE changes() = 1`), run with `run_guarded`. `Ok(false)` means the
//! record does not exist (404); a duplicate key or a missing category fails the batch and p1's error
//! map answers 409 or 400.

use super::error_map::WriteKind;
use super::read;
use super::stmt::{SqlParam, SqlStmt};
use super::D1MasterData;
use crate::error::AppError;
use crate::master_data::model::PositionWrite;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};

const INSERT_POSITION_SQL: &str =
    r#"INSERT INTO positions ("key", label, sort_order) VALUES (?1, ?2, ?3)"#;
const UPDATE_POSITION_SQL: &str =
    r#"UPDATE positions SET label = ?2, sort_order = ?3 WHERE "key" = ?1"#;
const DELETE_POSITION_SQL: &str = r#"DELETE FROM positions WHERE "key" = ?1"#;

fn record_params(body: &PositionWrite) -> Vec<SqlParam> {
    vec![
        SqlParam::Text(body.key.clone()),
        SqlParam::Text(body.label.clone()),
        SqlParam::Int(body.sort_order),
    ]
}

pub fn create_position_stmts(ctx: &WriteCtx, body: &PositionWrite, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Position,
        action: Action::Create,
        key: body.key.clone(),
        changed_fields: all_fields(body, &[]),
    };
    vec![
        SqlStmt::new(INSERT_POSITION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn update_position_stmts(
    ctx: &WriteCtx,
    body: &PositionWrite,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Position,
        action: Action::Update,
        key: body.key.clone(),
        changed_fields,
    };
    vec![
        SqlStmt::new(UPDATE_POSITION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn delete_position_stmts(ctx: &WriteCtx, key: &str, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Position,
        action: Action::Delete,
        key: key.to_string(),
        changed_fields: Vec::new(),
    };
    vec![
        SqlStmt::new(DELETE_POSITION_SQL, vec![SqlParam::Text(key.to_string())]),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub async fn create_position(
    db: &D1MasterData,
    ctx: &WriteCtx,
    body: PositionWrite,
) -> Result<PositionWrite, AppError> {
    let audit_id = new_audit_id();
    let stmts = create_position_stmts(ctx, &body, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::internal("create position was not applied"))
    }
}

pub async fn update_position(
    db: &D1MasterData,
    ctx: &WriteCtx,
    key: &str,
    body: PositionWrite,
) -> Result<PositionWrite, AppError> {
    if key != body.key {
        return Err(AppError::validation_failed(
            "Path key and body key differ.",
        ));
    }
    let config = read::admin_reading_config(db).await?;
    let Some(stored) = config.positions.iter().find(|r| r.key == key) else {
        return Err(AppError::not_found("Position not found."));
    };
    let fields = changed_fields(stored, &body, &[]);
    let audit_id = new_audit_id();
    let stmts = update_position_stmts(ctx, &body, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::not_found("Position not found."))
    }
}

pub async fn delete_position(db: &D1MasterData, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = delete_position_stmts(ctx, key, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        Ok(())
    } else {
        Err(AppError::not_found("Position not found."))
    }
}
```

### File: `admin/src/adapters/memory_master_data/positions.rs` (replace the whole file)
```rust
//! Memory-adapter position writes (SPEC-002b p2). Same rules and audit rows as the D1 adapter; rows live in
//! p1's `MasterState`.

use super::{MasterState, MemoryMasterData};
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
        return Err(AppError::validation_failed(
            "Path key and body key differ.",
        ));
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

pub fn delete_position(store: &MemoryMasterData, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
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
```

### File: `admin/src/master_data/routes/positions.rs` (replace the whole file)
```rust
//! Position writes (SPEC-002b p2).

use super::write_ctx;
use crate::error::AppError;
use crate::master_data::extract::MasterJson;
use crate::master_data::model::PositionWrite;
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{post, put};
use axum::{Extension, Json, Router};

async fn create_position(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    MasterJson(body): MasterJson<PositionWrite>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.create_position(&ctx, body).await {
        Ok(saved) => (StatusCode::CREATED, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn update_position(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(key): Path<String>,
    MasterJson(body): MasterJson<PositionWrite>,
) -> Response {
    if body.key != key {
        return AppError::validation_failed("Path key and body key differ.")
            .into_response_with_request_id(&req_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.update_position(&ctx, &key, body).await {
        Ok(saved) => (StatusCode::OK, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn delete_position(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(key): Path<String>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.delete_position(&ctx, &key).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/positions", post(create_position))
        .route(
            "/v1/admin/positions/{key}",
            put(update_position).delete(delete_position),
        )
}
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib positions
cargo test -p backend-admin --test spec_002b taxonomy::positions
cargo test -p backend-admin --test d1_write taxonomy::positions -- --ignored --test-threads=1
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make check
! grep -rn "allow(" admin/src/adapters/d1_master_data/positions.rs admin/src/adapters/memory_master_data/positions.rs admin/src/master_data/routes/positions.rs
```
Expected: `3 passed` (`--lib positions`), `9 passed` (`spec_002b taxonomy::positions`), `7 passed` (D1 run). fmt, clippy and `make check` are clean, the grep prints nothing.
