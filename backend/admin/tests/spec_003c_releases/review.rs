//! Review, confirmation and deletion scenarios 14 to 21 at the HTTP boundary.

use crate::common::{app, assert_error, minimal_release, TestApp, RELEASES};
use crate::fixture::{bytes, launch_release};
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn post(app: &TestApp, id: &str, action: &str, body: Value) -> crate::common::Reply {
    app.call(
        Method::POST,
        &format!("{RELEASES}/{id}/{action}"),
        &app.admin(),
        Some(body),
    )
}

/// Launch release `id` uploaded (revision 1) and submitted (revision 2).
fn launch_in_review(app: &TestApp, id: &str) {
    let created = app.upload(&app.admin(), id, "", bytes(&launch_release(id)));
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.json);
    assert_eq!(
        post(app, id, "submit", json!({"revision": 1})).json["revision"],
        2
    );
}

fn readiness(app: &TestApp, id: &str) -> Value {
    let read = app.call(Method::GET, &format!("{RELEASES}/{id}"), &app.admin(), None);
    assert_eq!(read.status, StatusCode::OK);
    read.json["readiness"].clone()
}

#[test]
fn scenario_14_submit_then_reopen_moves_state_and_revision() {
    let app = app();
    assert_eq!(
        app.upload(&app.admin(), "rel-a", "", minimal_release("rel-a"))
            .status,
        StatusCode::CREATED
    );
    let submitted = post(&app, "rel-a", "submit", json!({"revision": 1}));
    assert_eq!(submitted.status, StatusCode::OK);
    assert_eq!(
        submitted.json,
        json!({"release_id": "rel-a", "state": "in_review", "revision": 2})
    );
    let reopened = post(&app, "rel-a", "reopen", json!({"revision": 2}));
    assert_eq!(reopened.status, StatusCode::OK);
    assert_eq!(
        reopened.json,
        json!({"release_id": "rel-a", "state": "draft", "revision": 3})
    );
}

#[test]
fn submit_and_reopen_with_a_stale_revision_are_409() {
    let app = app();
    assert_eq!(
        app.upload(&app.admin(), "rel-a", "", minimal_release("rel-a"))
            .status,
        StatusCode::CREATED
    );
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
    let reply = post(
        &app,
        "rel-r",
        "confirmations",
        json!({"revision": 2, "review_ref": "session-3", "groups": ["love"]}),
    );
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
    assert_eq!(
        post(&app, "rel-r", "reopen", json!({"revision": 2})).json["revision"],
        3
    );
    let replaced = app.upload(
        &admin,
        "rel-r",
        "?revision=3",
        bytes(&launch_release("rel-r")),
    );
    assert_eq!(replaced.json["revision"], 4, "{}", replaced.json);
    assert_eq!(
        post(&app, "rel-r", "submit", json!({"revision": 4})).json["revision"],
        5
    );
    let before = readiness(&app, "rel-r");
    let reply = post(
        &app,
        "rel-r",
        "confirmations",
        json!({"revision": 2, "review_ref": "session-3", "groups": ["love"]}),
    );
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"current_revision": 5}));
    assert_eq!(readiness(&app, "rel-r"), before);
}

#[test]
fn scenario_17_confirming_a_draft_is_409() {
    let app = app();
    assert_eq!(
        app.upload(&app.admin(), "rel-d", "", bytes(&launch_release("rel-d")))
            .status,
        StatusCode::CREATED
    );
    let before = readiness(&app, "rel-d");
    let reply = post(
        &app,
        "rel-d",
        "confirmations",
        json!({"revision": 1, "review_ref": "s-1", "groups": ["love"]}),
    );
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"state": "draft"}));
    assert_eq!(readiness(&app, "rel-d"), before);
}

#[test]
fn scenario_18_the_rules_group_confirms_exactly_the_three_rules() {
    let app = app();
    launch_in_review(&app, "rel-r");
    let reply = post(
        &app,
        "rel-r",
        "confirmations",
        json!({"revision": 2, "review_ref": "s-rules", "groups": ["rules"]}),
    );
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.json);
    assert_eq!(reply.json["confirmed"], 3);
}

#[test]
fn scenario_19_a_129_byte_review_ref_is_rejected_and_128_bytes_is_accepted() {
    let app = app();
    launch_in_review(&app, "rel-r");
    let before = readiness(&app, "rel-r");
    let long = post(
        &app,
        "rel-r",
        "confirmations",
        json!({"revision": 2, "review_ref": "a".repeat(129), "groups": ["rules"]}),
    );
    assert_error(&long, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    assert!(long.json["message"]
        .as_str()
        .unwrap()
        .contains("review_ref"));
    assert_eq!(readiness(&app, "rel-r"), before);
    let max = post(
        &app,
        "rel-r",
        "confirmations",
        json!({"revision": 2, "review_ref": "a".repeat(128), "groups": ["rules"]}),
    );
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
    let unknown = post(
        &app,
        "rel-r",
        "confirmations",
        json!({"revision": 2, "review_ref": "s", "records": ["nope/unknown"]}),
    );
    assert_error(&unknown, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(readiness(&app, "rel-r"), before);
}

#[test]
fn scenario_20_deleting_a_draft_with_its_revision_removes_it() {
    let app = app();
    let admin = app.admin();
    assert_eq!(
        app.upload(&admin, "rel-a", "", minimal_release("rel-a"))
            .status,
        StatusCode::CREATED
    );
    let reply = app.call(
        Method::DELETE,
        &format!("{RELEASES}/rel-a?revision=1"),
        &admin,
        None,
    );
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
    assert_eq!(
        app.upload(&admin, "rel-a", "", minimal_release("rel-a"))
            .status,
        StatusCode::CREATED
    );
    let stale = app.call(
        Method::DELETE,
        &format!("{RELEASES}/rel-a?revision=9"),
        &admin,
        None,
    );
    assert_error(&stale, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(stale.json["details"], json!({"current_revision": 1}));
    let missing = app.call(Method::DELETE, &format!("{RELEASES}/rel-a"), &admin, None);
    assert_error(&missing, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    let unknown = app.call(
        Method::DELETE,
        &format!("{RELEASES}/rel-x?revision=1"),
        &admin,
        None,
    );
    assert_error(&unknown, StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_eq!(app.list()["releases"][0]["revision"], 1);
}

#[test]
fn scenario_21_deleting_an_in_review_release_is_409_and_it_remains() {
    let app = app();
    let admin = app.admin();
    assert_eq!(
        app.upload(&admin, "rel-a", "", minimal_release("rel-a"))
            .status,
        StatusCode::CREATED
    );
    assert_eq!(
        post(&app, "rel-a", "submit", json!({"revision": 1})).status,
        StatusCode::OK
    );
    let reply = app.call(
        Method::DELETE,
        &format!("{RELEASES}/rel-a?revision=2"),
        &admin,
        None,
    );
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"state": "in_review"}));
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-a"), &admin, None);
    assert_eq!(read.status, StatusCode::OK);
}
