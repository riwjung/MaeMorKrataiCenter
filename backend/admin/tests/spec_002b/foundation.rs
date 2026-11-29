//! SPEC-002b-p1: scenarios 8, 9, 10, 13, B1, the admin GET shapes, 503 and CORS preflight.

use crate::common::{app, assert_no_store, block_on, TestApp, ORIGIN, WRITE_OPERATIONS};
use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use backend_admin::master_data::model::{
    AdminDailyDocument, AdminReadingConfig, CardArtWrite, CardWrite,
};
use serde_json::Value;
use std::sync::atomic::Ordering;
use tower::ServiceExt;

const GETS: [&str; 4] = [
    "/v1/admin/cards",
    "/v1/admin/daily-cards",
    "/v1/admin/card-art",
    "/v1/admin/reading-config",
];

#[test]
fn admin_gets_return_write_shapes_with_no_store() {
    let app = app();
    let token = app.admin_token();
    for path in GETS {
        let (status, headers, _) = app.send(Method::GET, path, Some(&token), None);
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_no_store(&headers);
    }

    let (_, _, body) = app.send(Method::GET, "/v1/admin/cards", Some(&token), None);
    let cards: Vec<CardWrite> = serde_json::from_value(body.clone()).unwrap();
    assert_eq!(cards[0].id, "the-fool");
    assert_eq!(body[0]["meanings"]["complicated"], Value::Null);
    assert_eq!(body[0]["sort_order"], 0);
    assert_eq!(cards.len(), 3);

    let (_, _, body) = app.send(Method::GET, "/v1/admin/daily-cards", Some(&token), None);
    let daily: AdminDailyDocument = serde_json::from_value(body.clone()).unwrap();
    assert_eq!(daily.version, "daily-v1-draft-2026-10-20");
    assert_eq!(
        body["cards"][0]["missing_fields"],
        serde_json::json!([
            "content.love_by_status.crush",
            "content.love_by_status.complicated"
        ])
    );

    let (_, _, body) = app.send(Method::GET, "/v1/admin/card-art", Some(&token), None);
    // `CardArtManifest` (contract v0.3.0): an object with the single key `cards`, not an array.
    assert_eq!(body.as_object().map(|keys| keys.len()), Some(1), "{body}");
    let art: Vec<CardArtWrite> = serde_json::from_value(body["cards"].clone()).unwrap();
    assert_eq!(art.len(), 1);
    assert_eq!(body["cards"][0]["renderedWidth"], 600);

    let (_, _, body) = app.send(Method::GET, "/v1/admin/reading-config", Some(&token), None);
    let config: AdminReadingConfig = serde_json::from_value(body.clone()).unwrap();
    assert!(config
        .situations
        .iter()
        .any(|s| s.key == "side_project" && s.category.is_none()));
    assert!(config.suggestions.iter().any(|s| s.id == "loose-1"));
    assert!(config
        .situations
        .iter()
        .all(|s| s.category.as_deref() != Some("love")));
    assert!(app.audit_types().is_empty());
}

/// The three bad callers of scenarios 8, 9 and 10: no token (401), a `user` role (403) and an
/// inactive admin (403).
fn bad_caller(app: &TestApp, index: usize) -> (Option<String>, StatusCode, &'static str) {
    match index {
        0 => (None, StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
        1 => (Some(app.user_token()), StatusCode::FORBIDDEN, "FORBIDDEN"),
        _ => (
            Some(app.inactive_admin_token()),
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
        ),
    }
}

fn reads_reject_bad_caller(index: usize) {
    let app = app();
    let before = app.master_snapshot();
    let (token, status, code) = bad_caller(&app, index);
    for path in GETS {
        let (got, headers, body) = app.send(Method::GET, path, token.as_deref(), None);
        assert_eq!(got, status, "{path}");
        assert_eq!(body["code"], code, "{path}");
        assert_no_store(&headers);
    }
    assert_eq!(app.master_snapshot(), before);
    assert!(app.audit_types().is_empty());
}

fn writes_reject_bad_caller(index: usize) {
    let app = app();
    let before = app.master_snapshot();
    let (token, status, code) = bad_caller(&app, index);
    for (method, path) in WRITE_OPERATIONS {
        let (got, headers, body) = app.send(
            method.clone(),
            path,
            token.as_deref(),
            Some("{}".to_string()),
        );
        assert_eq!(got, status, "{method} {path}");
        assert_eq!(body["code"], code, "{method} {path}");
        assert_no_store(&headers);
    }
    assert_eq!(app.master_snapshot(), before);
    assert!(app.audit_types().is_empty());
}

#[test]
fn scenario_8_reads_without_a_token_are_401() {
    reads_reject_bad_caller(0);
}

#[test]
fn scenario_9_reads_with_a_user_token_are_403() {
    reads_reject_bad_caller(1);
}

#[test]
fn scenario_10_reads_with_an_inactive_admin_are_403() {
    reads_reject_bad_caller(2);
}

#[test]
#[ignore = "enabled by SPEC-002b-p5 once every write route exists"]
fn scenario_8_writes_without_a_token_are_401() {
    writes_reject_bad_caller(0);
}

#[test]
#[ignore = "enabled by SPEC-002b-p5 once every write route exists"]
fn scenario_9_writes_with_a_user_token_are_403() {
    writes_reject_bad_caller(1);
}

#[test]
#[ignore = "enabled by SPEC-002b-p5 once every write route exists"]
fn scenario_10_writes_with_an_inactive_admin_are_403() {
    writes_reject_bad_caller(2);
}

#[test]
fn scenario_13_oversized_write_is_413_and_changes_nothing() {
    let app = app();
    let before = app.master_snapshot();
    let token = app.admin_token();
    let body = format!("\"{}\"", "x".repeat(65_535));
    assert_eq!(body.len(), 65_537);
    let (status, headers, json) =
        app.send(Method::POST, "/v1/admin/cards", Some(&token), Some(body));
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(json["code"], "PAYLOAD_TOO_LARGE");
    assert_no_store(&headers);
    assert_eq!(app.master_snapshot(), before);
    assert!(app.audit_types().is_empty());
}

#[test]
fn scenario_b1_wrong_method_is_405_and_unknown_path_is_404() {
    let app = app();
    let before = app.master_snapshot();
    let token = app.admin_token();
    for (method, path, allowed) in [
        (Method::DELETE, "/v1/admin/reading-config", "GET"),
        (Method::POST, "/v1/me", "GET"),
        (Method::PUT, "/v1/admin/cards", "GET"),
        (Method::DELETE, "/v1/admin/daily-cards", "GET"),
    ] {
        let (status, headers, body) = app.send(method.clone(), path, Some(&token), None);
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{method} {path}");
        assert!(headers[header::ALLOW].to_str().unwrap().contains(allowed));
        assert_eq!(body["code"], "METHOD_NOT_ALLOWED");
        assert!(!body["request_id"].as_str().unwrap().is_empty());
        assert!(body["message"].is_string());
        assert_no_store(&headers);
    }
    let (status, headers, body) = app.send(Method::POST, "/v1/admin/nope", Some(&token), None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "NOT_FOUND");
    assert_no_store(&headers);
    assert_eq!(app.master_snapshot(), before);
    assert!(app.audit_types().is_empty());
}

#[test]
fn unavailable_store_is_503_with_no_store() {
    let app = app();
    app.store.master_data.db_down.store(true, Ordering::SeqCst);
    let token = app.admin_token();
    for path in GETS {
        let (status, headers, body) = app.send(Method::GET, path, Some(&token), None);
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}");
        assert_eq!(body["code"], "SERVICE_UNAVAILABLE");
        assert!(!body["message"].as_str().unwrap().contains("simulated"));
        assert_no_store(&headers);
    }
}

#[test]
fn preflight_on_master_data_paths_allows_put_and_delete() {
    let app = app();
    let res = block_on(
        app.router.clone().oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/v1/admin/cards/the-fool")
                .header(header::ORIGIN, ORIGIN)
                .body(Body::empty())
                .unwrap(),
        ),
    )
    .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        res.headers()[header::ACCESS_CONTROL_ALLOW_METHODS],
        "GET, POST, PUT, DELETE, OPTIONS"
    );
    assert_eq!(res.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], ORIGIN);
}
