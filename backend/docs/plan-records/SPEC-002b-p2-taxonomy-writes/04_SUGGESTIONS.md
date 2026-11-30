---
model: sonnet
effort: medium
reason: "Complete code supplied; same pattern as task 03 plus a server-generated UUIDv4 id on create."
---

# Task 04: Suggestions (POST, PUT, DELETE)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```
Precondition: tasks 02 and 03 are done.

## 1. Action Items
- [ ] Add `mod suggestions;` to `admin/tests/spec_002b/taxonomy.rs` and `admin/tests/d1_write/taxonomy.rs`; create both `taxonomy/suggestions.rs` test files
- [ ] Replace `admin/src/adapters/d1_master_data/suggestions.rs`, `admin/src/adapters/memory_master_data/suggestions.rs`, `admin/src/master_data/routes/suggestions.rs`
- [ ] Red, implement, green, standards check

Statement budget: create 2, update 1 read batch (at most 6) plus 2, delete 2. Largest total 10 with auth. The id is generated in Rust (`Uuid::new_v4()`, the `uuid` crate is already a dependency with `v4` and `js`).

## 2. Harness

### File: `admin/tests/spec_002b/taxonomy.rs` (exact diff)
```diff
 mod situations;
+mod suggestions;
```

### File: `admin/tests/d1_write/taxonomy.rs` (exact diff)
```diff
 mod situations;
+mod suggestions;
```

## 3. Tests

### File: `admin/tests/spec_002b/taxonomy/suggestions.rs` (new)
```rust
use super::{call, find, harness, master_audits, reading_config, Harness};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn is_uuid_v4(id: &str) -> bool {
    let bytes = id.as_bytes();
    bytes.len() == 36
        && [8, 13, 18, 23].iter().all(|&i| bytes[i] == b'-')
        && bytes[14] == b'4'
}

fn create_body(category: Value) -> Value {
    json!({"category": category, "text": "A question", "sort_order": 10})
}

async fn create(h: &Harness, category: Value) -> Value {
    let (status, _, saved) = call(
        h,
        Method::POST,
        "/v1/admin/suggestions",
        Some(create_body(category)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    saved
}

#[test]
fn create_assigns_a_uuid_v4_returns_201_and_audits() {
    common::block_on(async {
        let h = harness().await;
        let (status, headers, saved) = call(
            &h,
            Method::POST,
            "/v1/admin/suggestions",
            Some(create_body(Value::Null)),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        common::assert_no_store(&headers);
        let id = saved["id"].as_str().unwrap().to_string();
        assert!(is_uuid_v4(&id), "id: {id}");
        assert_eq!(saved["text"], "A question");
        assert_eq!(saved["category"], Value::Null);

        let audits = master_audits(&h);
        assert_eq!(audits.len(), 1);
        assert_eq!(audits[0].event_type, "master_data.suggestion.create");
        assert_eq!(audits[0].target_id.as_deref(), Some(id.as_str()));
        assert_eq!(
            audits[0].metadata_json,
            format!(
                r#"{{"entity":"suggestion","key":"{id}","action":"create","changed_fields":["category","sort_order","text"]}}"#
            )
        );
        let config = reading_config(&h).await;
        assert_eq!(find(&config["suggestions"], "id", &id), Some(&saved));
    });
}

#[test]
fn two_creates_get_different_ids() {
    common::block_on(async {
        let h = harness().await;
        let first = create(&h, Value::Null).await;
        let second = create(&h, Value::Null).await;
        assert_ne!(first["id"], second["id"]);
    });
}

#[test]
fn create_with_an_id_in_the_body_is_400() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let mut body = create_body(Value::Null);
        body["id"] = json!("mine-1");
        let (status, _, error) =
            call(&h, Method::POST, "/v1/admin/suggestions", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn create_with_an_unknown_category_is_400_invalid_reference() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, error) = call(
            &h,
            Method::POST,
            "/v1/admin/suggestions",
            Some(create_body(json!("zz_nope"))),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error["code"], "INVALID_REFERENCE");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn create_with_invalid_text_is_400() {
    common::block_on(async {
        let h = harness().await;
        for text in ["", "   ", "a\u{0007}b"] {
            let body = json!({"category": null, "text": text, "sort_order": 1});
            let (status, _, error) =
                call(&h, Method::POST, "/v1/admin/suggestions", Some(body)).await;
            assert_eq!(status, StatusCode::BAD_REQUEST);
            assert_eq!(error["code"], "VALIDATION_FAILED");
        }
        let long = json!({"category": null, "text": "x".repeat(201), "sort_order": 1});
        let (status, _, _) = call(&h, Method::POST, "/v1/admin/suggestions", Some(long)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn put_changes_the_text_and_audits_only_that_field() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let mut changed = saved.clone();
        changed["text"] = json!("Another question");
        let (status, _, body) = call(
            &h,
            Method::PUT,
            &format!("/v1/admin/suggestions/{id}"),
            Some(changed.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, changed);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            format!(
                r#"{{"entity":"suggestion","key":"{id}","action":"update","changed_fields":["text"]}}"#
            )
        );
    });
}

#[test]
fn scenario_26_put_back_of_a_read_suggestion_is_unchanged_and_audited_with_no_fields() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let config = reading_config(&h).await;
        let record = find(&config["suggestions"], "id", &id).unwrap().clone();
        let (status, _, body) = call(
            &h,
            Method::PUT,
            &format!("/v1/admin/suggestions/{id}"),
            Some(record.clone()),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, record);
        assert_eq!(reading_config(&h).await, config);
        assert_eq!(
            master_audits(&h).last().unwrap().metadata_json,
            format!(
                r#"{{"entity":"suggestion","key":"{id}","action":"update","changed_fields":[]}}"#
            )
        );
    });
}

#[test]
fn put_with_a_body_id_that_differs_from_the_path_is_400() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let before = reading_config(&h).await;
        let mut other = saved.clone();
        other["id"] = json!("someone-else");
        let (status, _, error) = call(
            &h,
            Method::PUT,
            &format!("/v1/admin/suggestions/{id}"),
            Some(other),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error["code"], "VALIDATION_FAILED");
        assert_eq!(reading_config(&h).await, before);
    });
}

#[test]
fn put_to_an_unknown_id_is_404() {
    common::block_on(async {
        let h = harness().await;
        let body = json!({"id": "zz-nope", "category": null, "text": "Q", "sort_order": 1});
        let (status, _, error) = call(
            &h,
            Method::PUT,
            "/v1/admin/suggestions/zz-nope",
            Some(body),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(error["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn put_to_an_unknown_category_is_400_invalid_reference_and_unchanged() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();
        let mut moved = saved.clone();
        moved["category"] = json!("zz_nope");
        let (status, _, error) = call(
            &h,
            Method::PUT,
            &format!("/v1/admin/suggestions/{id}"),
            Some(moved),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(error["code"], "INVALID_REFERENCE");
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn delete_returns_204_audits_and_removes_the_record() {
    common::block_on(async {
        let h = harness().await;
        let saved = create(&h, Value::Null).await;
        let id = saved["id"].as_str().unwrap().to_string();
        let (status, headers, _) = call(
            &h,
            Method::DELETE,
            &format!("/v1/admin/suggestions/{id}"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        common::assert_no_store(&headers);
        let audits = master_audits(&h);
        let last = audits.last().unwrap();
        assert_eq!(last.event_type, "master_data.suggestion.delete");
        assert_eq!(last.target_id.as_deref(), Some(id.as_str()));
        let config = reading_config(&h).await;
        assert!(find(&config["suggestions"], "id", &id).is_none());
    });
}

#[test]
fn delete_of_an_unknown_id_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let (status, _, error) =
            call(&h, Method::DELETE, "/v1/admin/suggestions/zz-nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(error["code"], "NOT_FOUND");
        assert!(master_audits(&h).is_empty());
    });
}
```

### File: `admin/tests/d1_write/taxonomy/suggestions.rs` (new)
```rust
use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::suggestions::{
    create_suggestion_stmts, delete_suggestion_stmts, update_suggestion_stmts,
};
use backend_admin::master_data::model::SuggestionRecord;

fn suggestion(id: &str, category: Option<&str>) -> SuggestionRecord {
    SuggestionRecord {
        id: id.to_string(),
        category: category.map(ToString::to_string),
        text: "A question".to_string(),
        sort_order: 40,
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_writes_the_row_and_one_audit_row() {
    let db = seeded_db("tax_sug_create");
    let id = "3f2b8c1e-5d4a-4c1b-9e7a-0a1b2c3d4e5f";
    run_stmts(&db, &create_suggestion_stmts(&ctx(), &suggestion(id, Some("work")), "audit-1"))
        .expect("create applies");
    let rows = db.query(&format!(
        "SELECT category, text, sort_order FROM suggestions WHERE id = '{id}'"
    ));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["category"], "work");
    assert_eq!(rows[0]["sort_order"], 40);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.suggestion.create");
    assert_eq!(audit[0]["target_id"], id);
    assert_eq!(
        audit[0]["metadata_json"],
        format!(
            r#"{{"entity":"suggestion","key":"{id}","action":"create","changed_fields":["category","sort_order","text"]}}"#
        )
        .as_str()
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_a_missing_category_fails_the_foreign_key_and_rolls_back() {
    let db = seeded_db("tax_sug_fk");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(&db, &create_suggestion_stmts(&ctx(), &suggestion("new-1", Some("nope")), "audit-1"))
        .expect_err("missing category must fail");
    assert!(err.contains("FOREIGN KEY constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_a_null_category_stores_null() {
    let db = seeded_db("tax_sug_null");
    run_stmts(&db, &create_suggestion_stmts(&ctx(), &suggestion("new-1", None), "audit-1"))
        .expect("create applies");
    let rows = db.query("SELECT category FROM suggestions WHERE id = 'new-1'");
    assert!(rows[0]["category"].is_null());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn create_with_an_existing_id_is_rejected_and_rolls_back() {
    let db = seeded_db("tax_sug_duplicate");
    let before = db.snapshot(&MASTER_TABLES);
    let err = run_stmts(&db, &create_suggestion_stmts(&ctx(), &suggestion("work-1", Some("work")), "audit-1"))
        .expect_err("duplicate id must fail");
    assert!(err.contains("UNIQUE constraint failed"), "got: {err}");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_changes_the_row_and_audits_the_changed_fields() {
    let db = seeded_db("tax_sug_update");
    run_stmts(
        &db,
        &update_suggestion_stmts(&ctx(), &suggestion("work-1", Some("money")), vec!["category".to_string(), "sort_order".to_string(), "text".to_string()], "audit-1"),
    )
    .expect("update applies");
    let rows = db.query("SELECT category, text, sort_order FROM suggestions WHERE id = 'work-1'");
    assert_eq!(rows[0]["category"], "money");
    assert_eq!(rows[0]["text"], "A question");
    assert_eq!(rows[0]["sort_order"], 40);
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.suggestion.update");
    assert_eq!(audit[0]["target_id"], "work-1");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn update_of_a_missing_id_writes_nothing() {
    let db = seeded_db("tax_sug_update_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &update_suggestion_stmts(&ctx(), &suggestion("nope", None), vec!["text".to_string()], "audit-1"))
        .expect("an update that matches no row is not an SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_removes_the_row_and_writes_one_audit_row() {
    let db = seeded_db("tax_sug_delete");
    run_stmts(&db, &delete_suggestion_stmts(&ctx(), "work-1", "audit-1")).expect("delete applies");
    assert!(db
        .query("SELECT 1 AS n FROM suggestions WHERE id = 'work-1'")
        .is_empty());
    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0]["event_type"], "master_data.suggestion.delete");
    assert_eq!(audit[0]["target_id"], "work-1");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn delete_of_a_missing_id_writes_no_audit_row() {
    let db = seeded_db("tax_sug_delete_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &delete_suggestion_stmts(&ctx(), "nope", "audit-1")).expect("no SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_failing_audit_insert_rolls_back_the_create() {
    let db = seeded_db("tax_sug_create_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    assert!(run_stmts(&db, &create_suggestion_stmts(&ctx(), &suggestion("new-1", None), "audit-1")).is_err());
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
}
```

### File: `admin/src/adapters/d1_master_data/suggestions.rs` (step 1 of 2: KEEP p1's file as it is (header, imports and its three stubs) and APPEND this test module at the very end)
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

    fn record() -> SuggestionRecord {
        SuggestionRecord {
            id: "work-1".to_string(),
            category: None,
            text: "Question".to_string(),
            sort_order: 10,
        }
    }

    #[test]
    fn create_suggestion_stmts_bind_the_id_first_and_a_null_category_as_null() {
        let stmts = create_suggestion_stmts(&ctx(), &record(), "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("INSERT INTO suggestions"));
        assert!(matches!(&stmts[0].params[0], SqlParam::Text(t) if t == "work-1"));
        assert!(matches!(stmts[0].params[1], SqlParam::Null));
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"suggestion","key":"work-1","action":"create","changed_fields":["category","sort_order","text"]}"#
        ));
    }

    #[test]
    fn update_suggestion_stmts_have_the_update_then_the_anchored_audit_row() {
        let stmts = update_suggestion_stmts(&ctx(), &record(), vec!["text".to_string()], "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("UPDATE suggestions SET"));
        assert!(matches!(
            &stmts[1].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"suggestion","key":"work-1","action":"update","changed_fields":["text"]}"#
        ));
    }

    #[test]
    fn delete_suggestion_stmts_run_the_delete_then_the_anchored_audit_row() {
        let stmts = delete_suggestion_stmts(&ctx(), "x", "audit-1");
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].sql.starts_with("DELETE FROM suggestions"));
        assert_eq!(stmts[1].sql, AUDIT_AFTER_MAIN_SQL);
    }
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib suggestions
cargo test -p backend-admin --test d1_write taxonomy::suggestions --no-run
cargo test -p backend-admin --test spec_002b taxonomy::suggestions
```
Expected: the first FAILS to compile with `error[E0425]: cannot find function create_suggestion_stmts in this scope` (also `update_suggestion_stmts`, `delete_suggestion_stmts`) and `error[E0433]: failed to resolve: use of undeclared type SqlParam` (the tests use it, the production block imports it). The lib itself compiles (p1's stubs stay), so the third command can run. The second FAILS to compile with `error[E0432]: unresolved import backend_admin::adapters::d1_master_data::suggestions::create_suggestion_stmts`. The third runs and reports **10 failed, 2 passed**: `put_to_an_unknown_id_is_404` and `delete_of_an_unknown_id_is_404_and_writes_nothing` pass by accident because the unrouted paths answer 404 `NOT_FOUND`.

## 5. Implementation

### File: `admin/src/adapters/d1_master_data/suggestions.rs` (step 2 of 2: REPLACE EVERYTHING above the `#[cfg(test)] mod tests` block (p1's header comment, imports and the three stubs) with this block)
```rust
//! D1 statements and store functions for suggested questions. The server assigns a UUIDv4 id on create; seeded ids (`love-1`) and generated ids share the table (SPEC-002b p2).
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
use crate::master_data::model::{SuggestionCreate, SuggestionRecord};
use crate::master_data::write::{
    all_fields, audit_stmt, changed_fields, new_audit_id, Action, AuditSpec, Entity, WriteCtx,
};
use uuid::Uuid;

const INSERT_SUGGESTION_SQL: &str =
    r#"INSERT INTO suggestions (id, category, text, sort_order) VALUES (?1, ?2, ?3, ?4)"#;
const UPDATE_SUGGESTION_SQL: &str =
    r#"UPDATE suggestions SET category = ?2, text = ?3, sort_order = ?4 WHERE id = ?1"#;
const DELETE_SUGGESTION_SQL: &str = r#"DELETE FROM suggestions WHERE id = ?1"#;

fn record_params(body: &SuggestionRecord) -> Vec<SqlParam> {
    vec![
        SqlParam::Text(body.id.clone()),
        SqlParam::opt_text(body.category.as_deref()),
        SqlParam::Text(body.text.clone()),
        SqlParam::Int(body.sort_order),
    ]
}

pub fn create_suggestion_stmts(ctx: &WriteCtx, body: &SuggestionRecord, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Suggestion,
        action: Action::Create,
        key: body.id.clone(),
        changed_fields: all_fields(body, &["id"]),
    };
    vec![
        SqlStmt::new(INSERT_SUGGESTION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn update_suggestion_stmts(
    ctx: &WriteCtx,
    body: &SuggestionRecord,
    changed_fields: Vec<String>,
    audit_id: &str,
) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Suggestion,
        action: Action::Update,
        key: body.id.clone(),
        changed_fields,
    };
    vec![
        SqlStmt::new(UPDATE_SUGGESTION_SQL, record_params(body)),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub fn delete_suggestion_stmts(ctx: &WriteCtx, id: &str, audit_id: &str) -> Vec<SqlStmt> {
    let spec = AuditSpec {
        entity: Entity::Suggestion,
        action: Action::Delete,
        key: id.to_string(),
        changed_fields: Vec::new(),
    };
    vec![
        SqlStmt::new(DELETE_SUGGESTION_SQL, vec![SqlParam::Text(id.to_string())]),
        audit_stmt(ctx, &spec, audit_id),
    ]
}

pub async fn create_suggestion(
    db: &D1MasterData,
    ctx: &WriteCtx,
    body: SuggestionCreate,
) -> Result<SuggestionRecord, AppError> {
    let record = SuggestionRecord {
        id: Uuid::new_v4().to_string(),
        category: body.category,
        text: body.text,
        sort_order: body.sort_order,
    };
    let audit_id = new_audit_id();
    let stmts = create_suggestion_stmts(ctx, &record, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(record)
    } else {
        Err(AppError::internal("create suggestion was not applied"))
    }
}

pub async fn update_suggestion(
    db: &D1MasterData,
    ctx: &WriteCtx,
    id: &str,
    body: SuggestionRecord,
) -> Result<SuggestionRecord, AppError> {
    if id != body.id {
        return Err(AppError::validation_failed(
            "Path id and body id differ.",
        ));
    }
    let config = read::admin_reading_config(db).await?;
    let Some(stored) = config.suggestions.iter().find(|r| r.id == id) else {
        return Err(AppError::not_found("Suggestion not found."));
    };
    let fields = changed_fields(stored, &body, &[]);
    let audit_id = new_audit_id();
    let stmts = update_suggestion_stmts(ctx, &body, fields, &audit_id);
    if db.run_guarded(WriteKind::Upsert, &audit_id, stmts).await? {
        Ok(body)
    } else {
        Err(AppError::not_found("Suggestion not found."))
    }
}

pub async fn delete_suggestion(db: &D1MasterData, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = delete_suggestion_stmts(ctx, id, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        Ok(())
    } else {
        Err(AppError::not_found("Suggestion not found."))
    }
}
```

### File: `admin/src/adapters/memory_master_data/suggestions.rs` (replace the whole file)
```rust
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
        return Err(AppError::validation_failed(
            "Path id and body id differ.",
        ));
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

pub fn delete_suggestion(store: &MemoryMasterData, ctx: &WriteCtx, id: &str) -> Result<(), AppError> {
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
```

### File: `admin/src/master_data/routes/suggestions.rs` (replace the whole file)
```rust
//! Suggestion writes (SPEC-002b p2). POST takes `SuggestionCreate` (no id), PUT takes the full
//! `SuggestionRecord` whose id must equal the path id.

use super::write_ctx;
use crate::error::AppError;
use crate::master_data::extract::MasterJson;
use crate::master_data::model::{SuggestionCreate, SuggestionRecord};
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{post, put};
use axum::{Extension, Json, Router};

async fn create_suggestion(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    MasterJson(body): MasterJson<SuggestionCreate>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.create_suggestion(&ctx, body).await {
        Ok(saved) => (StatusCode::CREATED, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn update_suggestion(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(id): Path<String>,
    MasterJson(body): MasterJson<SuggestionRecord>,
) -> Response {
    if body.id != id {
        return AppError::validation_failed("Path id and body id differ.")
            .into_response_with_request_id(&req_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.update_suggestion(&ctx, &id, body).await {
        Ok(saved) => (StatusCode::OK, Json(saved)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn delete_suggestion(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(id): Path<String>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.delete_suggestion(&ctx, &id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/suggestions", post(create_suggestion))
        .route(
            "/v1/admin/suggestions/{id}",
            put(update_suggestion).delete(delete_suggestion),
        )
}
```

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --lib suggestions
cargo test -p backend-admin --test spec_002b taxonomy::suggestions
cargo test -p backend-admin --test d1_write taxonomy::suggestions -- --ignored --test-threads=1
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make check
! grep -rn "allow(" admin/src/adapters/d1_master_data/suggestions.rs admin/src/adapters/memory_master_data/suggestions.rs admin/src/master_data/routes/suggestions.rs
```
Expected: `3 passed` (`--lib suggestions`), `12 passed` (`spec_002b taxonomy::suggestions`), `9 passed` (D1 run). fmt, clippy and `make check` are clean, the grep prints nothing.
