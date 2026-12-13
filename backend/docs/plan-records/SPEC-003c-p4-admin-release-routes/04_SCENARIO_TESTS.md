---
model: sonnet
effort: medium
reason: "Test-only task with complete code; checks HTTP status and bodies of the upload, review and publication scenarios over p3's memory adapter."
---

# Task 04: Host scenario tests for upload, review, confirmation, readiness, publication and rollback

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, green, standards check. This task adds no production code.
  4. Never revert, stash, clean or reformat files outside this task's list.

Paths are relative to `backend/`. Use the lean cargo environment from task 01.

Scope: p3 is the primary owner of store behavior (real D1 and memory). These tests prove the HTTP status, code, `details` and body of each scenario through `build_router` on `MemoryStore` (Shared Contract 3.4: "p4 proves the HTTP status and body of each"). Scenario numbers follow SPEC-003c section 5 (Upload 4 to 13, Review 14 to 21, Readiness 22 to 29). Scenario 9 (evidence keep and drop), 28 (failed switch) and the audit scenarios 38 and 39 need store internals and are tested by p3 only.

## 1. Action Items
- [ ] Add `mod fixture; mod publication; mod review; mod upload;` to `admin/tests/spec_003c_releases/main.rs`.
- [ ] Create `fixture.rs`, `upload.rs`, `review.rs`, `publication.rs` in `admin/tests/spec_003c_releases/`.
- [ ] Run (red check below), standards check.

## 2. Harness

### File: `admin/tests/spec_003c_releases/main.rs` (replace whole file)
```rust
//! SPEC-003c release routes through `build_router` on the memory adapters (plan p4).
//! Owner-only reading routes are tested by plan p5 in its own binary.

mod access;
mod common;
mod fixture;
mod publication;
mod review;
mod surface;
mod upload;
```

### File: `admin/tests/spec_003c_releases/fixture.rs`
```rust
//! The synthetic launch release of `engine-a/tests/readiness.rs` (78 seed cards, 6 love
//! statuses, the 16 launch contexts, every text, verdict, template and rule), which passes
//! the first-publication readiness check once every field is confirmed. No real reader data.

use crate::common::{TestApp, RELEASES};
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

const STATUSES: [&str; 6] = [
    "single",
    "crush",
    "talking",
    "complicated",
    "partnered",
    "ex_partner",
];
const TEMPLATES: [&str; 7] = [
    "past",
    "present",
    "future",
    "amplify",
    "cap",
    "confirm",
    "turn_after",
];
pub const ALL_GROUPS: [&str; 5] = ["love", "work", "money", "life", "rules"];

pub fn launch_release(id: &str) -> Value {
    let catalog: Value = serde_json::from_str(include_str!("../../../seed/cards.json")).unwrap();
    let cards: Vec<Value> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|card| json!({"card_key": card["id"], "display_name": "Synthetic card"}))
        .collect();
    assert_eq!(cards.len(), 78);
    let mut contexts = Vec::new();
    let mut verdicts = Vec::new();
    let mut base_rows = Vec::new();
    for (category, verdict_intents) in [
        (
            "love",
            ["commitment", "breakup", "reconcile", "contact", "feelings"].as_slice(),
        ),
        ("work", ["outcome"].as_slice()),
        ("money", ["outcome"].as_slice()),
        ("life", ["outcome"].as_slice()),
    ] {
        for intent in ["direction", "clarify"] {
            contexts.push(json!({"category": category, "intent": intent, "mode": "advice"}));
        }
        for intent in verdict_intents {
            contexts.push(json!({"category": category, "intent": intent, "mode": "verdict"}));
            for level in 1..=4 {
                verdicts.push(json!({"category": category, "intent": intent, "level": level, "text": "Synthetic verdict"}));
            }
        }
        for card in &cards {
            let texts: Vec<Value> = if category == "love" {
                STATUSES
                    .iter()
                    .map(|status| json!({"status_key": status, "keyword": "K", "meaning": "M", "advice": "A"}))
                    .collect()
            } else {
                vec![json!({"keyword": "K", "meaning": "M", "advice": "A"})]
            };
            base_rows.push(json!({"card_key": card["card_key"], "category": category, "score": 7, "texts": texts}));
        }
    }
    let templates: Vec<Value> = TEMPLATES
        .iter()
        .map(|key| json!({"key": key, "text": "{card} - {meaning}[[ ({person_trait})]]"}))
        .collect();
    json!({
        "schema_version": 1,
        "release_id": id,
        "cards": cards,
        "statuses": STATUSES.map(|status| json!({"status_key": status, "label": "Synthetic status"})),
        "contexts": contexts,
        "base_rows": base_rows,
        "templates": templates,
        "verdicts": verdicts,
        "rules": {
            "four_weights": {"numerators": {"past": 1, "present": 2, "future": 3, "expansion": 4}, "denominator": 10},
            "turn_weights": {"numerators": {"past": 2, "present": 3, "future": 5}, "denominator": 10},
            "bounds": {"low": {"numerator": 4, "denominator": 1}, "middle": {"numerator": 11, "denominator": 2}, "high": {"numerator": 7, "denominator": 1}}
        }
    })
}

pub fn bytes(doc: &Value) -> Vec<u8> {
    serde_json::to_vec(doc).unwrap()
}

fn card_keys(doc: &Value) -> Vec<String> {
    doc["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["card_key"].as_str().unwrap().to_string())
        .collect()
}

/// Records that belong to no group (D58): card display names, status labels, templates.
pub fn single_records(doc: &Value) -> Vec<String> {
    let mut records: Vec<String> = card_keys(doc)
        .into_iter()
        .map(|key| format!("cards/{key}"))
        .collect();
    records.extend(STATUSES.iter().map(|key| format!("statuses/{key}")));
    records.extend(TEMPLATES.iter().map(|key| format!("templates/{key}")));
    records
}

/// Every `work` record except the score record `base_rows/the-fool/work` (its texts record
/// is kept), so confirming these plus the other groups leaves exactly 1 of 312 base scores
/// unconfirmed (scenario 22).
pub fn work_records_without_the_fool_score(doc: &Value) -> Vec<String> {
    let mut records = Vec::new();
    for key in card_keys(doc) {
        if key != "the-fool" {
            records.push(format!("base_rows/{key}/work"));
        }
        records.push(format!("base_rows/{key}/work/texts/default"));
    }
    for intent in ["direction", "clarify", "outcome"] {
        records.push(format!("contexts/work/{intent}"));
    }
    for level in 1..=4 {
        records.push(format!("verdicts/work/outcome/{level}"));
    }
    records
}

/// Uploads the launch release `id` (revision 1), submits it (revision 2) and confirms every
/// group and single record at revision 2. Returns the confirmed count.
pub fn publishable(app: &TestApp, id: &str) -> u64 {
    let admin = app.admin();
    let doc = launch_release(id);
    let created = app.upload(&admin, id, "", bytes(&doc));
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.json);
    let submitted = app.call(
        Method::POST,
        &format!("{RELEASES}/{id}/submit"),
        &admin,
        Some(json!({"revision": 1})),
    );
    assert_eq!(submitted.json["revision"], 2, "{}", submitted.json);
    let confirmed = app.call(
        Method::POST,
        &format!("{RELEASES}/{id}/confirmations"),
        &admin,
        Some(json!({"revision": 2, "review_ref": "synthetic-review", "records": single_records(&doc), "groups": ALL_GROUPS})),
    );
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.json);
    confirmed.json["confirmed"].as_u64().unwrap()
}
```

## 3. Tests

### File: `admin/tests/spec_003c_releases/upload.rs`
```rust
//! Upload scenarios 4, 7, 8, 10 to 13 at the HTTP boundary.

use crate::common::{app, assert_error, assert_no_store, minimal_release, RELEASES};
use crate::fixture::{bytes, launch_release};
use axum::http::{Method, StatusCode};
use backend_engine_a::knowledge::parse_release_json;
use serde_json::json;

fn canonical(raw: &[u8]) -> Vec<u8> {
    parse_release_json(raw).unwrap().canonical_json()
}

#[test]
fn scenario_4_a_1_5_mb_release_becomes_draft_revision_1_and_downloads_equivalent() {
    let app = app();
    let admin = app.admin();
    let mut body = bytes(&launch_release("rel-big"));
    assert!(body.len() < 1_572_864);
    body.resize(1_572_864, b' ');
    let reply = app.upload(&admin, "rel-big", "", body.clone());
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json);
    assert_no_store(&reply);
    assert_eq!(reply.json, json!({"release_id": "rel-big", "state": "draft", "revision": 1}));
    let content = app.call(Method::GET, &format!("{RELEASES}/rel-big/content"), &admin, None);
    assert_eq!(content.status, StatusCode::OK);
    assert_eq!(content.json["revision"], 1);
    assert_eq!(content.json["state"], "draft");
    let downloaded = serde_json::to_vec(&content.json["release"]).unwrap();
    assert_eq!(canonical(&downloaded), canonical(&body));
}

#[test]
fn scenario_7_an_invalid_score_names_record_and_field_and_stores_nothing() {
    let app = app();
    let mut doc = launch_release("rel-bad");
    doc["base_rows"][0]["score"] = json!(11);
    let reply = app.upload(&app.admin(), "rel-bad", "", bytes(&doc));
    assert_error(&reply, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    let diagnostic = &reply.json["details"]["diagnostics"][0];
    assert_eq!(diagnostic["field"], "score");
    assert!(diagnostic["record"].as_str().unwrap().contains("base_rows/0"), "{diagnostic}");
    assert_eq!(diagnostic["code"], "invalid_value");
    assert_eq!(app.list()["releases"], json!([]));
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-bad"), &app.admin(), None);
    assert_error(&read, StatusCode::NOT_FOUND, "NOT_FOUND");
}

#[test]
fn scenario_8_a_body_release_id_that_differs_from_the_path_is_rejected() {
    let app = app();
    let reply = app.upload(&app.admin(), "rel-a", "", minimal_release("rel-other"));
    assert_error(&reply, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    assert_eq!(app.list()["releases"], json!([]));
}

#[test]
fn scenario_10_a_stale_revision_is_409_with_the_current_revision() {
    let app = app();
    let admin = app.admin();
    assert_eq!(app.upload(&admin, "rel-a", "", minimal_release("rel-a")).status, StatusCode::CREATED);
    let replaced = app.upload(&admin, "rel-a", "?revision=1", minimal_release("rel-a"));
    assert_eq!(replaced.status, StatusCode::OK, "{}", replaced.json);
    assert_eq!(replaced.json, json!({"release_id": "rel-a", "state": "draft", "revision": 2}));
    let stale = app.upload(&admin, "rel-a", "?revision=1", minimal_release("rel-a"));
    assert_error(&stale, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(stale.json["details"], json!({"current_revision": 2}));
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-a"), &admin, None);
    assert_eq!(read.json["revision"], 2);
}

#[test]
fn replacing_a_draft_without_a_revision_is_409_with_the_current_revision() {
    let app = app();
    let admin = app.admin();
    assert_eq!(app.upload(&admin, "rel-a", "", minimal_release("rel-a")).status, StatusCode::CREATED);
    let reply = app.upload(&admin, "rel-a", "", minimal_release("rel-a"));
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"current_revision": 1}));
}

#[test]
fn a_revision_for_a_new_id_is_404_and_creates_nothing() {
    let app = app();
    let reply = app.upload(&app.admin(), "rel-new", "?revision=1", minimal_release("rel-new"));
    assert_error(&reply, StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_eq!(app.list()["releases"], json!([]));
}

#[test]
fn scenario_11_a_new_draft_may_name_an_existing_source() {
    let app = app();
    let admin = app.admin();
    assert_eq!(app.upload(&admin, "rel-s", "", minimal_release("rel-s")).status, StatusCode::CREATED);
    let reply = app.upload(&admin, "rel-t", "?source=rel-s", minimal_release("rel-t"));
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json);
    assert_eq!(reply.json, json!({"release_id": "rel-t", "state": "draft", "revision": 1}));
}

#[test]
fn scenario_12_an_unknown_source_is_rejected_and_nothing_changes() {
    let app = app();
    let reply = app.upload(&app.admin(), "rel-t", "?source=rel-x", minimal_release("rel-t"));
    assert_error(&reply, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    assert_eq!(app.list()["releases"], json!([]));
}

#[test]
fn scenario_13_uploading_to_an_in_review_release_is_409_and_it_is_unchanged() {
    let app = app();
    let admin = app.admin();
    assert_eq!(app.upload(&admin, "rel-a", "", minimal_release("rel-a")).status, StatusCode::CREATED);
    let submitted = app.call(Method::POST, &format!("{RELEASES}/rel-a/submit"), &admin, Some(json!({"revision": 1})));
    assert_eq!(submitted.json["state"], "in_review");
    let reply = app.upload(&admin, "rel-a", "?revision=2", minimal_release("rel-a"));
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"state": "in_review"}));
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-a"), &admin, None);
    assert_eq!(read.json["state"], "in_review");
    assert_eq!(read.json["revision"], 2);
}
```

### File: `admin/tests/spec_003c_releases/review.rs`
```rust
//! Review, confirmation and deletion scenarios 14 to 21 at the HTTP boundary.

use crate::common::{app, assert_error, minimal_release, TestApp, RELEASES};
use crate::fixture::{bytes, launch_release};
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn post(app: &TestApp, id: &str, action: &str, body: Value) -> crate::common::Reply {
    app.call(Method::POST, &format!("{RELEASES}/{id}/{action}"), &app.admin(), Some(body))
}

/// Launch release `id` uploaded (revision 1) and submitted (revision 2).
fn launch_in_review(app: &TestApp, id: &str) {
    let created = app.upload(&app.admin(), id, "", bytes(&launch_release(id)));
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.json);
    assert_eq!(post(app, id, "submit", json!({"revision": 1})).json["revision"], 2);
}

fn readiness(app: &TestApp, id: &str) -> Value {
    let read = app.call(Method::GET, &format!("{RELEASES}/{id}"), &app.admin(), None);
    assert_eq!(read.status, StatusCode::OK);
    read.json["readiness"].clone()
}

#[test]
fn scenario_14_submit_then_reopen_moves_state_and_revision() {
    let app = app();
    assert_eq!(app.upload(&app.admin(), "rel-a", "", minimal_release("rel-a")).status, StatusCode::CREATED);
    let submitted = post(&app, "rel-a", "submit", json!({"revision": 1}));
    assert_eq!(submitted.status, StatusCode::OK);
    assert_eq!(submitted.json, json!({"release_id": "rel-a", "state": "in_review", "revision": 2}));
    let reopened = post(&app, "rel-a", "reopen", json!({"revision": 2}));
    assert_eq!(reopened.status, StatusCode::OK);
    assert_eq!(reopened.json, json!({"release_id": "rel-a", "state": "draft", "revision": 3}));
}

#[test]
fn submit_and_reopen_with_a_stale_revision_are_409() {
    let app = app();
    assert_eq!(app.upload(&app.admin(), "rel-a", "", minimal_release("rel-a")).status, StatusCode::CREATED);
    let stale = post(&app, "rel-a", "submit", json!({"revision": 5}));
    assert_error(&stale, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(stale.json["details"], json!({"current_revision": 1}));
    let wrong_state = post(&app, "rel-a", "reopen", json!({"revision": 1}));
    assert_error(&wrong_state, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(wrong_state.json["details"], json!({"state": "draft"}));
}

#[test]
fn scenario_15_confirming_the_love_group_reports_a_count_and_keeps_the_revision() {
    let app = app();
    launch_in_review(&app, "rel-r");
    let before = readiness(&app, "rel-r");
    let reply = post(&app, "rel-r", "confirmations", json!({"revision": 2, "review_ref": "session-3", "groups": ["love"]}));
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json);
    assert_eq!(reply.json["release_id"], "rel-r");
    assert_eq!(reply.json["revision"], 2);
    let confirmed = reply.json["confirmed"].as_u64().unwrap();
    assert!(confirmed > 0);
    let after = readiness(&app, "rel-r");
    assert_eq!(
        before["unconfirmed"].as_u64().unwrap() - after["unconfirmed"].as_u64().unwrap(),
        confirmed
    );
    assert!(!reply.json.to_string().contains("session-3"));
}

#[test]
fn scenario_16_a_confirmation_naming_an_old_revision_is_409_and_records_nothing() {
    let app = app();
    let admin = app.admin();
    launch_in_review(&app, "rel-r");
    assert_eq!(post(&app, "rel-r", "reopen", json!({"revision": 2})).json["revision"], 3);
    let replaced = app.upload(&admin, "rel-r", "?revision=3", bytes(&launch_release("rel-r")));
    assert_eq!(replaced.json["revision"], 4, "{}", replaced.json);
    assert_eq!(post(&app, "rel-r", "submit", json!({"revision": 4})).json["revision"], 5);
    let before = readiness(&app, "rel-r");
    let reply = post(&app, "rel-r", "confirmations", json!({"revision": 2, "review_ref": "session-3", "groups": ["love"]}));
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"current_revision": 5}));
    assert_eq!(readiness(&app, "rel-r"), before);
}

#[test]
fn scenario_17_confirming_a_draft_is_409() {
    let app = app();
    assert_eq!(app.upload(&app.admin(), "rel-d", "", bytes(&launch_release("rel-d"))).status, StatusCode::CREATED);
    let before = readiness(&app, "rel-d");
    let reply = post(&app, "rel-d", "confirmations", json!({"revision": 1, "review_ref": "s-1", "groups": ["love"]}));
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"state": "draft"}));
    assert_eq!(readiness(&app, "rel-d"), before);
}

#[test]
fn scenario_18_the_rules_group_confirms_exactly_the_three_rules() {
    let app = app();
    launch_in_review(&app, "rel-r");
    let reply = post(&app, "rel-r", "confirmations", json!({"revision": 2, "review_ref": "s-rules", "groups": ["rules"]}));
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json);
    assert_eq!(reply.json["confirmed"], 3);
}

#[test]
fn scenario_19_a_129_byte_review_ref_is_rejected_and_128_bytes_is_accepted() {
    let app = app();
    launch_in_review(&app, "rel-r");
    let before = readiness(&app, "rel-r");
    let long = post(&app, "rel-r", "confirmations", json!({"revision": 2, "review_ref": "a".repeat(129), "groups": ["rules"]}));
    assert_error(&long, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    assert!(long.json["message"].as_str().unwrap().contains("review_ref"));
    assert_eq!(readiness(&app, "rel-r"), before);
    let max = post(&app, "rel-r", "confirmations", json!({"revision": 2, "review_ref": "a".repeat(128), "groups": ["rules"]}));
    assert_eq!(max.status, StatusCode::OK, "{}", max.json);
}

#[test]
fn unknown_records_groups_and_empty_selections_are_rejected_and_record_nothing() {
    let app = app();
    launch_in_review(&app, "rel-r");
    let before = readiness(&app, "rel-r");
    for body in [
        json!({"revision": 2, "review_ref": "s", "groups": ["career"]}),
        json!({"revision": 2, "review_ref": "s"}),
        json!({"revision": 2, "review_ref": "s", "groups": ["love"], "actor_id": "forged"}),
    ] {
        let reply = post(&app, "rel-r", "confirmations", body.clone());
        assert_error(&reply, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    }
    // The store, not the route, knows the record names: an unknown record is `UnconfirmableField`,
    // which the Shared Contract maps to 409 `CONFLICT` (p1 `resolve_selection`).
    let unknown = post(&app, "rel-r", "confirmations", json!({"revision": 2, "review_ref": "s", "records": ["nope/unknown"]}));
    assert_error(&unknown, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(readiness(&app, "rel-r"), before);
}

#[test]
fn scenario_20_deleting_a_draft_with_its_revision_removes_it() {
    let app = app();
    let admin = app.admin();
    assert_eq!(app.upload(&admin, "rel-a", "", minimal_release("rel-a")).status, StatusCode::CREATED);
    let reply = app.call(Method::DELETE, &format!("{RELEASES}/rel-a?revision=1"), &admin, None);
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    assert_eq!(reply.json, Value::Null);
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-a"), &admin, None);
    assert_error(&read, StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_eq!(app.list()["releases"], json!([]));
}

#[test]
fn deleting_with_a_stale_or_missing_revision_is_rejected() {
    let app = app();
    let admin = app.admin();
    assert_eq!(app.upload(&admin, "rel-a", "", minimal_release("rel-a")).status, StatusCode::CREATED);
    let stale = app.call(Method::DELETE, &format!("{RELEASES}/rel-a?revision=9"), &admin, None);
    assert_error(&stale, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(stale.json["details"], json!({"current_revision": 1}));
    let missing = app.call(Method::DELETE, &format!("{RELEASES}/rel-a"), &admin, None);
    assert_error(&missing, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    let unknown = app.call(Method::DELETE, &format!("{RELEASES}/rel-x?revision=1"), &admin, None);
    assert_error(&unknown, StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_eq!(app.list()["releases"][0]["revision"], 1);
}

#[test]
fn scenario_21_deleting_an_in_review_release_is_409_and_it_remains() {
    let app = app();
    let admin = app.admin();
    assert_eq!(app.upload(&admin, "rel-a", "", minimal_release("rel-a")).status, StatusCode::CREATED);
    assert_eq!(post(&app, "rel-a", "submit", json!({"revision": 1})).status, StatusCode::OK);
    let reply = app.call(Method::DELETE, &format!("{RELEASES}/rel-a?revision=2"), &admin, None);
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"state": "in_review"}));
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-a"), &admin, None);
    assert_eq!(read.status, StatusCode::OK);
}
```

### File: `admin/tests/spec_003c_releases/publication.rs`
```rust
//! Readiness, publication and rollback scenarios 22 to 27 and 29 at the HTTP boundary.

use crate::common::{app, assert_error, assert_no_store, minimal_release, Reply, TestApp, RELEASES};
use crate::fixture::{
    bytes, launch_release, publishable, single_records, work_records_without_the_fool_score,
};
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn owner_post(app: &TestApp, id: &str, action: &str, body: Value) -> Reply {
    app.call(Method::POST, &format!("{RELEASES}/{id}/{action}"), &app.owner(), Some(body))
}

fn publish(app: &TestApp, id: &str, revision: u64, active: Value) -> Reply {
    owner_post(app, id, "publish", json!({"revision": revision, "active": active}))
}

fn rollback(app: &TestApp, id: &str, active: Value) -> Reply {
    owner_post(app, id, "rollback", json!({"active": active}))
}

fn none() -> Value {
    json!({"release_id": null, "generation": 0})
}

fn active(id: &str, generation: u64) -> Value {
    json!({"release_id": id, "generation": generation})
}

fn state_of(list: &Value, id: &str) -> Value {
    list["releases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["release_id"] == id)
        .map(|r| r["state"].clone())
        .unwrap_or(Value::Null)
}

/// `rel-a` published as the first release (active `rel-a` at generation 1).
fn first_published(app: &TestApp) {
    publishable(app, "rel-a");
    let reply = publish(app, "rel-a", 2, none());
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json);
}

#[test]
fn scenario_22_one_unconfirmed_base_score_is_reported_and_blocks_publication() {
    let app = app();
    let admin = app.admin();
    let doc = launch_release("rel-r");
    assert_eq!(app.upload(&admin, "rel-r", "", bytes(&doc)).status, StatusCode::CREATED);
    let submit = app.call(Method::POST, &format!("{RELEASES}/rel-r/submit"), &admin, Some(json!({"revision": 1})));
    assert_eq!(submit.json["revision"], 2);
    let mut records = single_records(&doc);
    records.extend(work_records_without_the_fool_score(&doc));
    let confirm = app.call(
        Method::POST,
        &format!("{RELEASES}/rel-r/confirmations"),
        &admin,
        Some(json!({"revision": 2, "review_ref": "s-22", "records": records, "groups": ["love", "money", "life", "rules"]})),
    );
    assert_eq!(confirm.status, StatusCode::OK, "{}", confirm.json);
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-r"), &admin, None);
    let readiness = read.json["readiness"].clone();
    assert_eq!(readiness["missing"], 0, "{readiness}");
    assert_eq!(readiness["unconfirmed"], 1, "{readiness}");
    assert_eq!(
        readiness["issues"],
        json!([{"code": "unconfirmed", "record": "base_rows/the-fool/work", "field": "score"}])
    );
    let reply = publish(&app, "rel-r", 2, none());
    assert_error(&reply, StatusCode::CONFLICT, "RELEASE_NOT_READY");
    assert_eq!(reply.json["details"], json!({"readiness": readiness}));
    let list = app.list();
    assert_eq!(list["active"], none());
    assert_eq!(state_of(&list, "rel-r"), "in_review");
}

#[test]
fn scenario_24_the_first_publication_becomes_active_at_generation_1() {
    let app = app();
    publishable(&app, "rel-a");
    let reply = publish(&app, "rel-a", 2, none());
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json);
    assert_no_store(&reply);
    assert_eq!(reply.json, json!({"active": active("rel-a", 1)}));
    let list = app.list();
    assert_eq!(list["active"], active("rel-a", 1));
    assert_eq!(state_of(&list, "rel-a"), "published");
}

#[test]
fn scenario_23_publishing_against_the_viewed_active_release_switches_to_the_next_generation() {
    let app = app();
    first_published(&app);
    publishable(&app, "rel-b");
    let reply = publish(&app, "rel-b", 2, active("rel-a", 1));
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json);
    assert_eq!(reply.json, json!({"active": active("rel-b", 2)}));
    let list = app.list();
    assert_eq!(list["active"], active("rel-b", 2));
    assert_eq!(state_of(&list, "rel-a"), "published");
    assert_eq!(state_of(&list, "rel-b"), "published");
}

#[test]
fn scenario_25_a_second_tab_with_a_stale_active_release_is_409_and_the_first_publish_stays() {
    let app = app();
    first_published(&app);
    publishable(&app, "rel-r");
    publishable(&app, "rel-q");
    let tab_1 = publish(&app, "rel-r", 2, active("rel-a", 1));
    assert_eq!(tab_1.status, StatusCode::OK, "{}", tab_1.json);
    let tab_2 = publish(&app, "rel-q", 2, active("rel-a", 1));
    assert_error(&tab_2, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(tab_2.json["details"], json!({"current_revision": 2, "active": active("rel-r", 2)}));
    let list = app.list();
    assert_eq!(list["active"], active("rel-r", 2));
    assert_eq!(state_of(&list, "rel-q"), "in_review");
}

#[test]
fn publishing_with_a_stale_revision_is_409_and_changes_nothing() {
    let app = app();
    publishable(&app, "rel-a");
    let reply = publish(&app, "rel-a", 1, none());
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"current_revision": 2}));
    assert_eq!(app.list()["active"], none());
}

#[test]
fn scenario_26_rolling_back_to_a_published_release_makes_it_active() {
    let app = app();
    first_published(&app);
    publishable(&app, "rel-b");
    assert_eq!(publish(&app, "rel-b", 2, active("rel-a", 1)).status, StatusCode::OK);
    let reply = rollback(&app, "rel-a", active("rel-b", 2));
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json);
    assert_eq!(reply.json, json!({"active": active("rel-a", 3)}));
    assert_eq!(app.list()["active"], active("rel-a", 3));
}

#[test]
fn rolling_back_with_a_stale_active_release_is_409() {
    let app = app();
    first_published(&app);
    publishable(&app, "rel-b");
    assert_eq!(publish(&app, "rel-b", 2, active("rel-a", 1)).status, StatusCode::OK);
    let reply = rollback(&app, "rel-a", active("rel-a", 1));
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"current_revision": 2, "active": active("rel-b", 2)}));
    assert_eq!(app.list()["active"], active("rel-b", 2));
}

#[test]
fn scenario_27_rolling_back_to_a_draft_is_rejected_and_the_active_release_stays() {
    let app = app();
    first_published(&app);
    assert_eq!(app.upload(&app.admin(), "rel-d", "", minimal_release("rel-d")).status, StatusCode::CREATED);
    let reply = rollback(&app, "rel-d", active("rel-a", 1));
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(app.list()["active"], active("rel-a", 1));
    let unknown = rollback(&app, "rel-x", active("rel-a", 1));
    assert_error(&unknown, StatusCode::NOT_FOUND, "NOT_FOUND");
}

#[test]
fn scenario_29_a_published_release_cannot_be_edited_or_deleted() {
    let app = app();
    let admin = app.admin();
    first_published(&app);
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-a"), &admin, None);
    let revision = read.json["revision"].as_u64().unwrap();
    let content_before = app.call(Method::GET, &format!("{RELEASES}/rel-a/content"), &admin, None).json;
    let upload = app.upload(&admin, "rel-a", &format!("?revision={revision}"), minimal_release("rel-a"));
    assert_error(&upload, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(upload.json["details"], json!({"state": "published"}));
    let delete = app.call(Method::DELETE, &format!("{RELEASES}/rel-a?revision={revision}"), &admin, None);
    assert_error(&delete, StatusCode::CONFLICT, "CONFLICT");
    for action in ["submit", "reopen"] {
        let reply = app.call(Method::POST, &format!("{RELEASES}/rel-a/{action}"), &admin, Some(json!({"revision": revision})));
        assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    }
    let content_after = app.call(Method::GET, &format!("{RELEASES}/rel-a/content"), &admin, None).json;
    assert_eq!(content_after, content_before);
    assert_eq!(app.list()["active"], active("rel-a", 1));
}

#[test]
fn publish_bodies_with_an_inconsistent_active_pair_are_400() {
    let app = app();
    publishable(&app, "rel-a");
    for pair in [
        json!({"release_id": null, "generation": 3}),
        json!({"release_id": "rel-a", "generation": 0}),
        json!({"release_id": "BAD", "generation": 1}),
    ] {
        let reply = publish(&app, "rel-a", 2, pair);
        assert_error(&reply, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    }
    assert_eq!(app.list()["active"], none());
}
```

`Reply` is `pub` in `common.rs` (task 03), so `crate::common::Reply` resolves.

## 4. Red (the tests are new; the behavior already exists)

```bash
cd backend && cargo test -p backend-admin --test spec_003c_releases --locked 2>&1 | grep -E "^test |test result"
```

These tests check behavior that p3 (store) and task 03 (routes) already implement, so a correct tree passes at the first run. To confirm the tests can fail, run this mutation check once and revert it: in `admin/src/knowledge/http_error.rs` change the `StoreError::StaleRevision { current }` arm's details key from `"current_revision"` to `"revision"`, rerun the command and expect FAIL in `scenario_10_a_stale_revision_is_409_with_the_current_revision`, `scenario_16_...`, `deleting_with_a_stale_or_missing_revision_is_rejected`, `submit_and_reopen_with_a_stale_revision_are_409` and `publishing_with_a_stale_revision_is_409_and_changes_nothing`; then restore the line exactly as task 01 wrote it (`"current_revision"`) and rerun until green.

## 5. Implementation
None (test-only task).

## 6. Green + Standards Check

```bash
cd backend && cargo test -p backend-admin --test spec_003c_releases --locked 2>&1 | grep -E "^test |test result"
cargo fmt --all && cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
```

Expected: 44 tests pass (14 from task 03, `upload` 9, `review` 11, `publication` 10). fmt and clippy clean.

A failing assertion on store behavior (for example `confirmed` for the `rules` group is not 3, the `work` records do not leave exactly one unconfirmed score, a stale-active body lacks `details.active`, or the rollback generation is not 3) is a defect in p3's memory adapter or in p1's group resolution, or a difference from the assumptions in `00_OVERVIEW.md` (A3 to A8). Stop and report it with the failing test name and output; do not edit the assertion.
