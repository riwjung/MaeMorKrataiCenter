//! Upload cap (scenarios 5 and 6), CORS, 405, `no-store` and upload query rules.

use crate::common::{
    app, assert_error, assert_no_store, minimal_release, padded_release, ORIGIN, RELEASES,
};
use axum::http::{header, Method, StatusCode};
use serde_json::json;

const CAP: usize = 2_097_152;

#[test]
fn scenario_5_upload_of_2097153_bytes_is_413_and_no_release_exists() {
    let app = app();
    let reply = app.upload(
        &app.admin(),
        "rel-big",
        "",
        padded_release("rel-big", CAP + 1),
    );
    assert_error(&reply, StatusCode::PAYLOAD_TOO_LARGE, "PAYLOAD_TOO_LARGE");
    assert_eq!(app.list()["releases"], json!([]));
    let read = app.call(
        Method::GET,
        &format!("{RELEASES}/rel-big"),
        &app.admin(),
        None,
    );
    assert_error(&read, StatusCode::NOT_FOUND, "NOT_FOUND");
}

#[test]
fn upload_of_exactly_2097152_bytes_is_accepted() {
    let app = app();
    let reply = app.upload(&app.admin(), "rel-cap", "", padded_release("rel-cap", CAP));
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.json);
    assert_no_store(&reply);
    assert_eq!(
        reply.json,
        json!({"release_id": "rel-cap", "state": "draft", "revision": 1})
    );
}

#[test]
fn scenario_6_seventy_kilobyte_bodies_on_other_admin_write_routes_are_413() {
    let app = app();
    let admin = app.admin();
    let created = app.upload(&admin, "rel-a", "", minimal_release("rel-a"));
    assert_eq!(created.status, StatusCode::CREATED);
    let pad = "a".repeat(70 * 1024);
    let body = |prefix: &str| format!(r#"{{{prefix}"pad":"{pad}"}}"#).into_bytes();
    let cases = [
        (
            Method::POST,
            format!("{RELEASES}/rel-a/submit"),
            body(r#""revision":1,"#),
            admin.clone(),
        ),
        (
            Method::POST,
            format!("{RELEASES}/rel-a/reopen"),
            body(r#""revision":1,"#),
            admin.clone(),
        ),
        (
            Method::POST,
            format!("{RELEASES}/rel-a/confirmations"),
            body(r#""revision":1,"#),
            admin.clone(),
        ),
        (
            Method::POST,
            format!("{RELEASES}/rel-a/publish"),
            body(r#""revision":1,"#),
            app.owner(),
        ),
        (
            Method::POST,
            format!("{RELEASES}/rel-a/rollback"),
            body(""),
            app.owner(),
        ),
        (
            Method::POST,
            "/v1/admin/categories".to_string(),
            body(""),
            admin.clone(),
        ),
        (
            Method::PUT,
            "/v1/admin/cards/the-fool".to_string(),
            body(""),
            admin.clone(),
        ),
    ];
    for (method, path, bytes, token) in cases {
        assert!(bytes.len() > 70 * 1024);
        let reply = app.send(method.clone(), &path, Some(&token), Some(bytes), None);
        assert_error(&reply, StatusCode::PAYLOAD_TOO_LARGE, "PAYLOAD_TOO_LARGE");
    }
    let after = app.list();
    assert_eq!(after["releases"][0]["state"], "draft");
    assert_eq!(after["releases"][0]["revision"], 1);
}

#[test]
fn oversize_upload_from_an_allowed_origin_keeps_cors_and_security_headers() {
    let app = app();
    let reply = app.send(
        Method::PUT,
        &format!("{RELEASES}/rel-big"),
        Some(&app.admin()),
        Some(padded_release("rel-big", CAP + 1)),
        Some(ORIGIN),
    );
    assert_error(&reply, StatusCode::PAYLOAD_TOO_LARGE, "PAYLOAD_TOO_LARGE");
    assert_eq!(reply.headers[header::ACCESS_CONTROL_ALLOW_ORIGIN], ORIGIN);
    assert_eq!(reply.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
}

#[test]
fn preflight_on_release_routes_allows_put_and_delete() {
    let app = app();
    let reply = app.send(
        Method::OPTIONS,
        &format!("{RELEASES}/rel-a"),
        None,
        None,
        Some(ORIGIN),
    );
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let methods = reply.headers[header::ACCESS_CONTROL_ALLOW_METHODS]
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        methods.contains("PUT") && methods.contains("DELETE"),
        "{methods}"
    );
}

#[test]
fn unsupported_methods_on_release_paths_are_405_with_allow() {
    let app = app();
    let admin = app.admin();
    let cases = [
        (Method::PATCH, format!("{RELEASES}/rel-a"), "PUT"),
        (Method::POST, RELEASES.to_string(), "GET"),
        (Method::GET, format!("{RELEASES}/rel-a/submit"), "POST"),
        (Method::DELETE, format!("{RELEASES}/rel-a/content"), "GET"),
        (Method::GET, format!("{RELEASES}/rel-a/publish"), "POST"),
    ];
    for (method, path, allowed) in cases {
        let reply = app.send(method.clone(), &path, Some(&admin), None, None);
        assert_error(&reply, StatusCode::METHOD_NOT_ALLOWED, "METHOD_NOT_ALLOWED");
        let allow = reply.headers[header::ALLOW].to_str().unwrap().to_string();
        assert!(allow.contains(allowed), "{method} {path}: {allow}");
    }
}

#[test]
fn successful_release_responses_are_no_store() {
    let app = app();
    let admin = app.admin();
    let created = app.upload(&admin, "rel-a", "", minimal_release("rel-a"));
    assert_eq!(created.status, StatusCode::CREATED);
    assert_no_store(&created);
    for path in [
        RELEASES.to_string(),
        format!("{RELEASES}/rel-a"),
        format!("{RELEASES}/rel-a/content"),
    ] {
        let reply = app.call(Method::GET, &path, &admin, None);
        assert_eq!(reply.status, StatusCode::OK, "{path}");
        assert_no_store(&reply);
    }
    let content = app.call(
        Method::GET,
        &format!("{RELEASES}/rel-a/content"),
        &admin,
        None,
    );
    assert_eq!(content.json["release_id"], "rel-a");
    assert_eq!(content.json["state"], "draft");
    assert_eq!(content.json["revision"], 1);
    assert_eq!(content.json["release"]["release_id"], "rel-a");
}

#[test]
fn upload_query_rules_are_validation_failed_and_change_nothing() {
    let app = app();
    let admin = app.admin();
    for query in [
        "?revision=1&source=rel-s",
        "?foo=1",
        "?revision=0",
        "?source=BAD",
    ] {
        let reply = app.upload(&admin, "rel-q", query, minimal_release("rel-q"));
        assert_error(&reply, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    }
    assert_eq!(app.list()["releases"], json!([]));
}

#[test]
fn malformed_json_bodies_are_validation_failed() {
    let app = app();
    let admin = app.admin();
    let created = app.upload(&admin, "rel-a", "", minimal_release("rel-a"));
    assert_eq!(created.status, StatusCode::CREATED);
    for body in [
        b"{not json".to_vec(),
        br#"{"revision":1,"extra":true}"#.to_vec(),
        br#"{"revision":"1"}"#.to_vec(),
        br#"{}"#.to_vec(),
    ] {
        let reply = app.send(
            Method::POST,
            &format!("{RELEASES}/rel-a/submit"),
            Some(&admin),
            Some(body),
            None,
        );
        assert_error(&reply, StatusCode::BAD_REQUEST, "VALIDATION_FAILED");
    }
    assert_eq!(app.list()["releases"][0]["state"], "draft");
}
