//! Readiness, publication and rollback scenarios 22 to 27 and 29 at the HTTP boundary.

use crate::common::{
    app, assert_error, assert_no_store, minimal_release, Reply, TestApp, RELEASES,
};
use crate::fixture::{
    bytes, launch_release, publishable, single_records, work_records_without_the_fool_score,
};
use axum::http::{Method, StatusCode};
use serde_json::{json, Value};

fn owner_post(app: &TestApp, id: &str, action: &str, body: Value) -> Reply {
    app.call(
        Method::POST,
        &format!("{RELEASES}/{id}/{action}"),
        &app.owner(),
        Some(body),
    )
}

fn publish(app: &TestApp, id: &str, revision: u64, active: Value) -> Reply {
    owner_post(
        app,
        id,
        "publish",
        json!({"revision": revision, "active": active}),
    )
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
    assert_eq!(
        app.upload(&admin, "rel-r", "", bytes(&doc)).status,
        StatusCode::CREATED
    );
    let submit = app.call(
        Method::POST,
        &format!("{RELEASES}/rel-r/submit"),
        &admin,
        Some(json!({"revision": 1})),
    );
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
    assert_eq!(
        tab_2.json["details"],
        json!({"current_revision": 2, "active": active("rel-r", 2)})
    );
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
    assert_eq!(
        publish(&app, "rel-b", 2, active("rel-a", 1)).status,
        StatusCode::OK
    );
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
    assert_eq!(
        publish(&app, "rel-b", 2, active("rel-a", 1)).status,
        StatusCode::OK
    );
    let reply = rollback(&app, "rel-a", active("rel-a", 1));
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(
        reply.json["details"],
        json!({"current_revision": 2, "active": active("rel-b", 2)})
    );
    assert_eq!(app.list()["active"], active("rel-b", 2));
}

#[test]
fn scenario_27_rolling_back_to_a_draft_is_rejected_and_the_active_release_stays() {
    let app = app();
    first_published(&app);
    assert_eq!(
        app.upload(&app.admin(), "rel-d", "", minimal_release("rel-d"))
            .status,
        StatusCode::CREATED
    );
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
    let content_before = app
        .call(
            Method::GET,
            &format!("{RELEASES}/rel-a/content"),
            &admin,
            None,
        )
        .json;
    let upload = app.upload(
        &admin,
        "rel-a",
        &format!("?revision={revision}"),
        minimal_release("rel-a"),
    );
    assert_error(&upload, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(upload.json["details"], json!({"state": "published"}));
    let delete = app.call(
        Method::DELETE,
        &format!("{RELEASES}/rel-a?revision={revision}"),
        &admin,
        None,
    );
    assert_error(&delete, StatusCode::CONFLICT, "CONFLICT");
    for action in ["submit", "reopen"] {
        let reply = app.call(
            Method::POST,
            &format!("{RELEASES}/rel-a/{action}"),
            &admin,
            Some(json!({"revision": revision})),
        );
        assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    }
    let content_after = app
        .call(
            Method::GET,
            &format!("{RELEASES}/rel-a/content"),
            &admin,
            None,
        )
        .json;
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
