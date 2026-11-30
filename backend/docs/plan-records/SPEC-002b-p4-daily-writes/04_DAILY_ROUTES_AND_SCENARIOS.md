---
model: sonnet
effort: medium
reason: "Complete handlers and scenario tests supplied; wiring uses p1's extractors, ports and test helpers."
---

# Task 04: Daily write routes and the host scenario tests

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight checks.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a **plan defect**. Stop and report it as a deviation (workflow 03). Never silence it with `#[allow]`, never improvise a fix. If the error is a p1 name or signature that differs from Cross-Plan Assumptions A4, A5, A12 or A13, report that instead of editing p1 files. The one permitted p1 file edit is the exact `common.rs` change in section 2.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Preflight: tasks 01 to 03 are merged and green. `admin/src/master_data/routes/daily.rs` exists with `pub fn routes() -> Router<AppPorts>` and the GET route (A12). `admin/tests/spec_002b/main.rs` declares `mod common;` and `mod daily;` and `common.rs` exports `app() -> TestApp` (imported here as `App`), `TestApp::{send, admin_token, user_token, inactive_admin_token, store}` and `assert_no_store` (p1 task 07). The Preflight list in `00_OVERVIEW.md` shows the exact assumed signatures.
- [ ] Harness: add `TestApp::admin_token_until` to `admin/tests/spec_002b/common.rs` (section 2, exact edit)
- [ ] Replace `admin/tests/spec_002b/daily.rs` with the test file below, see red
- [ ] Add the handlers and `write_routes()` to `admin/src/master_data/routes/daily.rs` and merge them in `routes()`
- [ ] Green, standards check, `make check`

Behavior (SPEC-002b section 6, contract v0.3.0):
- Handlers take `RequireAdmin` first, so 401 and 403 win over 400 and 413 ordering. `MasterJson` validates the body inside the extractor.
- The handler checks `body.card_id == path` (400 `VALIDATION_FAILED`, no store call). A path that cannot be decoded answers `404 NOT_FOUND` in the envelope.
- POST answers 201 with the record, PUT 200 with the record, DELETE 204 with an empty body. Handlers never set `Cache-Control`; the security middleware adds `no-store`.
- `WriteCtx::new(actor, request_id, now_secs)` computes `today`, the Bangkok date, once per request from the `Clock` port.

## 2. Harness

### Why `common.rs` changes (deviation resolution)
p1's `TestApp::token` signs every token with `iat: NOW` and `exp: NOW + 900` (`NOW = 1_700_000_000`, 2023-11-14). Production auth verifies against the store clock (`ports.clock.now_secs()` in `middleware/auth.rs`, which is `MemoryStore.now_secs` in these tests). The daily scenarios move that clock to Bangkok dates in 2026 and 2027 (about `1_795_xxx_xxx`), so a default token has expired (`claims.exp <= now_secs`) and auth answers `401`. Production auth and the token lifetime stay unchanged. The fix is test-only: one new helper that mints an admin token with a caller-chosen expiry. `iat` is never checked on verification, so keeping `iat: NOW` is fine. p1's `admin_token`, `user_token` and `inactive_admin_token` keep their exact behavior, so foundation, taxonomy and cards tests are untouched (none of them moves the clock; `cards.rs` only reads `now_secs`).

### File: `admin/tests/spec_002b/common.rs` (modify, one edit)
Find this block inside `impl TestApp` (the private `token` function, unchanged except for its first lines):
```rust
impl TestApp {
    fn token(&self, sub: &str, role: Role) -> String {
        sign_es256_jwt(
            &self.kid,
            &self.pkcs8,
            &AccessClaims {
                iss: ISSUER.to_string(),
                aud: AUDIENCE.to_string(),
                sub: sub.to_string(),
                role,
                jti: format!("jti-{sub}"),
                iat: NOW,
                exp: NOW + 900,
                nbf: None,
            },
        )
        .unwrap()
    }

    pub fn admin_token(&self) -> String {
        self.token("u-admin", Role::Admin)
    }
```
and replace it with:
```rust
impl TestApp {
    fn token(&self, sub: &str, role: Role) -> String {
        self.token_until(sub, role, NOW + 900)
    }

    fn token_until(&self, sub: &str, role: Role, exp: u64) -> String {
        sign_es256_jwt(
            &self.kid,
            &self.pkcs8,
            &AccessClaims {
                iss: ISSUER.to_string(),
                aud: AUDIENCE.to_string(),
                sub: sub.to_string(),
                role,
                jti: format!("jti-{sub}"),
                iat: NOW,
                exp,
                nbf: None,
            },
        )
        .unwrap()
    }

    pub fn admin_token(&self) -> String {
        self.token("u-admin", Role::Admin)
    }

    /// An admin token that stays valid until `exp` (seconds), for tests that move the
    /// `MemoryStore` clock far past `NOW`.
    pub fn admin_token_until(&self, exp: u64) -> String {
        self.token_until("u-admin", Role::Admin, exp)
    }
```
Touch nothing else in `common.rs` (`user_token`, `inactive_admin_token` and everything below stay as they are). `admin_token_until` is used by `daily.rs` below, so no dead-code warning appears (`admin_token` stays used by p1 to p3 tests).

The daily test file wraps `send` in one local function `call`, so a different `send` signature is a one-line change.

## 3. Tests

### File: `admin/tests/spec_002b/daily.rs` (replace the whole file)
```rust
//! SPEC-002b scenarios for the daily writes (plan p4): scenarios 14 (daily), 24 and 26, plus the
//! daily auth, validation, 404, 409, 405, 413 and 503 cases. Host tests on the memory adapters.

use super::common::{app, assert_no_store, TestApp as App};
use axum::http::{HeaderMap, Method, StatusCode};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

const CARDS: &str = "/v1/admin/daily-cards";
const META: &str = "/v1/admin/daily-metadata";
const NOON_BANGKOK_2026_11_21: u64 = 1_795_237_200;
const LAST_SECOND_BANGKOK_2026_11_20: u64 = 1_795_193_999;
const FIRST_SECOND_BANGKOK_2026_11_21: u64 = 1_795_194_000;
const LAST_SECOND_BANGKOK_2026_12_31: u64 = 1_798_736_399;
const FIRST_SECOND_BANGKOK_2027_01_01: u64 = 1_798_736_400;
/// Token expiry for every daily test (2030-03-17), later than every clock value above.
const TOKEN_VALID_UNTIL: u64 = 1_900_000_000;

fn call(
    app: &App,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    app.send(method, path, token, body.map(|value| value.to_string()))
}

/// An admin token that outlives every `set_clock` of this file (the default token lasts 900 s
/// from `NOW`, 2023, and would answer 401 after the clock moves to 2026).
fn admin(app: &App) -> String {
    app.admin_token_until(TOKEN_VALID_UNTIL)
}

fn doc(app: &App, token: &str) -> Value {
    let (status, headers, body) = call(app, Method::GET, CARDS, Some(token), None);
    assert_eq!(status, StatusCode::OK);
    assert_no_store(&headers);
    body
}

fn set_clock(app: &App, secs: u64) {
    app.store.now_secs.store(secs, Ordering::SeqCst);
}

fn set_version(app: &App, version: &str) {
    let master = &app.store.master_data;
    let mut state = master.snapshot();
    if let Some(meta) = state.daily_meta.as_mut() {
        meta.version = version.to_string();
    }
    master.replace_state(state);
}

fn audit_count(app: &App) -> usize {
    app.store.audit_events.lock().unwrap().len()
}

fn audit_types(app: &App) -> Vec<String> {
    let events = app.store.audit_events.lock().unwrap();
    events.iter().map(|event| event.event_type.clone()).collect()
}

/// Event type, target id and parsed `metadata_json` of the newest audit row.
fn last_audit(app: &App) -> (String, String, Value) {
    let events = app.store.audit_events.lock().unwrap();
    let event = events.last().expect("an audit row");
    (
        event.event_type.clone(),
        event.target_id.clone().expect("a target id"),
        serde_json::from_str(&event.metadata_json).expect("metadata_json is JSON"),
    )
}

fn entry_path(id: &str) -> String {
    format!("{CARDS}/{id}")
}

fn first_entry(doc: &Value) -> Value {
    doc["cards"][0].clone()
}

fn id_of(entry: &Value) -> String {
    entry["card_id"].as_str().expect("card_id").to_string()
}

/// Sets `pointer` (the parent object must exist); `/extra` adds a field at the top level.
fn set(entry: &Value, pointer: &str, value: Value) -> Value {
    let mut copy = entry.clone();
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    copy.pointer_mut(parent)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert(key.to_string(), value);
    copy
}

fn without(entry: &Value, pointer: &str) -> Value {
    let mut copy = entry.clone();
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    copy.pointer_mut(parent)
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove(key);
    copy
}

fn first_love_key(entry: &Value) -> String {
    entry["content"]["love_by_status"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .expect("a love status key")
        .clone()
}

fn assert_error(body: &Value, code: &str) {
    assert_eq!(body["code"], code, "{body}");
    assert!(body["request_id"].is_string());
    assert!(body["message"].is_string());
}

/// Asserts that nothing changed: the daily document (entries, `version`, `updated`) and the audit log.
fn assert_unchanged(app: &App, token: &str, before: &Value, audits: usize) {
    assert_eq!(&doc(app, token), before);
    assert_eq!(audit_count(app), audits);
}

fn put_back(app: &App, token: &str, entry: &Value) -> Value {
    let (status, _, body) = call(
        app,
        Method::PUT,
        &entry_path(&id_of(entry)),
        Some(token),
        Some(entry.clone()),
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

fn meta_body(doc: &Value) -> Value {
    json!({
        "schema_version": doc["schema_version"],
        "status": doc["status"],
        "scope": doc["scope"],
        "auto_fallback_to_general_or_spread": doc["auto_fallback_to_general_or_spread"]
    })
}

#[test]
fn create_returns_201_with_every_love_key_and_audits_create() {
    let app = app();
    let token = admin(&app);
    set_clock(&app, NOON_BANGKOK_2026_11_21);
    let before = doc(&app, &token);
    let entry = first_entry(&before);
    let id = id_of(&entry);

    let (status, headers, _) = call(&app, Method::DELETE, &entry_path(&id), Some(&token), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_no_store(&headers);

    let (status, headers, created) =
        call(&app, Method::POST, CARDS, Some(&token), Some(entry.clone()));
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_no_store(&headers);
    assert_eq!(created, entry);

    let after = doc(&app, &token);
    assert_eq!(after["cards"][0], entry);
    assert_eq!(after["updated"], "2026-11-21");
    let types = audit_types(&app);
    assert!(types.ends_with(&[
        "master_data.daily_card.delete".to_string(),
        "master_data.daily_card.create".to_string(),
    ]));
    let (_, target, metadata) = last_audit(&app);
    assert_eq!(target, id);
    assert_eq!(metadata["action"], "create");
    assert_eq!(metadata["changed_fields"][0], "approved_for_web");
}

#[test]
fn scenario_14_unknown_card_is_invalid_reference_and_changes_nothing() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let audits = audit_count(&app);
    let body = set(&first_entry(&before), "/card_id", json!("x-card"));
    let (status, headers, error) = call(&app, Method::POST, CARDS, Some(&token), Some(body));
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_no_store(&headers);
    assert_error(&error, "INVALID_REFERENCE");
    assert_unchanged(&app, &token, &before, audits);
}

#[test]
fn scenario_14_unknown_love_status_key_is_invalid_reference_even_with_null() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let audits = audit_count(&app);
    let entry = first_entry(&before);
    for text in [json!("some text"), Value::Null] {
        let body = set(&entry, "/content/love_by_status/widowed", text);
        let (status, _, error) = call(
            &app,
            Method::PUT,
            &entry_path(&id_of(&entry)),
            Some(&token),
            Some(body),
        );
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_error(&error, "INVALID_REFERENCE");
    }
    assert_unchanged(&app, &token, &before, audits);
}

#[test]
fn create_for_an_existing_entry_is_409() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let audits = audit_count(&app);
    let entry = first_entry(&before);
    let (status, headers, error) = call(&app, Method::POST, CARDS, Some(&token), Some(entry));
    assert_eq!(status, StatusCode::CONFLICT);
    assert_no_store(&headers);
    assert_error(&error, "CONFLICT");
    assert_unchanged(&app, &token, &before, audits);
}

#[test]
fn update_and_delete_of_unknown_entries_are_404() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let audits = audit_count(&app);
    let body = set(&first_entry(&before), "/card_id", json!("x-card"));
    let (status, _, error) = call(
        &app,
        Method::PUT,
        &entry_path("x-card"),
        Some(&token),
        Some(body),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_error(&error, "NOT_FOUND");
    let (status, _, error) = call(
        &app,
        Method::DELETE,
        &entry_path("x-card"),
        Some(&token),
        None,
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_error(&error, "NOT_FOUND");
    assert_unchanged(&app, &token, &before, audits);
}

#[test]
fn put_key_differing_from_the_path_is_400() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let audits = audit_count(&app);
    let entry = first_entry(&before);
    let body = set(&entry, "/card_id", json!("other-card"));
    let (status, _, error) = call(
        &app,
        Method::PUT,
        &entry_path(&id_of(&entry)),
        Some(&token),
        Some(body),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_error(&error, "VALIDATION_FAILED");
    assert_unchanged(&app, &token, &before, audits);
}

#[test]
fn invalid_bodies_are_400_and_change_nothing() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let audits = audit_count(&app);
    let entry = first_entry(&before);
    let path = entry_path(&id_of(&entry));
    let bad = vec![
        set(&entry, "/name", json!("")),
        set(&entry, "/name", json!("bell\u{7}")),
        set(&entry, "/extra", json!(1)),
        set(&entry, "/content/theme", json!("a".repeat(2001))),
        set(&entry, "/content/colors", json!("a".repeat(201))),
        set(&entry, "/sort_order", json!(10001)),
        set(&entry, "/arcana", json!("wild")),
        set(&entry, "/approved_for_web", json!("yes")),
        set(&entry, "/content/love_by_status/Widowed", json!("x")),
        without(&entry, "/content/money"),
    ];
    for body in bad {
        let (status, headers, error) =
            call(&app, Method::PUT, &path, Some(&token), Some(body.clone()));
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_no_store(&headers);
        assert_error(&error, "VALIDATION_FAILED");
    }
    let (status, _, error) = call(
        &app,
        Method::POST,
        CARDS,
        Some(&token),
        Some(set(&entry, "/name", json!(""))),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_error(&error, "VALIDATION_FAILED");
    assert_unchanged(&app, &token, &before, audits);
}

#[test]
fn missing_fields_is_ignored_on_write() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let entry = first_entry(&before);
    let body = set(&entry, "/missing_fields", json!(["bogus"]));
    let response = put_back(&app, &token, &body);
    assert_eq!(response["missing_fields"], entry["missing_fields"]);
    assert_eq!(first_entry(&doc(&app, &token))["missing_fields"], entry["missing_fields"]);

    let wrong_type = set(&entry, "/missing_fields", json!("bogus"));
    let (status, _, error) = call(
        &app,
        Method::PUT,
        &entry_path(&id_of(&entry)),
        Some(&token),
        Some(wrong_type),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_error(&error, "VALIDATION_FAILED");
}

#[test]
fn scenario_26_put_back_unchanged_keeps_the_entry_and_lists_no_fields() {
    let app = app();
    let token = admin(&app);
    set_clock(&app, NOON_BANGKOK_2026_11_21);
    let before = doc(&app, &token);
    let entry = first_entry(&before);
    let response = put_back(&app, &token, &entry);
    assert_eq!(response, entry);
    let after = doc(&app, &token);
    assert_eq!(after["cards"], before["cards"]);
    assert_eq!(after["updated"], "2026-11-21");
    let (event, target, metadata) = last_audit(&app);
    assert_eq!(event, "master_data.daily_card.update");
    assert_eq!(target, id_of(&entry));
    assert_eq!(metadata["changed_fields"], json!([]));
}

#[test]
fn update_audit_names_changed_fields_and_never_values() {
    let app = app();
    let token = admin(&app);
    let entry = first_entry(&doc(&app, &token));
    let key = first_love_key(&entry);
    let body = set(
        &set(&entry, "/name", json!("Renamed-VALUE-1")),
        &format!("/content/love_by_status/{key}"),
        json!("New-VALUE-2"),
    );
    put_back(&app, &token, &body);
    let (_, _, metadata) = last_audit(&app);
    assert_eq!(
        metadata["changed_fields"],
        json!([format!("content.love_by_status.{key}"), "name"])
    );
    let raw = metadata.to_string();
    assert!(!raw.contains("VALUE-1") && !raw.contains("VALUE-2"));
}

#[test]
fn null_and_omitted_love_texts_both_clear_the_text() {
    let app = app();
    let token = admin(&app);
    let entry = first_entry(&doc(&app, &token));
    let key = first_love_key(&entry);
    let field = format!("content.love_by_status.{key}");
    for body in [
        set(&entry, &format!("/content/love_by_status/{key}"), Value::Null),
        without(&entry, &format!("/content/love_by_status/{key}")),
    ] {
        let response = put_back(&app, &token, &body);
        assert_eq!(response["content"]["love_by_status"][&key], Value::Null);
        assert!(response["missing_fields"]
            .as_array()
            .unwrap()
            .contains(&json!(field)));
        let stored = first_entry(&doc(&app, &token));
        assert_eq!(stored["content"]["love_by_status"][&key], Value::Null);
        assert!(stored["missing_fields"].as_array().unwrap().contains(&json!(field)));
    }
}

#[test]
fn delete_returns_204_bumps_the_date_and_audits_delete() {
    let app = app();
    let token = admin(&app);
    set_clock(&app, NOON_BANGKOK_2026_11_21);
    let before = doc(&app, &token);
    let id = id_of(&first_entry(&before));
    let (status, headers, body) =
        call(&app, Method::DELETE, &entry_path(&id), Some(&token), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_no_store(&headers);
    assert!(body.is_null());
    let after = doc(&app, &token);
    assert!(after["cards"]
        .as_array()
        .unwrap()
        .iter()
        .all(|card| card["card_id"] != json!(id)));
    assert_eq!(after["updated"], "2026-11-21");
    let (event, target, metadata) = last_audit(&app);
    assert_eq!(event, "master_data.daily_card.delete");
    assert_eq!(target, id);
    assert_eq!(metadata["changed_fields"], json!([]));
}

#[test]
fn scenario_24_version_date_is_replaced_and_updated_is_set() {
    let app = app();
    let token = admin(&app);
    set_version(&app, "daily-v1-draft-2026-10-20");
    set_clock(&app, NOON_BANGKOK_2026_11_21);
    put_back(&app, &token, &first_entry(&doc(&app, &token)));
    let after = doc(&app, &token);
    assert_eq!(after["updated"], "2026-11-21");
    assert_eq!(after["version"], "daily-v1-draft-2026-11-21");
}

#[test]
fn scenario_24_version_without_a_trailing_date_gets_one_appended() {
    let app = app();
    let token = admin(&app);
    set_version(&app, "daily-v1");
    set_clock(&app, NOON_BANGKOK_2026_11_21);
    put_back(&app, &token, &first_entry(&doc(&app, &token)));
    let after = doc(&app, &token);
    assert_eq!(after["updated"], "2026-11-21");
    assert_eq!(after["version"], "daily-v1-2026-11-21");
}

#[test]
fn scenario_24_other_version_shapes() {
    let cases = [
        ("daily-v1-2026-11-21", "daily-v1-2026-11-21"),
        ("daily-2026-10-20-draft", "daily-2026-10-20-draft-2026-11-21"),
        ("2026-10-20", "2026-10-20-2026-11-21"),
        ("daily-v1-draft-2026-10-2", "daily-v1-draft-2026-10-2-2026-11-21"),
    ];
    for (initial, expected) in cases {
        let app = app();
        let token = admin(&app);
        set_version(&app, initial);
        set_clock(&app, NOON_BANGKOK_2026_11_21);
        put_back(&app, &token, &first_entry(&doc(&app, &token)));
        assert_eq!(doc(&app, &token)["version"], expected, "{initial}");
    }
}

#[test]
fn scenario_24_midnight_bangkok_boundary_and_year_end() {
    let app = app();
    let token = admin(&app);
    let entry = first_entry(&doc(&app, &token));
    let cases = [
        ("daily-v1-draft-2026-10-20", LAST_SECOND_BANGKOK_2026_11_20, "2026-11-20"),
        ("daily-v1-draft-2026-10-20", FIRST_SECOND_BANGKOK_2026_11_21, "2026-11-21"),
        ("daily-v1-2026-12-30", LAST_SECOND_BANGKOK_2026_12_31, "2026-12-31"),
        ("daily-v1-2026-12-30", FIRST_SECOND_BANGKOK_2027_01_01, "2027-01-01"),
    ];
    for (initial, secs, date) in cases {
        set_version(&app, initial);
        set_clock(&app, secs);
        put_back(&app, &token, &entry);
        let after = doc(&app, &token);
        assert_eq!(after["updated"], date, "{secs}");
        let version = after["version"].as_str().unwrap();
        assert!(version.ends_with(&format!("-{date}")), "{version}");
    }
}

#[test]
fn metadata_put_updates_fields_bumps_and_audits_key_one() {
    let app = app();
    let token = admin(&app);
    set_version(&app, "daily-v1-draft-2026-10-20");
    set_clock(&app, NOON_BANGKOK_2026_11_21);
    let before = doc(&app, &token);
    let body = set(&meta_body(&before), "/status", json!("reviewed"));
    let (status, headers, response) =
        call(&app, Method::PUT, META, Some(&token), Some(body.clone()));
    assert_eq!(status, StatusCode::OK, "{response}");
    assert_no_store(&headers);
    assert_eq!(response["status"], "reviewed");
    assert_eq!(response["version"], "daily-v1-draft-2026-11-21");
    assert_eq!(response["updated"], "2026-11-21");
    assert_eq!(response["scope"], before["scope"]);

    let after = doc(&app, &token);
    assert_eq!(after["status"], "reviewed");
    assert_eq!(after["version"], response["version"]);
    assert_eq!(after["cards"], before["cards"]);
    let (event, target, metadata) = last_audit(&app);
    assert_eq!(event, "master_data.daily_metadata.update");
    assert_eq!(target, "1");
    assert_eq!(metadata["changed_fields"], json!(["status"]));

    let (status, _, _) = call(&app, Method::PUT, META, Some(&token), Some(body));
    assert_eq!(status, StatusCode::OK);
    assert_eq!(last_audit(&app).2["changed_fields"], json!([]));
}

#[test]
fn metadata_invalid_bodies_are_400_and_change_nothing() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let audits = audit_count(&app);
    let base = meta_body(&before);
    let bad = vec![
        set(&base, "/version", json!("daily-v9")),
        set(&base, "/updated", json!("2030-01-01")),
        set(&base, "/unknown", json!(1)),
        set(&base, "/schema_version", json!(0)),
        set(&base, "/status", json!("")),
        set(&base, "/scope", json!("bell\u{7}")),
        set(&base, "/auto_fallback_to_general_or_spread", json!("yes")),
        without(&base, "/scope"),
    ];
    for body in bad {
        let (status, _, error) = call(&app, Method::PUT, META, Some(&token), Some(body.clone()));
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert_error(&error, "VALIDATION_FAILED");
    }
    assert_unchanged(&app, &token, &before, audits);
}

#[test]
fn writes_need_an_admin_token() {
    let app = app();
    let admin = admin(&app);
    let before = doc(&app, &admin);
    let audits = audit_count(&app);
    let entry = first_entry(&before);
    let path = entry_path(&id_of(&entry));
    let user = app.user_token();
    let inactive = app.inactive_admin_token();
    let routes: Vec<(Method, String, Option<Value>)> = vec![
        (Method::POST, CARDS.to_string(), Some(entry.clone())),
        (Method::PUT, path.clone(), Some(entry)),
        (Method::DELETE, path, None),
        (Method::PUT, META.to_string(), Some(meta_body(&before))),
    ];
    for (method, path, body) in routes {
        let (status, _, error) = call(&app, method.clone(), &path, None, body.clone());
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
        assert_error(&error, "UNAUTHORIZED");
        for token in [&user, &inactive] {
            let (status, _, error) = call(&app, method.clone(), &path, Some(token), body.clone());
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            assert_error(&error, "FORBIDDEN");
        }
    }
    assert_unchanged(&app, &admin, &before, audits);
}

#[test]
fn oversized_body_is_413() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let audits = audit_count(&app);
    let entry = first_entry(&before);
    let big = "\u{0e01}".repeat(2000);
    let mut body = entry.clone();
    for pointer in [
        "/variants/summary_theme",
        "/variants/overview_theme",
        "/content/theme",
        "/content/overview",
        "/content/work",
        "/content/money",
        "/content/rabbit_message",
        "/content/affirmation",
    ] {
        body = set(&body, pointer, json!(big));
    }
    for key in entry["content"]["love_by_status"].as_object().unwrap().keys() {
        body = set(&body, &format!("/content/love_by_status/{key}"), json!(big));
    }
    body = set(&body, "/missing_fields", json!(["x".repeat(66_000)]));
    assert!(serde_json::to_vec(&body).unwrap().len() > 65_536);
    let (status, headers, error) = call(
        &app,
        Method::PUT,
        &entry_path(&id_of(&entry)),
        Some(&token),
        Some(body),
    );
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_no_store(&headers);
    assert_error(&error, "PAYLOAD_TOO_LARGE");
    assert_unchanged(&app, &token, &before, audits);
}

#[test]
fn wrong_methods_are_405_and_unknown_paths_404() {
    let app = app();
    let token = admin(&app);
    let id = id_of(&first_entry(&doc(&app, &token)));
    let cases = [
        (Method::PATCH, entry_path(&id), "PUT"),
        (Method::GET, entry_path(&id), "DELETE"),
        (Method::DELETE, CARDS.to_string(), "POST"),
        (Method::GET, META.to_string(), "PUT"),
        (Method::POST, META.to_string(), "PUT"),
    ];
    for (method, path, allowed) in cases {
        let (status, headers, error) = call(&app, method.clone(), &path, Some(&token), None);
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {path}");
        assert_no_store(&headers);
        assert_error(&error, "METHOD_NOT_ALLOWED");
        let allow = headers.get("allow").expect("an Allow header").to_str().unwrap();
        assert!(allow.contains(allowed), "{allow}");
    }
    let (status, headers, error) = call(&app, Method::POST, "/v1/admin/nope", Some(&token), None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_no_store(&headers);
    assert_error(&error, "NOT_FOUND");
}

#[test]
fn failing_audit_and_down_database_are_503_and_change_nothing() {
    let app = app();
    let token = admin(&app);
    let before = doc(&app, &token);
    let audits = audit_count(&app);
    let entry = first_entry(&before);
    let path = entry_path(&id_of(&entry));
    let renamed = set(&entry, "/name", json!("Renamed"));

    app.store.master_data.fail_audit.store(true, Ordering::SeqCst);
    let (status, headers, error) =
        call(&app, Method::PUT, &path, Some(&token), Some(renamed.clone()));
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_no_store(&headers);
    assert_error(&error, "SERVICE_UNAVAILABLE");
    app.store.master_data.fail_audit.store(false, Ordering::SeqCst);
    assert_unchanged(&app, &token, &before, audits);

    app.store.master_data.db_down.store(true, Ordering::SeqCst);
    let writes = [
        (Method::POST, CARDS.to_string(), Some(entry.clone())),
        (Method::PUT, path.clone(), Some(renamed)),
        (Method::DELETE, path, None),
        (Method::PUT, META.to_string(), Some(meta_body(&before))),
    ];
    for (method, path, body) in writes {
        let (status, _, error) = call(&app, method.clone(), &path, Some(&token), body);
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{method} {path}");
        assert_error(&error, "SERVICE_UNAVAILABLE");
    }
    app.store.master_data.db_down.store(false, Ordering::SeqCst);
    assert_unchanged(&app, &token, &before, audits);
}

#[test]
fn malformed_path_escape_is_404() {
    let app = app();
    let token = admin(&app);
    let (status, headers, error) = call(
        &app,
        Method::DELETE,
        "/v1/admin/daily-cards/%FF",
        Some(&token),
        None,
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_no_store(&headers);
    assert_error(&error, "NOT_FOUND");
}
```

## 4. Red (run before implementing)
```bash
cargo test -p backend-admin --test spec_002b daily
```
Expected: the file compiles (this also proves the `common.rs` edit of section 2 compiles). 20 of the 23 tests FAIL with status mismatches at their first write call, such as `left: 405, right: 201` (POST on `daily-cards`), `left: 404, right: 204` (DELETE) or `left: 404, right: 200` (PUT on an entry or on `daily-metadata`), because the write routes do not exist yet. No test fails with `left: 401`: every token from `admin()` is valid at the moved clock, so the `doc()` GET after `set_clock` answers 200. A `left: 401, right: 200` at a `doc()` call means the `common.rs` edit or `TOKEN_VALID_UNTIL` is wrong. Three tests pass already, because the fallback and the body cap answer the same status before the routes exist: `update_and_delete_of_unknown_entries_are_404`, `oversized_body_is_413` and `malformed_path_escape_is_404`. They guard the behavior after the wiring. If the file does not compile, check A13 first (the `common` helper names and signatures), then report.

## 5. Implementation

### File: `admin/src/master_data/routes/daily.rs` (replace p1's `use` block with this one, then add the code below p1's handler)
```rust
use crate::error::AppError;
use crate::master_data::extract::MasterJson;
use crate::master_data::model::{DailyCardWrite, DailyMetadataWrite};
use crate::master_data::routes::{respond, write_ctx};
use crate::middleware::auth::RequireAdmin;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
```

```rust
// ---- Daily writes (SPEC-002b p4) ---------------------------------------------------------

fn write_routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/daily-cards", post(create_daily_card))
        .route(
            "/v1/admin/daily-cards/{card_id}",
            put(update_daily_card).delete(delete_daily_card),
        )
        .route("/v1/admin/daily-metadata", put(update_daily_metadata))
}

/// A path that cannot be decoded names no entry, so it is a 404 in the error envelope.
fn path_key(path: Result<Path<String>, PathRejection>) -> Result<String, AppError> {
    path.map(|Path(key)| key)
        .map_err(|_| AppError::not_found("Daily card entry not found."))
}

async fn create_daily_card(
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    MasterJson(body): MasterJson<DailyCardWrite>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.create_daily_card(&ctx, body).await {
        Ok(record) => (StatusCode::CREATED, Json(record)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn update_daily_card(
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    path: Result<Path<String>, PathRejection>,
    MasterJson(body): MasterJson<DailyCardWrite>,
) -> Response {
    let key = match path_key(path) {
        Ok(key) => key,
        Err(err) => return err.into_response_with_request_id(&req_id.0),
    };
    if body.card_id != key {
        return AppError::validation_failed("card_id must equal the path key.")
            .into_response_with_request_id(&req_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.update_daily_card(&ctx, &key, body).await {
        Ok(record) => (StatusCode::OK, Json(record)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn delete_daily_card(
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    path: Result<Path<String>, PathRejection>,
) -> Response {
    let key = match path_key(path) {
        Ok(key) => key,
        Err(err) => return err.into_response_with_request_id(&req_id.0),
    };
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.delete_daily_card(&ctx, &key).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}

async fn update_daily_metadata(
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RequireAdmin(caller): RequireAdmin,
    MasterJson(body): MasterJson<DailyMetadataWrite>,
) -> Response {
    let ctx = write_ctx(&ports, &caller, &req_id);
    match ports.master_data.update_daily_metadata(&ctx, body).await {
        Ok(record) => (StatusCode::OK, Json(record)).into_response(),
        Err(err) => err.into_response_with_request_id(&req_id.0),
    }
}
```

Then change the last expression of `pub fn routes() -> Router<AppPorts>` from `<existing expression>` to `<existing expression>.merge(write_routes())`. axum 0.8 merges method routers that share a path (GET and POST on `/v1/admin/daily-cards`). Leave p1's read handler (`get_admin_daily_cards`, which uses `respond`) untouched; the import block above is the p1 block plus the items p4 needs, so nothing is imported twice.

## 6. Green + Standards Check
```bash
cargo test -p backend-admin --test spec_002b daily
cargo test -p backend-admin --lib
cargo fmt --all
cargo fmt --all
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
make check
grep -n "allow(" admin/src/master_data/routes/daily.rs admin/tests/spec_002b/daily.rs
```
Expected: the 23 daily scenario tests pass (p1's, p2's and p3's scenario tests in the same binary may also match the filter `daily` only if they contain that word; they pass too). `cargo test --lib` stays green. `fmt --check` prints nothing, clippy and `make check` report no warnings or errors, the grep prints nothing. If a test fails on a version example (`2026-10-20`, `daily-v1-draft-2026-10-2`), p1's `bump_version` differs from the SPEC-002b rule (A5): report it, do not change the expected values.
