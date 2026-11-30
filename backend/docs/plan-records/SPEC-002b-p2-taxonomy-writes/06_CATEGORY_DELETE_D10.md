---
model: sonnet
effort: medium
reason: "Complete code supplied; one set-based SQL batch with exact audit-row expectations, written out as constants and tests."
---

# Task 06: Category delete with D10 (DELETE, one audit row per moved item)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```
Precondition: tasks 02 to 05 are done (the host test creates situations and suggestions through their routes).

Battleground: `docs/battlegrounds/SPEC-002b-p2-taxonomy-writes/06-category-delete-batch/debate.md` (set-based batch won).

## 1. Action Items
- [ ] Append three tests to `admin/tests/spec_002b/taxonomy/categories.rs` and five to `admin/tests/d1_write/taxonomy/categories.rs`; add one unit test to the test module of `admin/src/adapters/d1_master_data/categories.rs`
- [ ] Edit `admin/src/adapters/d1_master_data/categories.rs` (constants, `delete_category_stmts`; REPLACE p1's `delete_category` stub, kept by task 02, with the real function; remove the now unused `not_implemented` import)
- [ ] Edit `admin/src/adapters/memory_master_data/categories.rs` (REPLACE p1's `delete_category` stub, kept by task 02, with the real function; remove the now unused `not_implemented` import)
- [ ] Edit `admin/src/master_data/routes/categories.rs` (DELETE route)
- [ ] Red, implement, green, standards check

Statement budget (worst case, independent of the number of moved items): auth 2 plus 6 statements = 8. Statements, in order: audit rows for moved situations, audit rows for moved suggestions, `UPDATE situations`, `UPDATE suggestions`, `DELETE FROM categories` (the main statement, index 4), the category's own audit row from p1's `audit_stmt` (`WHERE changes() = 1`). `run_guarded` appends the applied probe (a seventh statement, so auth 2 + 7 = 9); `Ok(false)` is 404. Foreign keys have no delete action, so the two `UPDATE`s must run before the `DELETE`. The Worker binds integers as REAL, so `created_at` arrives as `1700000000.0`; the `INTEGER` column affinity of `audit_events.created_at` stores it as an integer, and the SQL does not compare or emit any bound integer.

## 2. Harness

### File: `admin/tests/spec_002b/taxonomy/categories.rs` (exact diff, first lines)
```diff
-use super::{call, find, harness, master_audits, reading_config};
+use super::{call, find, harness, master_audits, reading_config, Harness};
```
And add this helper directly after the `category` function:
```rust
async fn post_ok(h: &Harness, path: &str, body: Value) -> Value {
    let (status, _, saved) = call(h, Method::POST, path, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "POST {path}");
    saved
}
```

## 3. Tests

### File: `admin/tests/spec_002b/taxonomy/categories.rs` (append at the end)
```rust
#[test]
fn scenario_21_delete_work_moves_items_to_uncategorized_and_audits_each_moved_item() {
    common::block_on(async {
        let h = harness().await;
        post_ok(&h, "/v1/admin/categories", category("zz_work")).await;
        post_ok(&h, "/v1/admin/categories", category("zz_keep")).await;
        for (key, order) in [("zz_s1", 30), ("zz_s2", 10), ("zz_s3", 20)] {
            let body = json!({"key": key, "category": "zz_work", "label": "Job", "sort_order": order});
            post_ok(&h, "/v1/admin/situations", body).await;
        }
        let kept = json!({"key": "zz_kept", "category": "zz_keep", "label": "Job", "sort_order": 10});
        post_ok(&h, "/v1/admin/situations", kept).await;
        let mut suggestion_ids = Vec::new();
        for order in [30, 10, 20] {
            let body = json!({"category": "zz_work", "text": "Q", "sort_order": order});
            let saved = post_ok(&h, "/v1/admin/suggestions", body).await;
            suggestion_ids.push((order, saved["id"].as_str().unwrap().to_string()));
        }
        suggestion_ids.sort();
        let audits_before = master_audits(&h).len();

        let (status, headers, _) =
            call(&h, Method::DELETE, "/v1/admin/categories/zz_work", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        common::assert_no_store(&headers);

        let config = reading_config(&h).await;
        assert!(find(&config["categories"], "key", "zz_work").is_none());
        for key in ["zz_s1", "zz_s2", "zz_s3"] {
            let moved = find(&config["situations"], "key", key).unwrap();
            assert_eq!(moved["category"], Value::Null);
        }
        let untouched = find(&config["situations"], "key", "zz_kept").unwrap();
        assert_eq!(untouched["category"], "zz_keep");
        for (_, id) in &suggestion_ids {
            let moved = find(&config["suggestions"], "id", id).unwrap();
            assert_eq!(moved["category"], Value::Null);
        }

        let audits = master_audits(&h);
        let written: Vec<(String, String)> = audits[audits_before..]
            .iter()
            .map(|e| (e.event_type.clone(), e.target_id.clone().unwrap()))
            .collect();
        let mut expected: Vec<(String, String)> = ["zz_s2", "zz_s3", "zz_s1"]
            .iter()
            .map(|key| ("master_data.situation.update".to_string(), key.to_string()))
            .collect();
        expected.extend(
            suggestion_ids
                .iter()
                .map(|(_, id)| ("master_data.suggestion.update".to_string(), id.clone())),
        );
        expected.push(("master_data.category.delete".to_string(), "zz_work".to_string()));
        assert_eq!(written, expected);
        assert_eq!(
            audits[audits_before].metadata_json,
            r#"{"entity":"situation","key":"zz_s2","action":"update","changed_fields":["category"]}"#
        );
        assert_eq!(
            audits.last().unwrap().metadata_json,
            r#"{"entity":"category","key":"zz_work","action":"delete","changed_fields":[]}"#
        );
    });
}

#[test]
fn delete_of_a_category_without_items_writes_one_audit_row() {
    common::block_on(async {
        let h = harness().await;
        post_ok(&h, "/v1/admin/categories", category("zz_cat")).await;
        let audits_before = master_audits(&h).len();
        let (status, _, _) = call(&h, Method::DELETE, "/v1/admin/categories/zz_cat", None).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let audits = master_audits(&h);
        assert_eq!(audits.len(), audits_before + 1);
        assert_eq!(audits[audits_before].event_type, "master_data.category.delete");
    });
}

#[test]
fn scenario_18_delete_of_an_unknown_category_is_404_and_writes_nothing() {
    common::block_on(async {
        let h = harness().await;
        let before = reading_config(&h).await;
        let (status, _, body) =
            call(&h, Method::DELETE, "/v1/admin/categories/zz_nope", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "NOT_FOUND");
        assert_eq!(reading_config(&h).await, before);
        assert!(master_audits(&h).is_empty());
    });
}
```

### File: `admin/tests/d1_write/taxonomy/categories.rs` (exact diff of the imports, then append the tests)
```diff
 use backend_admin::adapters::d1_master_data::categories::{
-    create_category_stmts, update_category_stmts,
+    create_category_stmts, delete_category_stmts, update_category_stmts,
 };
 use backend_admin::master_data::model::CategoryWrite;
+use backend_admin::master_data::write::{Action, AuditSpec, Entity};
+use std::collections::HashSet;
```
```rust
fn assert_uuid_shaped(id: &str) {
    let bytes = id.as_bytes();
    assert_eq!(bytes.len(), 36, "id: {id}");
    for index in [8, 13, 18, 23] {
        assert_eq!(bytes[index], b'-', "id: {id}");
    }
    assert_eq!(bytes[14], b'4', "id: {id}");
    assert!(
        id.chars().all(|c| c == '-' || c.is_ascii_hexdigit()),
        "id: {id}"
    );
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_21_deleting_work_writes_seven_audit_rows_and_uncategorizes_its_items() {
    let db = seeded_db("tax_cat_delete_work");
    run_stmts(&db, &delete_category_stmts(&ctx(), "work", "audit-1")).expect("delete applies");

    assert!(db
        .query(r#"SELECT 1 AS n FROM categories WHERE "key" = 'work'"#)
        .is_empty());
    let uncategorized_situations = db.query("SELECT COUNT(*) AS n FROM situations WHERE category IS NULL");
    assert_eq!(uncategorized_situations[0]["n"], 3);
    let uncategorized_suggestions = db.query("SELECT COUNT(*) AS n FROM suggestions WHERE category IS NULL");
    assert_eq!(uncategorized_suggestions[0]["n"], 3);
    let money = db.query("SELECT COUNT(*) AS n FROM situations WHERE category = 'money'");
    assert_eq!(money[0]["n"], 3);

    let audit = audit_rows(&db);
    assert_eq!(audit.len(), 7);
    let targets = [
        "current_job",
        "job_seeking",
        "own_business",
        "work-1",
        "work-2",
        "work-3",
        "work",
    ];
    for (row, target) in audit.iter().zip(targets) {
        assert_eq!(row["target_id"], target);
        assert_eq!(row["actor_user_id"], "u-admin");
        assert_eq!(row["created_at"], 1_700_000_000);
    }
    for row in &audit[..3] {
        assert_eq!(row["event_type"], "master_data.situation.update");
    }
    for row in &audit[3..6] {
        assert_eq!(row["event_type"], "master_data.suggestion.update");
    }
    assert_eq!(audit[6]["event_type"], "master_data.category.delete");

    // The SQL-built metadata is byte-identical to the Rust-built metadata.
    for (row, target) in audit[..3].iter().zip(&targets[..3]) {
        let spec = AuditSpec {
            entity: Entity::Situation,
            action: Action::Update,
            key: (*target).to_string(),
            changed_fields: vec!["category".to_string()],
        };
        assert_eq!(row["metadata_json"], spec.metadata_json().to_string().as_str());
    }
    for (row, target) in audit[3..6].iter().zip(&targets[3..6]) {
        let spec = AuditSpec {
            entity: Entity::Suggestion,
            action: Action::Update,
            key: (*target).to_string(),
            changed_fields: vec!["category".to_string()],
        };
        assert_eq!(row["metadata_json"], spec.metadata_json().to_string().as_str());
    }
    let delete_spec = AuditSpec {
        entity: Entity::Category,
        action: Action::Delete,
        key: "work".to_string(),
        changed_fields: Vec::new(),
    };
    assert_eq!(
        audit[6]["metadata_json"],
        delete_spec.metadata_json().to_string().as_str()
    );

    let ids: HashSet<String> = audit
        .iter()
        .map(|row| row["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids.len(), 7, "audit ids must be distinct");
    // The six moved-item rows get `randomblob` UUIDs; the category's own row uses the passed id.
    for row in &audit[..6] {
        assert_uuid_shaped(row["id"].as_str().unwrap());
    }
    assert_eq!(audit[6]["id"], "audit-1");
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn scenario_22_deleting_love_moves_love_suggestions_and_keeps_love_statuses_and_texts() {
    let db = seeded_db("tax_cat_delete_love");
    let texts = ["love_statuses", "card_meanings", "card_details", "daily_love_texts"];
    let before = db.snapshot(&texts);
    run_stmts(&db, &delete_category_stmts(&ctx(), "love", "audit-1")).expect("delete applies");

    assert!(db
        .query(r#"SELECT 1 AS n FROM categories WHERE "key" = 'love'"#)
        .is_empty());
    let moved = db.query("SELECT id FROM suggestions WHERE category IS NULL ORDER BY id");
    let ids: Vec<&str> = moved.iter().map(|r| r["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["love-1", "love-2", "love-3"]);
    let situations = db.query("SELECT COUNT(*) AS n FROM situations WHERE category IS NULL");
    assert_eq!(situations[0]["n"], 0);
    assert_eq!(db.snapshot(&texts), before);

    let audit = audit_rows(&db);
    let targets: Vec<&str> = audit.iter().map(|r| r["target_id"].as_str().unwrap()).collect();
    assert_eq!(targets, ["love-1", "love-2", "love-3", "love"]);

    run_stmts(&db, &create_category_stmts(&ctx(), &category("love"), "audit-2")).expect("love can be created again");
    let again = db.query(r#"SELECT 1 AS n FROM categories WHERE "key" = 'love'"#);
    assert_eq!(again.len(), 1);
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn deleting_a_missing_category_writes_nothing() {
    let db = seeded_db("tax_cat_delete_missing");
    let before = db.snapshot(&MASTER_TABLES);
    run_stmts(&db, &delete_category_stmts(&ctx(), "nope", "audit-1")).expect("no SQL error");
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_failing_audit_insert_rolls_back_the_whole_delete() {
    let db = seeded_db("tax_cat_delete_atomic");
    let before = db.snapshot(&MASTER_TABLES);
    force_audit_failure(&db);
    assert!(run_stmts(&db, &delete_category_stmts(&ctx(), "work", "audit-1")).is_err());
    assert_eq!(db.snapshot(&MASTER_TABLES), before);
    assert!(audit_rows(&db).is_empty());
}

#[test]
#[ignore = "needs npx wrangler and local D1; run with make test-d1-write"]
fn a_plain_delete_of_a_referenced_category_violates_the_foreign_key() {
    let db = seeded_db("tax_cat_delete_fk");
    db.assert_rejected(
        r#"DELETE FROM categories WHERE "key" = 'work'"#,
        "FOREIGN KEY constraint failed",
    );
}
```

### File: `admin/src/adapters/d1_master_data/categories.rs` (add to the existing `mod tests`, after the last test; the module already imports `AUDIT_AFTER_MAIN_SQL` from task 02)
```rust
    #[test]
    fn delete_category_stmts_run_the_moves_before_the_anchored_delete_in_six_statements() {
        let stmts = delete_category_stmts(&ctx(), "work", "audit-1");
        assert_eq!(stmts.len(), 6);
        assert!(stmts[0].sql.contains("'master_data.situation.update'"));
        assert!(stmts[0].sql.contains("FROM situations s WHERE s.category = ?3"));
        assert!(stmts[1].sql.contains("'master_data.suggestion.update'"));
        assert!(stmts[1].sql.contains("FROM suggestions s WHERE s.category = ?3"));
        assert!(stmts[2].sql.starts_with("UPDATE situations SET category = NULL"));
        assert!(stmts[3].sql.starts_with("UPDATE suggestions SET category = NULL"));
        assert!(stmts[4].sql.starts_with("DELETE FROM categories"));
        assert_eq!(stmts[5].sql, AUDIT_AFTER_MAIN_SQL);
        let counts: Vec<usize> = stmts.iter().map(|s| s.params.len()).collect();
        assert_eq!(counts, vec![3, 3, 1, 1, 1, 6]);
        assert!(matches!(
            &stmts[5].params[4],
            SqlParam::Text(t) if t == r#"{"entity":"category","key":"work","action":"delete","changed_fields":[]}"#
        ));
    }
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --lib categories
cargo test -p backend-admin --test d1_write taxonomy::categories --no-run
cargo test -p backend-admin --test spec_002b taxonomy::categories
```
Expected: the first FAILS to compile with `error[E0425]: cannot find function delete_category_stmts in this scope` . The second FAILS to compile with `error[E0432]: unresolved import backend_admin::adapters::d1_master_data::categories::delete_category_stmts`. The third runs and reports **3 failed, 7 passed**: the three new tests fail because `DELETE /v1/admin/categories/{key}` answers 405 `METHOD_NOT_ALLOWED` (the path exists with PUT only), and the seven tests from task 02 still pass.

## 5. Implementation

### File: `admin/src/adapters/d1_master_data/categories.rs` (edit 1 of 3: add after the `UPDATE_CATEGORY_SQL` constant)
```rust
const DELETE_CATEGORY_SQL: &str = r#"DELETE FROM categories WHERE "key" = ?1"#;
const MOVE_SITUATIONS_SQL: &str = r#"UPDATE situations SET category = NULL WHERE category = ?1"#;
const MOVE_SUGGESTIONS_SQL: &str = r#"UPDATE suggestions SET category = NULL WHERE category = ?1"#;
/// One `update` audit row per situation of the category (`?1` actor, `?2` time, `?3` category key).
/// The id is a UUID-shaped string (version nibble 4) built from `randomblob`. The metadata equals
/// `AuditSpec::metadata_json()` for the same record; a D1 test compares both.
const AUDIT_MOVED_SITUATIONS_SQL: &str = r#"INSERT INTO audit_events (id, actor_user_id, event_type, target_id, metadata_json, created_at) SELECT lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4' || substr(lower(hex(randomblob(2))), 2) || '-' || substr('89ab', 1 + (random() & 3), 1) || substr(lower(hex(randomblob(2))), 2) || '-' || lower(hex(randomblob(6))), ?1, 'master_data.situation.update', s."key", json_object('entity', 'situation', 'key', s."key", 'action', 'update', 'changed_fields', json_array('category')), ?2 FROM situations s WHERE s.category = ?3 ORDER BY s.sort_order, s."key""#;
/// Same for the suggestions of the category, ordered by `sort_order` then id.
const AUDIT_MOVED_SUGGESTIONS_SQL: &str = r#"INSERT INTO audit_events (id, actor_user_id, event_type, target_id, metadata_json, created_at) SELECT lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-4' || substr(lower(hex(randomblob(2))), 2) || '-' || substr('89ab', 1 + (random() & 3), 1) || substr(lower(hex(randomblob(2))), 2) || '-' || lower(hex(randomblob(6))), ?1, 'master_data.suggestion.update', s.id, json_object('entity', 'suggestion', 'key', s.id, 'action', 'update', 'changed_fields', json_array('category')), ?2 FROM suggestions s WHERE s.category = ?3 ORDER BY s.sort_order, s.id"#;

```

### File: `admin/src/adapters/d1_master_data/categories.rs` (edit 2 of 3: add after `update_category_stmts`)
```rust
/// D10: writes one audit row per situation and suggestion of the category, moves them to
/// `category = NULL`, deletes the category (the main statement, index 4) and writes the category's
/// own delete row with `audit_stmt` (`WHERE changes() = 1`). Six statements whatever the number of
/// items. The first four statements are no-ops for a missing category (nothing references it), so a
/// 404 writes no row. `run_guarded` appends the applied probe.
pub fn delete_category_stmts(ctx: &WriteCtx, key: &str, audit_id: &str) -> Vec<SqlStmt> {
    let moved_params = || {
        vec![
            SqlParam::Text(ctx.actor_user_id.clone()),
            SqlParam::Int(i64::try_from(ctx.now_secs).unwrap_or(i64::MAX)),
            SqlParam::Text(key.to_string()),
        ]
    };
    let spec = AuditSpec {
        entity: Entity::Category,
        action: Action::Delete,
        key: key.to_string(),
        changed_fields: Vec::new(),
    };
    vec![
        SqlStmt::new(AUDIT_MOVED_SITUATIONS_SQL, moved_params()),
        SqlStmt::new(AUDIT_MOVED_SUGGESTIONS_SQL, moved_params()),
        SqlStmt::new(MOVE_SITUATIONS_SQL, vec![SqlParam::Text(key.to_string())]),
        SqlStmt::new(MOVE_SUGGESTIONS_SQL, vec![SqlParam::Text(key.to_string())]),
        SqlStmt::new(DELETE_CATEGORY_SQL, vec![SqlParam::Text(key.to_string())]),
        audit_stmt(ctx, &spec, audit_id),
    ]
}
```

### File: `admin/src/adapters/d1_master_data/categories.rs` (edit 3 of 4: REPLACE the whole `delete_category` stub (the doc comment `/// p1's stub, unchanged ...` and the function with `Err(not_implemented("delete_category"))`, located after `update_category`) with this function; do not leave two `delete_category` functions)
```rust
pub async fn delete_category(db: &D1MasterData, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
    let audit_id = new_audit_id();
    let stmts = delete_category_stmts(ctx, key, &audit_id);
    if db.run_guarded(WriteKind::Delete, &audit_id, stmts).await? {
        Ok(())
    } else {
        Err(AppError::not_found("Category not found."))
    }
}
```

### File: `admin/src/adapters/d1_master_data/categories.rs` (edit 4 of 4: delete this import line, `not_implemented` is no longer used and clippy runs with `-D warnings`)
```diff
-use crate::master_data::store::not_implemented;
```

### File: `admin/src/adapters/memory_master_data/categories.rs` (edit 1 of 2: REPLACE the whole `delete_category` stub (the doc comment `/// p1's stub, unchanged ...` and the function with `Err(not_implemented("delete_category"))`, at the end of the file) with this function; do not leave two `delete_category` functions)
```rust
/// D10 on the memory adapter: same moves and the same audit order as the D1 batch
/// (situations by `sort_order` then key, suggestions by `sort_order` then id, the category last).
pub fn delete_category(store: &MemoryMasterData, ctx: &WriteCtx, key: &str) -> Result<(), AppError> {
    store.apply_write(ctx, |state| {
        if state.categories.remove(key).is_none() {
            return Err(AppError::not_found("Category not found."));
        }
        let mut audits = Vec::new();

        let mut situations: Vec<_> = state
            .situations
            .values_mut()
            .filter(|s| s.category.as_deref() == Some(key))
            .collect();
        situations.sort_by(|a, b| (a.sort_order, &a.key).cmp(&(b.sort_order, &b.key)));
        for situation in situations {
            situation.category = None;
            audits.push(AuditSpec {
                entity: Entity::Situation,
                action: Action::Update,
                key: situation.key.clone(),
                changed_fields: vec!["category".to_string()],
            });
        }

        let mut suggestions: Vec<_> = state
            .suggestions
            .values_mut()
            .filter(|s| s.category.as_deref() == Some(key))
            .collect();
        suggestions.sort_by(|a, b| (a.sort_order, &a.id).cmp(&(b.sort_order, &b.id)));
        for suggestion in suggestions {
            suggestion.category = None;
            audits.push(AuditSpec {
                entity: Entity::Suggestion,
                action: Action::Update,
                key: suggestion.id.clone(),
                changed_fields: vec!["category".to_string()],
            });
        }

        audits.push(AuditSpec {
            entity: Entity::Category,
            action: Action::Delete,
            key: key.to_string(),
            changed_fields: Vec::new(),
        });
        Ok(((), audits))
    })
}
```

### File: `admin/src/adapters/memory_master_data/categories.rs` (edit 2 of 2: delete this import line, `not_implemented` is no longer used)
```diff
-use crate::master_data::store::not_implemented;
```

### File: `admin/src/master_data/routes/categories.rs` (edits: a new handler and the route; the imports stay as they are, `.delete(...)` is a method of the `MethodRouter` that `put(...)` returns)
Add this handler above `routes()`:
```rust
async fn delete_category(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(key): Path<String>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.delete_category(&ctx, &key).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}
```
And change the route line:
```diff
-        .route("/v1/admin/categories/{key}", put(update_category))
+        .route(
+            "/v1/admin/categories/{key}",
+            put(update_category).delete(delete_category),
+        )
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
Expected: `3 passed` (`--lib categories`: the two tests of task 02 plus the new one), `10 passed` (`spec_002b taxonomy::categories`), `10 passed` (D1 run: five from task 02 and five new). fmt, clippy and `make check` are clean, the grep prints nothing.
