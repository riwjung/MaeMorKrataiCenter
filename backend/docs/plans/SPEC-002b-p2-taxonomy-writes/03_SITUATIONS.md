---
model: sonnet
effort: medium
reason: "Complete code supplied; same pattern as task 02 with a nullable category reference and a delete."
---

# Task 03: Situations (POST, PUT, DELETE)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```
Precondition: task 02 is done (the category D1 and memory files and `routes/categories.rs` exist); p1 is merged (`audit_stmt`, `run_guarded`, `routes::write_ctx`).

## 1. Action Items
- [ ] Add `mod situations;` to `admin/tests/spec_002b/taxonomy.rs` and `admin/tests/d1_write/taxonomy.rs`; create both `taxonomy/situations.rs` test files
- [ ] Replace `admin/src/adapters/d1_master_data/situations.rs`, `admin/src/adapters/memory_master_data/situations.rs`, `admin/src/master_data/routes/situations.rs`
- [ ] Red, implement, green, standards check

Statement budget: create 2, update 1 read batch (at most 6) plus 2, delete 2. Largest total 10 with auth.

## 2. Harness

### File: `admin/tests/spec_002b/taxonomy.rs` (exact diff)
```diff
 mod categories;
+mod situations;
```

### File: `admin/tests/d1_write/taxonomy.rs` (exact diff)
```diff
 mod categories;
+mod situations;
```

## 3. Tests

### File: `admin/tests/spec_002b/taxonomy/situations.rs` (new)
```rust
use super::{call, find, harness, master_audits, reading_config, Harness};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn situation(key: &str, category: Value) -> Value {
    json!({"key": key, "category": category, "label": "Job", "sort_order": 10})
}

async fn seed_category(h: &Harness, key: &str) {
    let body = json!({"key": key, "label": "Play", "icon": "P", "hint": "Hint", "sort_order": 50});
    let (status, _, _) = call(h, Method::POST, "/v1/admin/categories", Some(body)).await;
    assert_eq!(status, StatusCode::CREATED);
}

#[test]
fn create_returns_201_and_audits_every_field() {
    common::block_on(async {
        let h = harness().await;
        seed_category(&h, "zz_cat").await;
        let body = situation("zz_sit", json!("zz_cat"));
        let (status, headers, saved) =
            call(&h, Method::POST, "/v1/admin/situations", Some(body.clone())).await;
        assert_eq!(status, StatusCode::CREATED);
        common::assert_no_store(&headers);
        assert_eq!(saved, body);

        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.situation.create");
        assert_eq!(last.target_id.as_deref(), Some("zz_sit"));
        assert_eq!(
            last.metadata_json,
            r#"{"entity":"situation","key":"zz_sit","action":"create","changed_fields":["category","key","label","sort_order"]}"#
        );
        let config = reading_config(&h).await;
        assert_eq!(find(&config["situations"], "key", "zz_sit"), Some(&body));
    });
}

#[test]
fn create_with_a_null_category_is_allowed() {
    common::block_on(async {
        let h = harness().await;
        let body = situation("zz_sit", Value::Null);
        let (status, _, saved) =
            call(&h, Method::POST, "/v1/admin/situations", Some(body.clone())).await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(saved, body);
    });
}

#[test]
fn scenario_15_situation_with_category_love_is_400_and_changes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", json!("love"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn scenario_14_situation_with_an_unknown_category_is_400_invalid_reference() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", json!("zz_nope"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "INVALID_REFERENCE");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn create_with_an_existing_key_is_409() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/situations", Some(situation("zz_sit", Value::Null))).await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();
        let (status, _, body) = call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(situation("zz_sit", Value::Null)),
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["code"], "CONFLICT");
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn put_moves_the_category_and_audits_only_that_field() {
    common::block_on(async {
        let h = harness().await;
        seed_category(&h, "zz_cat").await;
        call(&h, Method::POST, "/v1/admin/situations", Some(situation("zz_sit", Value::Null))).await;
        let moved = situation("zz_sit", json!("zz_cat"));
        let (status, _, saved) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(moved.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(saved, moved);
        let audits = master_audits(&h);
        assert_eq!(
            audits.last().unwrap().metadata_json,
            r#"{"entity":"situation","key":"zz_sit","action":"update","changed_fields":["category"]}"#
        );
    });
}

#[test]
fn scenario_26_put_back_of_a_read_situation_is_unchanged_and_audited_with_no_fields() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/situations", Some(situation("zz_sit", Value::Null))).await;
        let config = reading_config(&h).await;
        let record = find(&config["situations"], "key", "zz_sit").unwrap().clone();
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(record.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, record);
        assert_eq!(reading_config(&h).await, config);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            r#"{"entity":"situation","key":"zz_sit","action":"update","changed_fields":[]}"#
        );
    });
}

#[test]
fn put_with_a_body_key_that_differs_from_the_path_is_400() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/situations", Some(situation("zz_sit", Value::Null))).await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(situation("zz_other", Value::Null)),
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
            "/v1/admin/situations/zz_nope",
            Some(situation("zz_nope", Value::Null)),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn put_to_an_unknown_category_is_400_invalid_reference_and_unchanged() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/situations", Some(situation("zz_sit", Value::Null))).await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(situation("zz_sit", json!("zz_nope"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "INVALID_REFERENCE");
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn put_with_category_love_is_400() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/situations", Some(situation("zz_sit", Value::Null))).await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(situation("zz_sit", json!("love"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
    });
}

#[test]
fn delete_returns_204_audits_and_removes_the_record() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/situations", Some(situation("zz_sit", Value::Null))).await;
        let (status, headers, _) =
            call(&h, Method::DELETE, "/v1/admin/situations/zz_sit", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        common::assert_no_store(&headers);
        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.situation.delete");
        assert_eq!(last.target_id.as_deref(), Some("zz_sit"));
        assert_eq!(
            last.metadata_json,
            r#"{"entity":"situation","key":"zz_sit","action":"delete","changed_fields":[]}"#
        );
        let config = reading_config(&h).await;
        assert!(find(&config["situations"], "key", "zz_sit").is_none());
    });
}

#[test]
fn delete_of_an_unknown_key_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let (status, _, body) =
            call(&h, Method::DELETE, "/v1/admin/situations/zz_nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}
```

### File: `admin/tests/d1_write/taxonomy/situations.rs` (new)
```rust
use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::situations::{
    create_situation_stmts, delete_situation_stmts, update_situation_stmts,
};
use backend_admin::master_data::model::SituationWrite;

fn situation(key: &str, category: Option<&str>) -> SituationWrite {
    SituationWrite {
        key: key.to_string(),
        category: category.map(ToString::to_string),
        label: "Job".to_string(),
        sort_order: 40,
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_writes_the_row_and_one_audit_row() {
    let db = seeded_db("tax_sit_create");
    run_stmts(&db, &create_situation_stmts(&ctx(), &situation("side_job", Some("work")), "audit-1"))
        .expect("create applies");
    let rows = db.query(r#"SELECT category, label, sort_order FROM situations WHERE "key" = 'side_job'"#);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["category"], "work");
    assert_eq!(rows[0]["sort_order"], 40);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.situation.create");
    assert_eq!(audit[0]["target_id"], "side_job");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"situation","key":"side_job","action":"create","changed_fields":["category","key","label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_a_missing_category_fails_the_foreign_key_and_rolls_back() {
    let db = seeded_db("tax_sit_fk");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(&db, &create_situation_stmts(&ctx(), &situation("side_job", Some("nope")), "audit-1"))
        .expect_err("missing category must fail");
    assert!(err.contains("FOREIGN KEY constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_a_null_category_stores_null() {
    let db = seeded_db("tax_sit_null");
    run_stmts(&db, &create_situation_stmts(&ctx(), &situation("side_job", None), "audit-1"))
        .expect("create applies");
    let rows = db.query(r#"SELECT category FROM situations WHERE "key" = 'side_job'"#);
    assert!(rows[0]["category"].is_null());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_an_existing_key_is_rejected_and_rolls_back() {
    let db = seeded_db("tax_sit_duplicate");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(&db, &create_situation_stmts(&ctx(), &situation("current_job", Some("work")), "audit-1"))
        .expect_err("duplicate key must fail");
    assert!(err.contains("UNIQUE constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_moves_the_category_and_audits_it() {
    let db = seeded_db("tax_sit_update");
    run_stmts(
        &db,
        &update_situation_stmts(&ctx(), &situation("current_job", Some("money")), vec!["category".to_string(), "label".to_string(), "sort_order".to_string()], "audit-1"),
    )
    .expect("update applies");
    let rows = db.query(r#"SELECT category, label, sort_order FROM situations WHERE "key" = 'current_job'"#);
    assert_eq!(rows[0]["category"], "money");
    assert_eq!(rows[0]["label"], "Job");
    assert_eq!(rows[0]["sort_order"], 40);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.situation.update");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_of_a_missing_key_writes_nothing() {
    let db = seeded_db("tax_sit_update_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &update_situation_stmts(&ctx(), &situation("nope", None), vec!["label".to_string()], "audit-1"))
        .expect("an update that matches no row is not an SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_removes_the_row_and_writes_one_audit_row() {
    let db = seeded_db("tax_sit_delete");
    run_stmts(&db, &delete_situation_stmts(&ctx(), "current_job", "audit-1")).expect("delete applies");
    assert!(db
        .query(r#"SELECT 1 AS n FROM situations WHERE "key" = 'current_job'"#)
        .is_empty());
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.situation.delete");
    assert_eq!(audit[0]["target_id"], "current_job");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"situation","key":"current_job","action":"delete","changed_fields":[]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_of_a_missing_key_writes_no_audit_row() {
    let db = seeded_db("tax_sit_delete_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &delete_situation_stmts(&ctx(), "nope", "audit-1")).expect("no SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_failing_audit_insert_rolls_back_the_delete() {
    let db = seeded_db("tax_sit_delete_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    assert!(run_stmts(&db, &delete_situation_stmts(&ctx(), "current_job", "audit-1")).is_err());
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
}
```

### File: `admin/src/adapters/d1_master_data/situations.rs` (step 1 of 2: KEEP p1's file as it is (header, imports and its three stubs) and APPEND this test module at the very end)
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

    fn situation() -> SituationWrite {
        SituationWrite {
            key: "current_job".to_string(),
            category: None,
            label: "Job".to_string(),
            sort_order: 10,
        }
    }

    #[test]
    fn create_situation_stmts_bind_a_null_category_as_null() {
        let stmts = create_situation_stmts(&ctx(), &situation(), "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("INSERT INTO situations"));
        assert!(matches!(stmts[0].params[1], SqlParam::Null));
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
    }

    #[test]
    fn update_situation_stmts_have_the_update_then_the_anchored_audit_row() {
        let stmts = update_situation_stmts(&ctx(), &situation(), vec!["category".to_string()], "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("UPDATE situations SET"));
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"situation","key":"current_job","action":"update","changed_fields":["category"]}"#
        ));
    }

    #[test]
    fn delete_situation_stmts_run_the_delete_then_the_anchored_audit_row() {
        let stmts = delete_situation_stmts(&ctx(), "x", "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("DELETE FROM situations"));
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib situations
cargo test -p backend-admin --test d1_write taxonomy::situations --no-run
cargo test -p backend-admin --test spec_002b taxonomy::situations
```
Expected: the first FAILS to compile with `error[E0425]: cannot find function create_situation_stmts in this scope` (and `update_situation_stmts`, `delete_situation_stmts`) and `error[E0433]: failed to resolve: use of undeclared type SqlParam` (the tests use it, the production block imports it). The lib itself compiles (p1's stubs stay), so the third command can run. The second FAILS to compile with `error[E0432]: unresolved import backend_admin::adapters::d1_master_data::situations::create_situation_stmts`. The third runs and reports **11 failed, 2 passed**: `put_to_an_unknown_key_is_404` and `delete_of_an_unknown_key_is_404_and_writes_nothing` pass by accident because the unrouted paths answer 404 `NOT_FOUND`.

## 5. Implementation

### File: `admin/src/adapters/d1_master_data/situations.rs` (step 2 of 2: REPLACE EVERYTHING above the `#[cfg(test)] mod tests` block (p1's header comment, imports and the three stubs) with this block)
```rust
//! D1 statements and store functions for situations. Love situations are derived from love statuses and never stored; the validator rejects `category: love` (SPEC-002b p2).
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
use crate::master_data::model::SituationWrite;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};

const INSERT_SITUATION_SQL: &str =
    r#"INSERT INTO situations ("key", category, label, sort_order) VALUES (?1, ?2, ?3, ?4)"#;
const UPDATE_SITUATION_SQL: &str =
    r#"UPDATE situations SET category = ?2, label = ?3, sort_order = ?4 WHERE "key" = ?1"#;
const DELETE_SITUATION_SQL: &str = r#"DELETE FROM situations WHERE "key" = ?1"#;

fn record_params(body: &SituationWrite) -> Vec<SqlParam> {
    vec![
        SqlParam::Text(body.key.clone()),
        SqlParam::opt_text(body.category.as_deref()),
        SqlParam::Text(body.label.clone()),
        SqlParam::Int(body.sort_order),
    ]
}

pub fn create_situation_stmts(ctx: &WriteCtx, body: &SituationWrite, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Situation,
        action: Action::Create,
        key: body.key.clone(),
        changed_fields: all_fields(body, &[]),
    };
    vec![
        SqlStmt::new(INSERT_SITUATION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn update_situation_stmts(
    ctx: &WriteCtx,
    body: &SituationWrite,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Situation,
        action: Action::Update,
        key: body.key.clone(),
        changed_fields,
    };
    vec![
        SqlStmt::new(UPDATE_SITUATION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn delete_situation_stmts(ctx: &WriteCtx, key: &str, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Situation,
        action: Action::Delete,
        key: key.to_string(),
        changed_fields: Vec::new(),
    };
    vec![
        SqlStmt::new(DELETE_SITUATION_SQL, vec![SqlParam::Text(key.to_string())]),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub async fn create_situation(
    db: &D1MasterData,
    ctx: &WriteCtx,
    body: SituationWrite,
) -> Result<SituationWrite, AppError> {
    let audit_id = new_audit_id();
    let stmts = create_situation_stmts(ctx, &body, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::internal("create situation was not applied"))
    }
}

pub async fn update_situation(
    db: &D1MasterData,
    ctx: &WriteCtx,
    key: &str,
    body: SituationWrite,
) -> Result<SituationWrite, AppError> {
    if key != body.key {
        return Err(AppError::validation_failed(
            "Path key and body key differ.",
        ));
    }
    let config = read::admin_reading_config(db).await?;
    let Some(stored) = config.situations.iter().find(|r| r.key == key) else {
        return Err(AppError::not_found("Situation not found."));
    };
    let fields = changed_fields(stored, &body, &[]);
    let audit_id = new_audit_id();
    let stmts = update_situation_stmts(ctx, &body, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::not_found("Situation not found."))
    }
}

pub async fn delete_situation(db: &D1MasterData, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = delete_situation_stmts(ctx, key, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        Ok(())
    } else {
        Err(AppError::not_found("Situation not found."))
    }
}
```

### File: `admin/src/adapters/memory_master_data/situations.rs` (replace the whole file)
```rust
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
        return Err(AppError::validation_failed(
            "Path key and body key differ.",
        ));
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

pub fn delete_situation(store: &MemoryMasterData, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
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
```

### File: `admin/src/master_data/routes/situations.rs` (replace the whole file)
```rust
//! Situation writes (SPEC-002b p2).

use super::write_ctx;
use crate::error::AppError;
use crate::master_data::extract::MasterJson;
use crate::master_data::model::SituationWrite;
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{post, put};
use axum::{Extension, Json, Router};

async fn create_situation(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    MasterJson(body): MasterJson<SituationWrite>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.create_situation(&ctx, body).await {
        Ok(saved) => (StatusCode::CREATED, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn update_situation(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(key): Path<String>,
    MasterJson(body): MasterJson<SituationWrite>,
) -> Response {
    if body.key != key {
        return AppError::validation_failed("Path key and body key differ.")
            .into_response_with_request_id(&req_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.update_situation(&ctx, &key, body).await {
        Ok(saved) => (StatusCode::OK, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn delete_situation(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(key): Path<String>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.delete_situation(&ctx, &key).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/situations", post(create_situation))
        .route(
            "/v1/admin/situations/{key}",
            put(update_situation).delete(delete_situation),
        )
}
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib situations
cargo test -p backend-admin --test spec_002b taxonomy::situations
cargo test -p backend-admin --test d1_write taxonomy::situations -- --ignored --test-threads=1
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make check
! grep -rn "allow(" admin/src/adapters/d1_master_data/situations.rs admin/src/adapters/memory_master_data/situations.rs admin/src/master_data/routes/situations.rs
```
Expected: `3 passed` (`--lib situations`), `13 passed` (`spec_002b taxonomy::situations`), `9 passed` (D1 run). fmt, clippy and `make check` are clean, the grep prints nothing.
