---
model: sonnet
effort: medium
reason: "Complete test file supplied; runs on host through the memory adapter; red until task 06 adds the routes."
---

# Task 05: Host scenario tests for card, card-art and love-status writes (red)

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first, including its Preflight and Cross-Plan Assumptions.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. This task ends at **red**: task 06 adds the routes and turns these tests green.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If a `common` helper differs from Cross-Plan Assumption A13, report that instead of editing p1 files.

**Preconditions:** tasks 01 to 04 and 04b are done (04b makes `GET /v1/admin/card-art` answer `{"cards": [...]}`, which this file's `art_entry` helper reads). Audit field names follow p1's `all_fields` / `changed_fields` (alphabetical, dotted map keys). p1 has created `admin/tests/spec_002b/main.rs` (declares `mod cards;`), `common.rs` and the four admin GET routes.

Lean environment (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Replace the whole content of `admin/tests/spec_002b/cards.rs` (p1 creates it with a module doc comment only)
- [ ] Run red and record the output

Scenarios covered (SPEC-002b section 7; estimate note 15): 7, 11, 12, 14 (art entry and `meanings` key), 17, 19, 20, 23, 25 (host part), 26 (card, art entry, love status), 29, plus path-key mismatch, 404 on every update and delete, and 401 / 403 on these routes. "D1 unchanged" is checked by comparing the four admin GET bodies before and after the request. The situation part of scenario 14 belongs to p2 (00_OVERVIEW, deviation D5). Scenario 25 on real D1 is in task 07.

## 2. Harness
None beyond p1's `common.rs` (`app() -> TestApp`, `TestApp::{send, admin_token, user_token, audit_types, store}`, imported here as `test_app`). Local helpers live at the top of the file.

## 3. Tests

### File: `admin/tests/spec_002b/cards.rs` (full content)
```rust
//! SPEC-002b scenarios for cards, art entries and love statuses (plan p3), on the memory
//! adapter through the real router.

use super::common::{app as test_app, assert_no_store, TestApp};
use axum::http::{HeaderMap, Method, StatusCode};
use backend_admin::master_data::daily_version::{bangkok_date, bump_version};
use backend_admin::ports::AuditEventInput;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const FOOL_ART: &str = "/cards/v3/the-fool-e11e1ee168a4.webp";

fn call(app: &TestApp, method: Method, path: &str, body: Option<Value>) -> (StatusCode, HeaderMap, Value) {
    let token = app.admin_token();
    app.send(method, path, Some(&token), body.map(|value| value.to_string()))
}

fn get(app: &TestApp, path: &str) -> Value {
    let (status, _, body) = call(app, Method::GET, path, None);
    assert_eq!(status, StatusCode::OK, "GET {path}");
    body
}

fn card(app: &TestApp, id: &str) -> Value {
    get(app, "/v1/admin/cards")
        .as_array()
        .expect("cards array")
        .iter()
        .find(|card| card["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("card {id} missing"))
}

fn art_entry(app: &TestApp, id: &str) -> Value {
    get(app, "/v1/admin/card-art")["cards"]
        .as_array()
        .expect("card art array")
        .iter()
        .find(|entry| entry["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("art entry {id} missing"))
}

/// Every admin GET body; equal snapshots mean no master data changed.
fn snapshot(app: &TestApp) -> Vec<Value> {
    [
        "/v1/admin/cards",
        "/v1/admin/card-art",
        "/v1/admin/daily-cards",
        "/v1/admin/reading-config",
    ]
    .into_iter()
    .map(|path| get(app, path))
    .collect()
}

fn audit_count(app: &TestApp) -> usize {
    app.store.audit_events.lock().unwrap().len()
}

fn last_audit(app: &TestApp) -> AuditEventInput {
    app.store
        .audit_events
        .lock()
        .unwrap()
        .last()
        .cloned()
        .expect("an audit row")
}

fn changed_fields(event: &AuditEventInput) -> Vec<String> {
    let metadata: Value = serde_json::from_str(&event.metadata_json).expect("metadata json");
    serde_json::from_value(metadata["changed_fields"].clone()).expect("changed_fields")
}

fn new_card(id: &str, art: Option<&str>) -> Value {
    json!({
        "id": id,
        "name": "Test Card",
        "keyword": "ทดสอบ",
        "art": art,
        "meanings": { "single": "สั้น", "crush": null },
        "details": { "single": "ยาว\nสองบรรทัด" },
        "sort_order": 900
    })
}

fn assert_rejected(app: &TestApp, method: Method, path: &str, body: Option<Value>, status: StatusCode, code: &str) {
    let before = snapshot(app);
    let audits = audit_count(app);
    let (got, headers, response) = call(app, method.clone(), path, body);
    assert_eq!(got, status, "{method} {path}: {response}");
    assert_eq!(response["code"], code, "{method} {path}");
    assert_no_store(&headers);
    assert_eq!(snapshot(app), before, "{method} {path} changed master data");
    assert_eq!(audit_count(app), audits, "{method} {path} wrote an audit row");
}

#[test]
fn scenario_7_keyword_update_is_stored_audited_and_not_cached() {
    let app = test_app();
    let mut body = card(&app, "the-fool");
    body["keyword"] = json!("เริ่มใหม่");
    let (status, headers, response) = call(&app, Method::PUT, "/v1/admin/cards/the-fool", Some(body));
    assert_eq!(status, StatusCode::OK, "{response}");
    assert_no_store(&headers);
    assert_eq!(response["keyword"], "เริ่มใหม่");
    assert_eq!(card(&app, "the-fool")["keyword"], "เริ่มใหม่");
    let event = last_audit(&app);
    assert_eq!(event.event_type, "master_data.card.update");
    assert_eq!(event.target_id.as_deref(), Some("the-fool"));
    assert_eq!(event.actor_user_id.as_deref(), Some("u-admin"));
    assert_eq!(changed_fields(&event), vec!["keyword"]);
}

#[test]
fn scenario_11_duplicate_card_id_is_409() {
    let app = test_app();
    let body = card(&app, "the-fool");
    assert_rejected(&app, Method::POST, "/v1/admin/cards", Some(body), StatusCode::CONFLICT, "CONFLICT");
}

#[test]
fn scenario_12_invalid_card_payloads_are_400() {
    let app = test_app();
    let mut cases = Vec::new();
    let mut empty_name = new_card("bad-card", None);
    empty_name["name"] = json!("");
    cases.push(empty_name);
    let mut long_detail = new_card("bad-card", None);
    long_detail["details"]["single"] = json!("ก".repeat(2001));
    cases.push(long_detail);
    let mut unknown_field = new_card("bad-card", None);
    unknown_field["source_url"] = json!("https://chatgpt.com/x");
    cases.push(unknown_field);
    cases.push(new_card("bad-card", Some("https://evil.example/x.webp")));
    let mut bell = new_card("bad-card", None);
    bell["name"] = json!("Bad\u{7}Card");
    cases.push(bell);
    let mut high_sort = new_card("bad-card", None);
    high_sort["sort_order"] = json!(10_001);
    cases.push(high_sort);
    let mut wrong_type = new_card("bad-card", None);
    wrong_type["sort_order"] = json!("10");
    cases.push(wrong_type);
    for body in cases {
        assert_rejected(&app, Method::POST, "/v1/admin/cards", Some(body), StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    }
    let mut empty_keyword = card(&app, "the-fool");
    empty_keyword["keyword"] = json!("   ");
    assert_rejected(&app, Method::PUT, "/v1/admin/cards/the-fool", Some(empty_keyword), StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
}

#[test]
fn scenario_14_unknown_card_and_love_status_references_are_400() {
    let app = test_app();
    let mut entry = art_entry(&app, "the-fool");
    entry["id"] = json!("x-card");
    assert_rejected(&app, Method::POST, "/v1/admin/card-art", Some(entry), StatusCode::BAD_REQUEST, "INVALID_REFERENCE");
    let mut widowed_null = new_card("ref-card", None);
    widowed_null["meanings"]["widowed"] = Value::Null;
    assert_rejected(&app, Method::POST, "/v1/admin/cards", Some(widowed_null), StatusCode::BAD_REQUEST, "INVALID_REFERENCE");
    let mut widowed_text = card(&app, "the-fool");
    widowed_text["details"]["widowed"] = json!("ข้อความ");
    assert_rejected(&app, Method::PUT, "/v1/admin/cards/the-fool", Some(widowed_text), StatusCode::BAD_REQUEST, "INVALID_REFERENCE");
}

#[test]
fn scenario_17_art_entry_must_match_its_card() {
    let app = test_app();
    let mut other = art_entry(&app, "the-fool");
    other["art"] = json!("/cards/v3/other.webp");
    assert_rejected(&app, Method::PUT, "/v1/admin/card-art/the-fool", Some(other), StatusCode::BAD_REQUEST, "VALIDATION_FAILED");

    let (status, _, _) = call(&app, Method::POST, "/v1/admin/cards", Some(new_card("no-art-card", None)));
    assert_eq!(status, StatusCode::CREATED);
    let mut entry = art_entry(&app, "the-fool");
    entry["id"] = json!("no-art-card");
    assert_rejected(&app, Method::POST, "/v1/admin/card-art", Some(entry), StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
}

#[test]
fn scenario_19_card_with_dependents_is_409_until_they_are_deleted() {
    let app = test_app();
    assert_rejected(&app, Method::DELETE, "/v1/admin/cards/the-fool", None, StatusCode::CONFLICT, "CONFLICT");

    let art = "/cards/v3/dep-card.webp";
    let (status, _, _) = call(&app, Method::POST, "/v1/admin/cards", Some(new_card("dep-card", Some(art))));
    assert_eq!(status, StatusCode::CREATED);
    let mut entry = art_entry(&app, "the-fool");
    entry["id"] = json!("dep-card");
    entry["art"] = json!(art);
    let (status, _, created) = call(&app, Method::POST, "/v1/admin/card-art", Some(entry));
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_rejected(&app, Method::DELETE, "/v1/admin/cards/dep-card", None, StatusCode::CONFLICT, "CONFLICT");

    let (status, _, body) = call(&app, Method::DELETE, "/v1/admin/card-art/dep-card", None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(body, Value::Null);
    let (status, headers, _) = call(&app, Method::DELETE, "/v1/admin/cards/dep-card", None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_no_store(&headers);
    let ids: Vec<Value> = get(&app, "/v1/admin/cards")
        .as_array()
        .expect("cards array")
        .iter()
        .map(|card| card["id"].clone())
        .collect();
    assert!(!ids.contains(&json!("dep-card")));
    let types = app.audit_types();
    assert!(types.ends_with(&[
        "master_data.card.create".to_string(),
        "master_data.card_art.create".to_string(),
        "master_data.card_art.delete".to_string(),
        "master_data.card.delete".to_string(),
    ]));
}

#[test]
fn scenario_20_love_status_with_stored_text_is_409() {
    let app = test_app();
    assert_rejected(&app, Method::DELETE, "/v1/admin/love-statuses/single", None, StatusCode::CONFLICT, "CONFLICT");
}

#[test]
fn scenario_23_new_love_status_reads_as_null_and_bumps_daily_version() {
    let app = test_app();
    let before = get(&app, "/v1/admin/daily-cards");
    let today = bangkok_date(app.store.now_secs.load(Ordering::SeqCst));
    let status = json!({
        "key": "widowed",
        "daily_label": "คนเป็นหม้าย",
        "reading_label": "หม้าย",
        "daily_sort_order": 70,
        "reading_sort_order": 70
    });
    let (code, headers, response) = call(&app, Method::POST, "/v1/admin/love-statuses", Some(status.clone()));
    assert_eq!(code, StatusCode::CREATED, "{response}");
    assert_no_store(&headers);
    assert_eq!(response, status);
    for card in get(&app, "/v1/admin/cards").as_array().expect("cards array") {
        assert_eq!(card["meanings"]["widowed"], Value::Null, "{}", card["id"]);
        assert_eq!(card["details"]["widowed"], Value::Null, "{}", card["id"]);
        assert!(card["meanings"].as_object().unwrap().contains_key("widowed"));
    }
    let after = get(&app, "/v1/admin/daily-cards");
    let expected = bump_version(before["version"].as_str().unwrap(), &today);
    assert_eq!(after["version"], json!(expected));
    assert_eq!(after["updated"], json!(today));
    let event = last_audit(&app);
    assert_eq!(event.event_type, "master_data.love_status.create");
    assert_eq!(
        changed_fields(&event),
        vec!["daily_label", "daily_sort_order", "key", "reading_label", "reading_sort_order"]
    );

    let (code, _, _) = call(&app, Method::DELETE, "/v1/admin/love-statuses/widowed", None);
    assert_eq!(code, StatusCode::NO_CONTENT);
    assert_eq!(last_audit(&app).event_type, "master_data.love_status.delete");
}

#[test]
fn scenario_25_failed_audit_is_503_and_changes_nothing() {
    let app = test_app();
    let mut body = card(&app, "the-fool");
    body["keyword"] = json!("ไม่ควรถูกบันทึก");
    app.store.master_data.fail_audit.store(true, Ordering::SeqCst);
    let before = snapshot(&app);
    let audits = audit_count(&app);
    let (status, headers, response) = call(&app, Method::PUT, "/v1/admin/cards/the-fool", Some(body));
    app.store.master_data.fail_audit.store(false, Ordering::SeqCst);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response["code"], "SERVICE_UNAVAILABLE");
    assert_no_store(&headers);
    assert_eq!(snapshot(&app), before);
    assert_eq!(audit_count(&app), audits);
}

#[test]
fn scenario_26_unchanged_round_trip_is_200_with_no_changed_fields() {
    let app = test_app();
    let cards_before = get(&app, "/v1/admin/cards");

    let fool = card(&app, "the-fool");
    let (status, _, response) = call(&app, Method::PUT, "/v1/admin/cards/the-fool", Some(fool.clone()));
    assert_eq!(status, StatusCode::OK, "{response}");
    assert_eq!(response, fool);
    assert_eq!(last_audit(&app).event_type, "master_data.card.update");
    assert!(changed_fields(&last_audit(&app)).is_empty());

    let entry = art_entry(&app, "the-fool");
    let (status, _, response) = call(&app, Method::PUT, "/v1/admin/card-art/the-fool", Some(entry.clone()));
    assert_eq!(status, StatusCode::OK, "{response}");
    assert_eq!(response, entry);
    assert!(changed_fields(&last_audit(&app)).is_empty());

    let single = get(&app, "/v1/admin/reading-config")["love_statuses"]
        .as_array()
        .expect("love statuses")
        .iter()
        .find(|status| status["key"] == "single")
        .cloned()
        .expect("single");
    let (status, _, response) = call(&app, Method::PUT, "/v1/admin/love-statuses/single", Some(single.clone()));
    assert_eq!(status, StatusCode::OK, "{response}");
    assert_eq!(response, single);
    assert_eq!(last_audit(&app).event_type, "master_data.love_status.update");
    assert!(changed_fields(&last_audit(&app)).is_empty());

    assert_eq!(get(&app, "/v1/admin/cards"), cards_before);
}

#[test]
fn scenario_29_art_change_while_art_entry_exists_is_409() {
    let app = test_app();
    assert_eq!(card(&app, "the-fool")["art"], FOOL_ART);
    for art in [Value::Null, json!("/cards/v3/the-fool-new.webp")] {
        let mut body = card(&app, "the-fool");
        body["art"] = art;
        assert_rejected(&app, Method::PUT, "/v1/admin/cards/the-fool", Some(body), StatusCode::CONFLICT, "CONFLICT");
    }
}

#[test]
fn path_key_mismatch_is_400_and_missing_records_are_404() {
    let app = test_app();
    let fool = card(&app, "the-fool");
    assert_rejected(&app, Method::PUT, "/v1/admin/cards/x-card", Some(fool), StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    let entry = art_entry(&app, "the-fool");
    assert_rejected(&app, Method::PUT, "/v1/admin/card-art/x-card", Some(entry.clone()), StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    let status = json!({
        "key": "nope",
        "daily_label": "a",
        "reading_label": "b",
        "daily_sort_order": 1,
        "reading_sort_order": 1
    });
    assert_rejected(&app, Method::PUT, "/v1/admin/love-statuses/single", Some(status.clone()), StatusCode::BAD_REQUEST, "VALIDATION_FAILED");

    assert_rejected(&app, Method::PUT, "/v1/admin/cards/x-card", Some(new_card("x-card", None)), StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_rejected(&app, Method::DELETE, "/v1/admin/cards/x-card", None, StatusCode::NOT_FOUND, "NOT_FOUND");
    let mut missing_entry = entry;
    missing_entry["id"] = json!("x-card");
    assert_rejected(&app, Method::PUT, "/v1/admin/card-art/x-card", Some(missing_entry), StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_rejected(&app, Method::DELETE, "/v1/admin/card-art/x-card", None, StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_rejected(&app, Method::PUT, "/v1/admin/love-statuses/nope", Some(status), StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_rejected(&app, Method::DELETE, "/v1/admin/love-statuses/nope", None, StatusCode::NOT_FOUND, "NOT_FOUND");
}

#[test]
fn card_art_and_love_status_writes_need_an_active_admin() {
    let app = test_app();
    let before = snapshot(&app);
    let user = app.user_token();
    let writes = [
        (Method::POST, "/v1/admin/cards", Some(new_card("auth-card", None))),
        (Method::DELETE, "/v1/admin/card-art/the-fool", None),
        (Method::DELETE, "/v1/admin/love-statuses/single", None),
    ];
    for (method, path, body) in writes {
        let (status, headers, _) = app.send(method.clone(), path, None, body.clone().map(|value| value.to_string()));
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_no_store(&headers);
        let (status, _, _) = app.send(method.clone(), path, Some(&user), body.map(|value| value.to_string()));
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
    }
    assert_eq!(snapshot(&app), before);
}
```

## 4. Red (this task stops here)
```bash
cargo test -p backend-admin --test spec_002b cards::
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
```
Expected: the binary compiles and `test result: FAILED. 0 passed; 13 failed`. Each test fails at its first write: a card or card-art write answers `405 METHOD_NOT_ALLOWED` because p1's route files register only the GET routes, and a love-status write answers `404 NOT_FOUND` because no love-status path exists yet (for example `assertion left == right failed: POST /v1/admin/cards` with left `405`). A test that fails for another reason (a GET that is not `200`, a panic in `common`) is a p1 gap: report it. rustfmt rewraps the long lines in this file; run it twice, then `--check` prints nothing.

## 5. Implementation
None in this task (routes are task 06).

## 6. Green + Standards Check
Done in task 06. Here only:
```bash
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
! grep -n "allow(" admin/tests/spec_002b/cards.rs
```
Expected: clippy reports no warnings; the grep prints nothing.
