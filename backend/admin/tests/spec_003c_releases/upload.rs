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
    assert_eq!(
        reply.json,
        json!({"release_id": "rel-big", "state": "draft", "revision": 1})
    );
    let content = app.call(
        Method::GET,
        &format!("{RELEASES}/rel-big/content"),
        &admin,
        None,
    );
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
    assert!(
        diagnostic["record"]
            .as_str()
            .unwrap()
            .contains("base_rows/0"),
        "{diagnostic}"
    );
    assert_eq!(diagnostic["code"], "invalid_value");
    assert_eq!(app.list()["releases"], json!([]));
    let read = app.call(
        Method::GET,
        &format!("{RELEASES}/rel-bad"),
        &app.admin(),
        None,
    );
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
    assert_eq!(
        app.upload(&admin, "rel-a", "", minimal_release("rel-a"))
            .status,
        StatusCode::CREATED
    );
    let replaced = app.upload(&admin, "rel-a", "?revision=1", minimal_release("rel-a"));
    assert_eq!(replaced.status, StatusCode::OK, "{}", replaced.json);
    assert_eq!(
        replaced.json,
        json!({"release_id": "rel-a", "state": "draft", "revision": 2})
    );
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
    assert_eq!(
        app.upload(&admin, "rel-a", "", minimal_release("rel-a"))
            .status,
        StatusCode::CREATED
    );
    let reply = app.upload(&admin, "rel-a", "", minimal_release("rel-a"));
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"current_revision": 1}));
}

#[test]
fn a_revision_for_a_new_id_is_404_and_creates_nothing() {
    let app = app();
    let reply = app.upload(
        &app.admin(),
        "rel-new",
        "?revision=1",
        minimal_release("rel-new"),
    );
    assert_error(&reply, StatusCode::NOT_FOUND, "NOT_FOUND");
    assert_eq!(app.list()["releases"], json!([]));
}

#[test]
fn scenario_11_a_new_draft_may_name_an_existing_source() {
    let app = app();
    let admin = app.admin();
    assert_eq!(
        app.upload(&admin, "rel-s", "", minimal_release("rel-s"))
            .status,
        StatusCode::CREATED
    );
    let reply = app.upload(&admin, "rel-t", "?source=rel-s", minimal_release("rel-t"));
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json);
    assert_eq!(
        reply.json,
        json!({"release_id": "rel-t", "state": "draft", "revision": 1})
    );
}

#[test]
fn scenario_12_an_unknown_source_is_rejected_and_nothing_changes() {
    let app = app();
    let reply = app.upload(
        &app.admin(),
        "rel-t",
        "?source=rel-x",
        minimal_release("rel-t"),
    );
    assert_error(&reply, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    assert_eq!(app.list()["releases"], json!([]));
}

#[test]
fn scenario_13_uploading_to_an_in_review_release_is_409_and_it_is_unchanged() {
    let app = app();
    let admin = app.admin();
    assert_eq!(
        app.upload(&admin, "rel-a", "", minimal_release("rel-a"))
            .status,
        StatusCode::CREATED
    );
    let submitted = app.call(
        Method::POST,
        &format!("{RELEASES}/rel-a/submit"),
        &admin,
        Some(json!({"revision": 1})),
    );
    assert_eq!(submitted.json["state"], "in_review");
    let reply = app.upload(&admin, "rel-a", "?revision=2", minimal_release("rel-a"));
    assert_error(&reply, StatusCode::CONFLICT, "CONFLICT");
    assert_eq!(reply.json["details"], json!({"state": "in_review"}));
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-a"), &admin, None);
    assert_eq!(read.json["state"], "in_review");
    assert_eq!(read.json["revision"], 2);
}
