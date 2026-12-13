//! Access scenarios 1 to 3 for the ten release operations, plus path ID handling.

use crate::common::{app, assert_error, assert_no_store, minimal_release, TestApp, RELEASES};
use axum::http::{Method, StatusCode};
use serde_json::json;

/// The ten release operations with a body each would accept.
fn operations() -> Vec<(Method, String, Option<Vec<u8>>)> {
    let r = format!("{RELEASES}/rel-a");
    let revision = || Some(br#"{"revision":1}"#.to_vec());
    vec![
        (Method::GET, RELEASES.to_string(), None),
        (Method::GET, r.clone(), None),
        (Method::GET, format!("{r}/content"), None),
        (Method::PUT, r.clone(), Some(minimal_release("rel-a"))),
        (Method::DELETE, format!("{r}?revision=1"), None),
        (Method::POST, format!("{r}/submit"), revision()),
        (Method::POST, format!("{r}/reopen"), revision()),
        (
            Method::POST,
            format!("{r}/confirmations"),
            Some(br#"{"revision":1,"review_ref":"s","groups":["love"]}"#.to_vec()),
        ),
        (
            Method::POST,
            format!("{r}/publish"),
            Some(br#"{"revision":1,"active":{"release_id":null,"generation":0}}"#.to_vec()),
        ),
        (
            Method::POST,
            format!("{r}/rollback"),
            Some(br#"{"active":{"release_id":null,"generation":0}}"#.to_vec()),
        ),
    ]
}

fn empty_list() -> serde_json::Value {
    json!({"releases": [], "active": {"release_id": null, "generation": 0}})
}

#[test]
fn scenario_1_every_release_operation_without_a_token_is_401_no_store() {
    let app = app();
    for (method, path, body) in operations() {
        let reply = app.send(method.clone(), &path, None, body, None);
        assert_error(&reply, StatusCode::UNAUTHORIZED, "UNAUTHORIZED");
        assert!(reply.json.get("details").is_none(), "{method} {path}");
    }
    assert_eq!(app.list(), empty_list());
}

fn in_review(app: &TestApp, token: &str, id: &str) {
    let created = app.upload(token, id, "", minimal_release(id));
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.json);
    let submitted = app.call(
        Method::POST,
        &format!("{RELEASES}/{id}/submit"),
        token,
        Some(json!({"revision": 1})),
    );
    assert_eq!(submitted.status, StatusCode::OK, "{}", submitted.json);
}

#[test]
fn scenario_2_admin_token_on_publish_and_rollback_is_403_and_changes_nothing() {
    let app = app();
    let admin = app.admin();
    in_review(&app, &admin, "rel-a");
    let before = app.list();
    let publish = app.call(
        Method::POST,
        &format!("{RELEASES}/rel-a/publish"),
        &admin,
        Some(json!({"revision": 2, "active": {"release_id": null, "generation": 0}})),
    );
    assert_error(&publish, StatusCode::FORBIDDEN, "FORBIDDEN");
    let rollback = app.call(
        Method::POST,
        &format!("{RELEASES}/rel-a/rollback"),
        &admin,
        Some(json!({"active": {"release_id": null, "generation": 0}})),
    );
    assert_error(&rollback, StatusCode::FORBIDDEN, "FORBIDDEN");
    let after = app.list();
    assert_eq!(after, before);
    assert_eq!(
        after["active"],
        json!({"release_id": null, "generation": 0})
    );
    assert_eq!(after["releases"][0]["state"], "in_review");
    assert_eq!(after["releases"][0]["revision"], 2);
}

#[test]
fn scenario_3_user_token_on_every_release_operation_is_403() {
    let app = app();
    let user = app.user();
    for (method, path, body) in operations() {
        let reply = app.send(method.clone(), &path, Some(&user), body, None);
        assert_error(&reply, StatusCode::FORBIDDEN, "FORBIDDEN");
    }
    assert_eq!(app.list(), empty_list());
}

#[test]
fn owner_and_admin_share_the_release_operations() {
    let app = app();
    let owner = app.owner();
    in_review(&app, &owner, "rel-o");
    let read = app.call(
        Method::GET,
        &format!("{RELEASES}/rel-o"),
        &app.admin(),
        None,
    );
    assert_eq!(read.status, StatusCode::OK);
    assert_no_store(&read);
    assert_eq!(read.json["release_id"], "rel-o");
    assert_eq!(read.json["state"], "in_review");
    assert_eq!(read.json["revision"], 2);
    for key in ["complete", "missing", "unconfirmed", "issues"] {
        assert!(read.json["readiness"].get(key).is_some(), "{key}");
    }
}

#[test]
fn invalid_path_ids_are_400_and_unknown_ids_are_404() {
    let app = app();
    let admin = app.admin();
    for path in [
        format!("{RELEASES}/BAD_ID"),
        format!("{RELEASES}/BAD_ID/content"),
    ] {
        let reply = app.call(Method::GET, &path, &admin, None);
        assert_error(&reply, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    }
    let bad_upload = app.upload(&admin, "BAD_ID", "", minimal_release("bad-id"));
    assert_error(&bad_upload, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    for path in [
        format!("{RELEASES}/nope"),
        format!("{RELEASES}/nope/content"),
    ] {
        let reply = app.call(Method::GET, &path, &admin, None);
        assert_error(&reply, StatusCode::NOT_FOUND, "NOT_FOUND");
    }
    assert_eq!(app.list(), empty_list());
}
