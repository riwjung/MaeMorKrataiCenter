---
model: sonnet
effort: medium
reason: "Complete code supplied for SQL builders, both adapters, two routes and three test files; the shared write helpers (guarded audit, row check, write_ctx) are introduced here."
---

# Task 02: Categories, create and update (POST and PUT)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. A mismatch with a p1 name or signature in Cross-Plan Assumptions A1 to A8 is reported, p1 files are not edited.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Replace `admin/tests/spec_002b/taxonomy.rs` (harness helpers, `mod categories;`) and create `admin/tests/spec_002b/taxonomy/categories.rs`
- [ ] Replace `admin/tests/d1_write/taxonomy.rs` (`ctx()`, `mod categories;`) and create `admin/tests/d1_write/taxonomy/categories.rs`
- [ ] Edit `admin/src/adapters/d1_master_data/categories.rs` in two steps: append the unit tests below p1's stubs (red), then replace everything above the test module with the builders, `create_category`, `update_category` and p1's `delete_category` stub (implementation). p1's three stubs stay in the file at red, because `adapters/d1_master_data/mod.rs` still calls all three; the `delete_category` stub survives until task 06
- [ ] Replace `admin/src/adapters/memory_master_data/categories.rs` (p1's `delete_category` stub is kept until task 06)
- [ ] Replace `admin/src/master_data/routes/categories.rs`
- [ ] Red, implement, green, standards check

Statement budget (worst case per request): auth 2, create 2, update 1 read batch (A2: at most 6 statements) plus 2 write statements. Largest total 10.

## 2. Harness

### File: `admin/tests/spec_002b/taxonomy.rs` (replace the whole file)
```rust
//! Taxonomy scenarios (SPEC-002b p2): categories, situations, suggestions and positions through
//! `build_router` on the memory adapters. The wrappers below adapt p1's synchronous `TestApp`
//! (`common::app()`) to the async style of the tests, so a p1 signature change is fixed here only.

mod categories;

use crate::common::{self, TestApp};
use axum::http::{HeaderMap, Method, StatusCode};
use backend_admin::adapters::memory::MemoryStore;
use backend_admin::adapters::memory_master_data::MemoryMasterData;
use backend_admin::ports::AuditEventInput;
use serde_json::Value;
use std::sync::Arc;

pub struct Harness {
    pub app: TestApp,
    pub store: Arc<MemoryStore>,
    pub mem: Arc<MemoryMasterData>,
    pub token: String,
}

pub async fn harness() -> Harness {
    let app = common::app();
    let store = app.store.clone();
    let mem = store.master_data.clone();
    let token = app.admin_token();
    Harness {
        app,
        store,
        mem,
        token,
    }
}

/// Sends a request with an explicit token (`None` sends no `Authorization` header).
pub async fn call_as(
    h: &Harness,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    h.app
        .send(method, path, token, body.map(|value| value.to_string()))
}

/// Sends a request with the admin token of the harness.
pub async fn call(
    h: &Harness,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    call_as(h, method, path, Some(h.token.as_str()), body).await
}

/// The audit rows written by master-data writes, in insertion order.
pub fn master_audits(h: &Harness) -> Vec<AuditEventInput> {
    h.store
        .audit_events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.event_type.starts_with("master_data."))
        .cloned()
        .collect()
}

pub async fn reading_config(h: &Harness) -> Value {
    let (status, _, body) = call(h, Method::GET, "/v1/admin/reading-config", None).await;
    assert_eq!(status, StatusCode::OK);
    body
}

/// The first element of a JSON array whose `field` equals `value`.
pub fn find<'a>(list: &'a Value, field: &str, value: &str) -> Option<&'a Value> {
    list.as_array()?.iter().find(|item| item[field] == value)
}
```

### File: `admin/tests/d1_write/taxonomy.rs` (replace the whole file)
```rust
//! D1 SQL tests for the taxonomy writes (SPEC-002b p2). Each test runs the production statement
//! builders on a seeded local D1 through `support::run_stmts`.

mod categories;

use backend_admin::master_data::write::WriteCtx;

pub fn ctx() -> WriteCtx {
    WriteCtx {
        actor_user_id: "u-admin".to_string(),
        request_id: "req-test".to_string(),
        now_secs: 1_700_000_000,
        today: "2023-11-14".to_string(),
    }
}
```

## 3. Tests

### File: `admin/tests/spec_002b/taxonomy/categories.rs` (new)
```rust
use super::{call, find, harness, master_audits, reading_config};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn category(key: &str) -> Value {
    json!({"key": key, "label": "Play", "icon": "P", "hint": "Hint", "sort_order": 50})
}

#[test]
fn create_returns_201_audits_and_is_no_store() {
    common::block_on(async {
        let h = harness().await;
        let (status, headers, body) = call(
            &h,
            Method::POST,
            "/v1/admin/categories",
            Some(category("zz_cat")),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        common::assert_no_store(&headers);
        assert_eq!(body, category("zz_cat"));

        let audits = master_audits(&h);
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].event_type, "master_data.category.create");
        assert_eq!(audits[0].target_id.as_deref(), Some("zz_cat"));
        assert!(audits[0].actor_user_id.is_some());
        assert_eq!(
            audits[0].metadata_json,
            r#"{"entity":"category","key":"zz_cat","action":"create","changed_fields":["hint","icon","key","label","sort_order"]}"#
        );
        let config = reading_config(&h).await;
        assert!(find(&config["categories"], "key", "zz_cat").is_some());
    });
}

#[test]
fn create_with_an_existing_key_is_409_and_changes_nothing() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/categories", Some(category("zz_cat"))).await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();

        let mut other = category("zz_cat");
        other["label"] = json!("Changed");
        let (status, _, body) =
            call(&h, Method::POST, "/v1/admin/categories", Some(other)).await;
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
            json!({"key": "zz_bad", "label": "", "icon": "i", "hint": "h", "sort_order": 1}),
            json!({"key": "zz_bad", "label": "   ", "icon": "i", "hint": "h", "sort_order": 1}),
            json!({"key": "zz_bad", "label": "x".repeat(201), "icon": "i", "hint": "h", "sort_order": 1}),
            json!({"key": "zz_bad", "label": "a\u{0007}b", "icon": "i", "hint": "h", "sort_order": 1}),
            json!({"key": "zz_bad", "label": "ok", "icon": "i", "hint": "h", "sort_order": 10001}),
            json!({"key": "zz_bad", "label": "ok", "icon": "i", "hint": "h", "sort_order": "1"}),
            json!({"key": "zz_bad", "label": "ok", "icon": "i", "hint": "h"}),
            json!({"key": "zz_bad", "label": "ok", "icon": "i", "hint": "h", "sort_order": 1, "extra": 1}),
            json!({"key": "Bad-Key", "label": "ok", "icon": "i", "hint": "h", "sort_order": 1}),
        ];
        for case in cases {
            let (status, _, body) =
                call(&h, Method::POST, "/v1/admin/categories", Some(case.clone())).await;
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
        call(&h, Method::POST, "/v1/admin/categories", Some(category("zz_cat"))).await;
        let mut changed = category("zz_cat");
        changed["label"] = json!("Renamed");
        changed["sort_order"] = json!(60);
        let (status, headers, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/categories/zz_cat",
            Some(changed.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        common::assert_no_store(&headers);
        assert_eq!(body, changed);

        let config = reading_config(&h).await;
        assert_eq!(
            find(&config["categories"], "key", "zz_cat"),
            Some(&changed)
        );
        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.category.update");
        assert_eq!(last.target_id.as_deref(), Some("zz_cat"));
        assert_eq!(
            last.metadata_json,
            r#"{"entity":"category","key":"zz_cat","action":"update","changed_fields":["label","sort_order"]}"#
        );
    });
}

#[test]
fn scenario_26_put_back_of_a_read_category_is_unchanged_and_audited_with_no_fields() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/categories", Some(category("zz_cat"))).await;
        let config = reading_config(&h).await;
        let record = find(&config["categories"], "key", "zz_cat").unwrap().clone();

        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/categories/zz_cat",
            Some(record.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, record);
        assert_eq!(reading_config(&h).await, config);
        let audits = master_audits(&h);
        assert_eq!(
            audits.last().unwrap().metadata_json,
            r#"{"entity":"category","key":"zz_cat","action":"update","changed_fields":[]}"#
        );
    });
}

#[test]
fn scenario_16_put_with_another_category_key_is_400_and_the_old_key_stays() {
    common::block_on(async {
        let h = harness().await;
        call(&h, Method::POST, "/v1/admin/categories", Some(category("zz_work"))).await;
        let before = reading_config(&h).await;

        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/categories/zz_work",
            Some(category("zz_career")),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "VALIDATION_FAILED");
        let config = reading_config(&h).await;
        assert_eq!(config, before);
        assert!(find(&config["categories"], "key", "zz_work").is_some());
        assert!(find(&config["categories"], "key", "zz_career").is_none());
    });
}

#[test]
fn scenario_18_put_to_an_unknown_category_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, body) = call(
            &h,
            Method::PUT,
            "/v1/admin/categories/zz_nope",
            Some(category("zz_nope")),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}
```

### File: `admin/tests/d1_write/taxonomy/categories.rs` (new)
```rust
use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::categories::{
    create_category_stmts, update_category_stmts,
};
use backend_admin::master_data::model::CategoryWrite;

fn category(key: &str) -> CategoryWrite {
    CategoryWrite {
        key: key.to_string(),
        label: "Play".to_string(),
        icon: "P".to_string(),
        hint: "Hint".to_string(),
        sort_order: 50,
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_writes_the_row_and_one_audit_row() {
    let db = seeded_db("tax_cat_create");
    run_stmts(&db, &create_category_stmts(&ctx(), &category("play"), "audit-1")).expect("create applies");

    let rows = db.query(r#"SELECT label, icon, hint, sort_order FROM categories WHERE "key" = 'play'"#);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["label"], "Play");
    assert_eq!(rows[0]["sort_order"], 50);

    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.category.create");
    assert_eq!(audit[0]["target_id"], "play");
    assert_eq!(audit[0]["actor_user_id"], "u-admin");
    assert_eq!(audit[0]["created_at"], 1_700_000_000);
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"category","key":"play","action":"create","changed_fields":["hint","icon","key","label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_an_existing_key_is_rejected_and_rolls_back() {
    let db = seeded_db("tax_cat_duplicate");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(&db, &create_category_stmts(&ctx(), &category("work"), "audit-1"))
        .expect_err("duplicate key must fail");
    assert!(err.contains("UNIQUE constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_writes_the_row_and_the_audit_row() {
    let db = seeded_db("tax_cat_update");
    let body = category("work");
    run_stmts(
        &db,
        &update_category_stmts(&ctx(), &body, vec!["hint".to_string(), "icon".to_string(), "label".to_string(), "sort_order".to_string()], "audit-1"),
    )
    .expect("update applies");

    let rows = db.query(r#"SELECT label, icon, hint, sort_order FROM categories WHERE "key" = 'work'"#);
    assert_eq!(rows[0]["label"], "Play");
    assert_eq!(rows[0]["icon"], "P");
    assert_eq!(rows[0]["sort_order"], 50);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.category.update");
    assert_eq!(audit[0]["target_id"], "work");
    assert_eq!(
        audit[0]["metadata_json"],
        r#"{"entity":"category","key":"work","action":"update","changed_fields":["hint","icon","label","sort_order"]}"#
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_of_a_missing_key_writes_no_row_and_no_audit_row() {
    let db = seeded_db("tax_cat_update_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(
        &db,
        &update_category_stmts(&ctx(), &category("nope"), vec!["label".to_string()], "audit-1"),
    )
    .expect("an update that matches no row is not an SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_failing_audit_insert_rolls_back_the_update() {
    let db = seeded_db("tax_cat_update_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    let result = run_stmts(
        &db,
        &update_category_stmts(&ctx(), &category("work"), vec!["label".to_string()], "audit-1"),
    );
    assert!(result.is_err(), "the forced audit failure must fail the batch");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}
```

### File: `admin/src/adapters/d1_master_data/categories.rs` (step 1 of 2: KEEP p1's file as it is (header, imports and the three stubs `create_category`, `update_category`, `delete_category`) and append this test module at the very end; the production code follows in section 5)
Do not delete anything: `adapters/d1_master_data/mod.rs` calls `categories::{create,update,delete}_category`, so the lib must keep compiling at red.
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

    fn category() -> CategoryWrite {
        CategoryWrite {
            key: "work".to_string(),
            label: "Work".to_string(),
            icon: "W".to_string(),
            hint: "Hint".to_string(),
            sort_order: 20,
        }
    }

    #[test]
    fn create_category_stmts_have_the_insert_then_the_anchored_audit_row() {
        let stmts = create_category_stmts(&ctx(), &category(), "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("INSERT INTO categories"));
        assert_eq!(stmts[0].params.len(), 5);
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
        assert_eq!(stmts[1].params.len(), 6);
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"category","key":"work","action":"create","changed_fields":["hint","icon","key","label","sort_order"]}"#
        ));
    }

    #[test]
    fn update_category_stmts_have_the_update_then_the_anchored_audit_row() {
        let stmts = update_category_stmts(&ctx(), &category(), vec!["label".to_string()], "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("UPDATE categories SET"));
        assert_eq!(stmts[0].params.len(), 5);
        assert!(matches!(
            &stmts[1].params[2],
            SqlParam::Text(t) if t == "master_data.category.update"
        ));
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"category","key":"work","action":"update","changed_fields":["label"]}"#
        ));
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib categories
cargo test -p backend-admin --test spec_002b taxonomy::categories --no-run
cargo test -p backend-admin --test d1_write taxonomy::categories --no-run
```
Expected: the lib itself still compiles at red (p1's three stubs are in the D1 file, so `mod.rs` resolves them). The first command FAILS to compile only in its test target (`backend-admin` lib test build) with `error[E0425]: cannot find function create_category_stmts in this scope` (also `update_category_stmts`) and `error[E0433]: failed to resolve: use of undeclared type SqlParam` (the tests use `SqlParam`, which p1's stub file does not import; the production block in section 5 imports it). The third FAILS to compile with `error[E0432]: unresolved import backend_admin::adapters::d1_master_data::categories::create_category_stmts` (and the same for `update_category_stmts`); the lib builds, only the test file fails. The second builds (the test files only use HTTP), so its red is a run, not a build: `cargo test -p backend-admin --test spec_002b taxonomy::categories` reports 6 failed and 1 passed. The six fail on `left: 404` against the expected 201, 409, 400 or 200 because the routes are still the empty p1 router; `scenario_18_put_to_an_unknown_category_is_404_and_writes_nothing` passes by accident because the fallback also answers 404 `NOT_FOUND`.

## 5. Implementation

### File: `admin/src/adapters/d1_master_data/categories.rs` (step 2 of 2: replace EVERYTHING above the `#[cfg(test)] mod tests` block (p1's header comment, imports and the three stubs) with this block; the block ends with p1's `delete_category` stub, unchanged, which task 06 replaces)
```rust
//! D1 statements and store functions for categories (SPEC-002b p2).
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
use crate::master_data::model::CategoryWrite;
use crate::master_data::store::not_implemented;
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};

const INSERT_CATEGORY_SQL: &str =
    r#"INSERT INTO categories ("key", label, icon, hint, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)"#;
const UPDATE_CATEGORY_SQL: &str = r#"UPDATE categories SET label = ?2, icon = ?3, hint = ?4, sort_order = ?5 WHERE "key" = ?1"#;

fn record_params(body: &CategoryWrite) -> Vec<SqlParam> {
    vec![
        SqlParam::Text(body.key.clone()),
        SqlParam::Text(body.label.clone()),
        SqlParam::Text(body.icon.clone()),
        SqlParam::Text(body.hint.clone()),
        SqlParam::Int(body.sort_order),
    ]
}

pub fn create_category_stmts(ctx: &WriteCtx, body: &CategoryWrite, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Category,
        action: Action::Create,
        key: body.key.clone(),
        changed_fields: all_fields(body, &[]),
    };
    vec![
        SqlStmt::new(INSERT_CATEGORY_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn update_category_stmts(
    ctx: &WriteCtx,
    body: &CategoryWrite,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Category,
        action: Action::Update,
        key: body.key.clone(),
        changed_fields,
    };
    vec![
        SqlStmt::new(UPDATE_CATEGORY_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub async fn create_category(
    db: &D1MasterData,
    ctx: &WriteCtx,
    body: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    let audit_id = new_audit_id();
    let stmts = create_category_stmts(ctx, &body, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::internal("create category was not applied"))
    }
}

pub async fn update_category(
    db: &D1MasterData,
    ctx: &WriteCtx,
    key: &str,
    body: CategoryWrite,
) -> Result<CategoryWrite, AppError> {
    if key != body.key {
        return Err(AppError::validation_failed(
            "Path key and body key differ.",
        ));
    }
    let config = read::admin_reading_config(db).await?;
    let Some(stored) = config.categories.iter().find(|r| r.key == key) else {
        return Err(AppError::not_found("Category not found."));
    };
    let fields = changed_fields(stored, &body, &[]);
    let audit_id = new_audit_id();
    let stmts = update_category_stmts(ctx, &body, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::not_found("Category not found."))
    }
}

/// p1's stub, unchanged: `mod.rs` still delegates here. Task 06 replaces it (and then removes the
/// `not_implemented` import).
pub async fn delete_category(
    _db: &D1MasterData,
    _ctx: &WriteCtx,
    _key: &str,
) -> Result<(), AppError> {
    Err(not_implemented("delete_category"))
}
```

### File: `admin/src/adapters/memory_master_data/categories.rs` (replace the whole file)
```rust
//! Memory-adapter category writes (SPEC-002b p2). Same rules and audit rows as the D1 adapter; rows live in
//! p1's `MasterState`.

use super::{MasterState, MemoryMasterData};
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
        return Err(AppError::validation_failed(
            "Path key and body key differ.",
        ));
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
```

### File: `admin/src/master_data/routes/categories.rs` (replace the whole file)
```rust
//! Category writes (SPEC-002b p2). The write context comes from p1's `routes::write_ctx`.

use super::write_ctx;
use crate::error::AppError;
use crate::master_data::extract::MasterJson;
use crate::master_data::model::CategoryWrite;
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{post, put};
use axum::{Extension, Json, Router};

async fn create_category(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    MasterJson(body): MasterJson<CategoryWrite>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.create_category(&ctx, body).await {
        Ok(saved) => (StatusCode::CREATED, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn update_category(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(key): Path<String>,
    MasterJson(body): MasterJson<CategoryWrite>,
) -> Response {
    if body.key != key {
        return AppError::validation_failed("Path key and body key differ.")
            .into_response_with_request_id(&req_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.update_category(&ctx, &key, body).await {
        Ok(saved) => (StatusCode::OK, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/categories", post(create_category))
        .route("/v1/admin/categories/{key}", put(update_category))
}
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib categories
cargo test -p backend-admin --test spec_002b taxonomy::categories
cargo test -p backend-admin --test d1_write taxonomy::categories -- --ignored --test-threads=1
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make check
! grep -rn "allow(" admin/src/adapters/d1_master_data/categories.rs admin/src/adapters/memory_master_data/categories.rs admin/src/master_data/routes/categories.rs
```
Expected: `2 passed` for the `--lib categories` run (the two unit tests in the D1 file `adapters::d1_master_data::categories`; p1 or p2 tests whose path contains `categories`, if any, also pass and raise the number), `7 passed` for `spec_002b taxonomy::categories`, `5 passed` for the D1 run (about 30 to 90 s). fmt check prints nothing (run `cargo fmt --all` twice if the first run changes files), clippy and `make check` are clean, the grep prints nothing.
