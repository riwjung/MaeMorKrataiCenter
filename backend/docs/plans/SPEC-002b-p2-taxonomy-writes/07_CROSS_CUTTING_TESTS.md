---
model: sonnet
effort: medium
reason: "Test-only task with complete code; behavior exists from tasks 02 to 06, so red is shown by two exact mutations."
---

# Task 07: Cross-cutting taxonomy tests (auth matrix, 405/404, 413, atomicity, round trip, statement budget)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```
Precondition: tasks 02 to 06 are done. This task adds no production code; its tests cover behavior that already exists, so the red step is two mutations of production code (section 4).

## 1. Action Items
- [ ] Edit `admin/tests/spec_002b/taxonomy.rs` (new `mod cross_cutting;`) and create `admin/tests/spec_002b/taxonomy/cross_cutting.rs`
- [ ] Edit `admin/tests/d1_write/taxonomy.rs` (`mod cross_cutting;`) and create `admin/tests/d1_write/taxonomy/cross_cutting.rs`
- [ ] Mutation red, revert, green, standards check

## 2. Harness

### File: `admin/tests/spec_002b/taxonomy.rs` (replace the module declarations)
The harness of task 02 already has `call_as`; the `MemoryMasterData` fault hooks are reached through `h.store.master_data` (the harness has no separate `mem` field, it would be dead code until this task). Replace the module declarations at the top of the file with:
```rust
mod categories;
mod cross_cutting;
mod positions;
mod situations;
mod suggestions;
```

### File: `admin/tests/d1_write/taxonomy.rs` (replace the module declarations)
```rust
mod categories;
mod cross_cutting;
mod positions;
mod situations;
mod suggestions;
```

## 3. Tests

### File: `admin/tests/spec_002b/taxonomy/cross_cutting.rs` (new)
```rust
use super::{call, call_as, find, harness, master_audits, reading_config, Harness};
use crate::common;
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

async fn post_ok(h: &Harness, path: &str, body: Value) -> Value {
    let (status, _, saved) = call(h, Method::POST, path, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "POST {path}");
    saved
}

/// Creates one record of every taxonomy entity and returns the suggestion id.
async fn seed(h: &Harness) -> String {
    let category = json!({"key": "zz_cat", "label": "Play", "icon": "P", "hint": "Hint", "sort_order": 50});
    post_ok(h, "/v1/admin/categories", category).await;
    let situation = json!({"key": "zz_sit", "category": null, "label": "Job", "sort_order": 10});
    post_ok(h, "/v1/admin/situations", situation).await;
    let suggestion = json!({"category": null, "text": "Question", "sort_order": 10});
    let saved = post_ok(h, "/v1/admin/suggestions", suggestion).await;
    let position = json!({"key": "zz_pos", "label": "Before", "sort_order": 5});
    post_ok(h, "/v1/admin/positions", position).await;
    saved["id"].as_str().unwrap().to_string()
}

/// One valid write per operation (12 in total); the item paths name the records made by `seed`.
fn write_requests(sug_id: &str) -> Vec<(Method, String, Option<Value>)> {
    vec![
        (
            Method::POST,
            "/v1/admin/categories".to_string(),
            Some(json!({"key": "zz_new", "label": "New", "icon": "N", "hint": "Hint", "sort_order": 1})),
        ),
        (
            Method::PUT,
            "/v1/admin/categories/zz_cat".to_string(),
            Some(json!({"key": "zz_cat", "label": "Changed", "icon": "P", "hint": "Hint", "sort_order": 50})),
        ),
        (Method::DELETE, "/v1/admin/categories/zz_cat".to_string(), None),
        (
            Method::POST,
            "/v1/admin/situations".to_string(),
            Some(json!({"key": "zz_new", "category": null, "label": "New", "sort_order": 1})),
        ),
        (
            Method::PUT,
            "/v1/admin/situations/zz_sit".to_string(),
            Some(json!({"key": "zz_sit", "category": null, "label": "Changed", "sort_order": 10})),
        ),
        (Method::DELETE, "/v1/admin/situations/zz_sit".to_string(), None),
        (
            Method::POST,
            "/v1/admin/suggestions".to_string(),
            Some(json!({"category": null, "text": "New", "sort_order": 1})),
        ),
        (
            Method::PUT,
            format!("/v1/admin/suggestions/{sug_id}"),
            Some(json!({"id": sug_id, "category": null, "text": "Changed", "sort_order": 10})),
        ),
        (Method::DELETE, format!("/v1/admin/suggestions/{sug_id}"), None),
        (
            Method::POST,
            "/v1/admin/positions".to_string(),
            Some(json!({"key": "zz_new", "label": "New", "sort_order": 1})),
        ),
        (
            Method::PUT,
            "/v1/admin/positions/zz_pos".to_string(),
            Some(json!({"key": "zz_pos", "label": "Changed", "sort_order": 5})),
        ),
        (Method::DELETE, "/v1/admin/positions/zz_pos".to_string(), None),
    ]
}

#[test]
fn every_write_route_rejects_missing_user_and_inactive_tokens_without_changes() {
    common::block_on(async {
        let h = harness().await;
        let id = seed(&h).await;
        let user = h.app.user_token();
        let inactive = h.app.inactive_admin_token();
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();

        for (method, path, body) in write_requests(&id) {
            let (status, _, error) =
                call_as(&h, method.clone(), &path, None, body.clone()).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
            assert_eq!(error["code"], "UNAUTHORIZED");

            let (status, _, error) =
                call_as(&h, method.clone(), &path, Some(user.as_str()), body.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(error["code"], "FORBIDDEN");

            let (status, _, error) =
                call_as(&h, method.clone(), &path, Some(inactive.as_str()), body.clone()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_eq!(error["code"], "FORBIDDEN");
        }
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn unsupported_methods_on_write_paths_are_405_and_unknown_paths_are_404() {
    common::block_on(async {
        let h = harness().await;
        for collection in [
            "/v1/admin/categories",
            "/v1/admin/situations",
            "/v1/admin/suggestions",
            "/v1/admin/positions",
        ] {
            for method in [Method::GET, Method::PUT, Method::DELETE] {
                let (status, headers, error) =
                    call(&h, method.clone(), collection, None).await;
                assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {collection}");
                assert_eq!(error["code"], "METHOD_NOT_ALLOWED");
                common::assert_no_store(&headers);
                let allow = headers
                    .get("allow")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                assert!(allow.contains("POST"), "Allow for {collection}: {allow}");
            }
            let item = format!("{collection}/zz_item");
            for method in [Method::GET, Method::POST] {
                let (status, headers, error) = call(&h, method.clone(), &item, None).await;
                assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {item}");
                assert_eq!(error["code"], "METHOD_NOT_ALLOWED");
                let allow = headers
                    .get("allow")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                assert!(
                    allow.contains("PUT") && allow.contains("DELETE"),
                    "Allow for {item}: {allow}"
                );
            }
            let (status, _, error) =
                call(&h, Method::POST, &format!("{item}/extra"), None).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
            assert_eq!(error["code"], "NOT_FOUND");
        }
    });
}

#[test]
fn an_oversized_body_is_413_and_changes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let body = json!({
            "key": "zz_big",
            "label": "x".repeat(65_537),
            "icon": "i",
            "hint": "h",
            "sort_order": 1
        });
        let (status, _, error) =
            call(&h, Method::POST, "/v1/admin/categories", Some(body)).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(error["code"], "PAYLOAD_TOO_LARGE");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}

#[test]
fn scenario_25_a_failed_audit_insert_or_an_outage_is_503_and_changes_nothing_for_every_write() {
    common::block_on(async {
        let h = harness().await;
        let id = seed(&h).await;
        let before = reading_config(&h).await;
        let audits_before = master_audits(&h).len();

        h.store.master_data.fail_audit.store(true, Ordering::SeqCst);
        for (method, path, body) in write_requests(&id) {
            let (status, headers, error) = call(&h, method.clone(), &path, body).await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method} {path}");
            assert_eq!(error["code"], "SERVICE_UNAVAILABLE");
            common::assert_no_store(&headers);
        }
        h.store.master_data.fail_audit.store(false, Ordering::SeqCst);
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);

        h.store.master_data.db_down.store(true, Ordering::SeqCst);
        for (method, path, body) in write_requests(&id) {
            let (status, _, error) = call(&h, method.clone(), &path, body).await;
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method} {path}");
            assert_eq!(error["code"], "SERVICE_UNAVAILABLE");
        }
        h.store.master_data.db_down.store(false, Ordering::SeqCst);
        assert_eq!(reading_config(&h).await, before);
        assert_eq!(master_audits(&h).len(), audits_before);
    });
}

#[test]
fn records_read_from_the_admin_get_can_be_put_back_unchanged_for_every_taxonomy_entity() {
    common::block_on(async {
        let h = harness().await;
        let id = seed(&h).await;
        let config = reading_config(&h).await;
        let targets = [
            ("categories", "key", "zz_cat".to_string(), "/v1/admin/categories/zz_cat".to_string()),
            ("situations", "key", "zz_sit".to_string(), "/v1/admin/situations/zz_sit".to_string()),
            ("suggestions", "id", id.clone(), format!("/v1/admin/suggestions/{id}")),
            ("positions", "key", "zz_pos".to_string(), "/v1/admin/positions/zz_pos".to_string()),
        ];
        let audits_before = master_audits(&h).len();
        for (list, field, value, path) in &targets {
            let record = find(&config[*list], field, value).unwrap().clone();
            let (status, _, body) =
                call(&h, Method::PUT, path, Some(record.clone())).await;
            assert_eq!(status, StatusCode::OK, "PUT {path}");
            assert_eq!(body, record);
        }
        assert_eq!(reading_config(&h).await, config);
        let audits = master_audits(&h);
        assert_eq!(audits.len(), audits_before + 4);
        for audit in &audits[audits_before..] {
            assert!(
                audit.metadata_json.ends_with(r#""changed_fields":[]}"#),
                "metadata: {}",
                audit.metadata_json
            );
        }
    });
}
```

### File: `admin/tests/d1_write/taxonomy/cross_cutting.rs` (new)
```rust
use super::ctx;
use crate::support::{audit_rows, force_audit_failure, run_stmts, seeded_db, MASTER_TABLES};
use backend_admin::adapters::d1_master_data::categories::{
    create_category_stmts, delete_category_stmts, update_category_stmts,
};
use backend_admin::adapters::d1_master_data::positions::{
    create_position_stmts, delete_position_stmts, update_position_stmts,
};
use backend_admin::adapters::d1_master_data::situations::{
    create_situation_stmts, delete_situation_stmts, update_situation_stmts,
};
use backend_admin::adapters::d1_master_data::stmt::SqlStmt;
use backend_admin::adapters::d1_master_data::suggestions::{
    create_suggestion_stmts, delete_suggestion_stmts, update_suggestion_stmts,
};
use backend_admin::master_data::model::{
    CategoryWrite, PositionWrite, SituationWrite, SuggestionRecord,
};

fn category(key: &str) -> CategoryWrite {
    CategoryWrite {
        key: key.to_string(),
        label: "Changed".to_string(),
        icon: "C".to_string(),
        hint: "Hint".to_string(),
        sort_order: 60,
    }
}

fn situation(key: &str) -> SituationWrite {
    SituationWrite {
        key: key.to_string(),
        category: Some("work".to_string()),
        label: "Changed".to_string(),
        sort_order: 60,
    }
}

fn suggestion(id: &str) -> SuggestionRecord {
    SuggestionRecord {
        id: id.to_string(),
        category: None,
        text: "Changed".to_string(),
        sort_order: 60,
    }
}

fn position(key: &str) -> PositionWrite {
    PositionWrite {
        key: key.to_string(),
        label: "Changed".to_string(),
        sort_order: 60,
    }
}

/// Every taxonomy write, aimed at records that exist in the seed (or are new for creates).
fn all_writes() -> Vec<(&'static str, Vec<SqlStmt>)> {
    let ctx = ctx();
    vec![
        ("create category", create_category_stmts(&ctx, &category("play"), "audit-1")),
        ("update category", update_category_stmts(&ctx, &category("work"), vec!["label".to_string()], "audit-1")),
        ("delete category", delete_category_stmts(&ctx, "work", "audit-1")),
        ("create situation", create_situation_stmts(&ctx, &situation("side_job"), "audit-1")),
        ("update situation", update_situation_stmts(&ctx, &situation("current_job"), vec!["label".to_string()], "audit-1")),
        ("delete situation", delete_situation_stmts(&ctx, "current_job", "audit-1")),
        ("create suggestion", create_suggestion_stmts(&ctx, &suggestion("new-1"), "audit-1")),
        ("update suggestion", update_suggestion_stmts(&ctx, &suggestion("work-1"), vec!["text".to_string()], "audit-1")),
        ("delete suggestion", delete_suggestion_stmts(&ctx, "work-1", "audit-1")),
        ("create position", create_position_stmts(&ctx, &position("earlier"), "audit-1")),
        ("update position", update_position_stmts(&ctx, &position("past"), vec!["label".to_string()], "audit-1")),
        ("delete position", delete_position_stmts(&ctx, "past", "audit-1")),
    ]
}

#[test]
fn statement_budget_of_every_taxonomy_write_stays_small() {
    for (name, stmts) in all_writes() {
        let expected = if name == "delete category" { 6 } else { 2 };
        assert_eq!(stmts.len(), expected, "{name}");
        assert!(stmts.len() <= 12, "{name}");
        for stmt in &stmts {
            assert!(!stmt.sql.is_empty(), "{name}");
            assert!(stmt.params.len() <= 6, "{name}");
        }
    }
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_25_a_failing_audit_insert_rolls_back_every_taxonomy_write() {
    let db = seeded_db("tax_cross_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    for (name, stmts) in all_writes() {
        assert!(
            run_stmts(&db, &stmts).is_err(),
            "{name}: the forced audit failure must fail the batch"
        );
    }
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}
```

## 4. Red (by mutation; the behavior already exists)
1. Run the new tests once; they pass:
   ```bash
   cargo test -p backend-admin --test spec_002b taxonomy::cross_cutting
   cargo test -p backend-admin --test d1_write taxonomy::cross_cutting
   ```
   Expected: `5 passed` for the first command; for the second `1 passed; 1 ignored`.
2. Mutation M1 (host). In `admin/src/master_data/routes/categories.rs` change `put(update_category).delete(delete_category),` to `put(update_category),`. Run `cargo test -p backend-admin --test spec_002b taxonomy::`. Expected: FAIL. `every_write_route_rejects_missing_user_and_inactive_tokens_without_changes` fails with `left: 405 right: 401` for `DELETE /v1/admin/categories/zz_cat`, `a_failed_audit_insert_or_an_outage_is_503_and_changes_nothing_for_every_write` fails with `left: 405 right: 503`, and the three D10 tests of task 06 fail. Revert the change (the compiler also warns that `delete_category` is unused while mutated; that is expected).
3. Mutation M2 (SQL). In `admin/src/adapters/d1_master_data/positions.rs`, in `update_position_stmts`, delete the line `audit_stmt(ctx, &spec, audit_id),`. Run `cargo test -p backend-admin --test d1_write taxonomy::cross_cutting` and `cargo test -p backend-admin --lib positions`. Expected: FAIL. `statement_budget_of_every_taxonomy_write_stays_small` fails with `update position` and `left: 1 right: 2`; the unit test `update_position_stmts_have_the_update_then_the_anchored_audit_row` fails with an index out of bounds panic. Revert the change.

## 5. Implementation
None. Task 07 adds tests and the two harness edits in section 2 only.

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --test spec_002b taxonomy::
cargo test -p backend-admin --test d1_write taxonomy:: -- --ignored --test-threads=1
cargo test -p backend-admin --test d1_write taxonomy::cross_cutting
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make check
make test-d1-write
```
Expected: `spec_002b taxonomy::` reports 49 passed (categories 10, situations 13, suggestions 12, positions 9, cross_cutting 5). The D1 run with `--ignored` reports 36 passed (categories 10, situations 9, suggestions 9, positions 7, cross_cutting 1). The plain `taxonomy::cross_cutting` run reports `1 passed; 1 ignored`. `make test-d1-write` passes in full (p1 tests included). fmt, clippy and `make check` are clean.
