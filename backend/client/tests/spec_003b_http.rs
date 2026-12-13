mod support;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use backend_client::{build_router, config::Environment};
use support::{block_on, body_json, tiny_store};
use tower::ServiceExt;

#[test]
fn reading_routes_reserve_methods_and_keep_existing_cache() {
    let app = build_router(tiny_store().into_ports(Environment::Staging));
    block_on(async {
        for (method, path, expected) in [
            (
                Method::GET,
                "/v1/reading-options",
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                Method::POST,
                "/v1/readings/intake",
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (
                Method::POST,
                "/v1/readings",
                StatusCode::SERVICE_UNAVAILABLE,
            ),
            (Method::GET, "/v1/readings/a", StatusCode::NOT_FOUND),
            (
                Method::POST,
                "/v1/readings/a/expansion",
                StatusCode::NOT_FOUND,
            ),
            (Method::DELETE, "/v1/readings/a", StatusCode::NOT_FOUND),
            (
                Method::PATCH,
                "/v1/readings/a",
                StatusCode::METHOD_NOT_ALLOWED,
            ),
            (Method::GET, "/v1/readings/a/unknown", StatusCode::NOT_FOUND),
        ] {
            let body = if path == "/v1/readings" {
                r#"{"intake_id":"a","release_generation":1,"selection":{"category":"work","question_type":"direction","relationship_status":null}}"#
            } else {
                "{}"
            };
            let req = Request::builder()
                .method(method)
                .uri(path)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body))
                .unwrap();
            let response = app.clone().oneshot(req).await.unwrap();
            assert_eq!(response.status(), expected, "{path}");
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
            if expected == StatusCode::METHOD_NOT_ALLOWED {
                let allow = response.headers()[header::ALLOW].to_str().unwrap();
                assert!(allow.split(',').any(|value| value.trim() == "DELETE"));
            }
            assert!(body_json(response).await["request_id"].is_string());
        }
        let request = Request::get("/v1/cards").body(Body::empty()).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "public, max-age=600"
        );
    });
}

#[test]
fn reading_origin_policy_blocks_bearer_get_and_supports_delete_preflight() {
    let app = build_router(tiny_store().into_ports(Environment::Staging));
    block_on(async {
        let req = Request::get("/v1/readings/a")
            .header(header::ORIGIN, "https://untrusted.example")
            .header(header::AUTHORIZATION, "Bearer example")
            .header("x-request-id", "customer-controlled-marker")
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_ne!(
            response.headers()["x-request-id"],
            "customer-controlled-marker"
        );
        assert!(!response
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN));

        let req = Request::builder()
            .method(Method::OPTIONS)
            .uri("/v1/readings/a")
            .header(header::ORIGIN, "https://staging.maemorkratai.com")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "DELETE")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "authorization")
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert!(response.headers()[header::ACCESS_CONTROL_ALLOW_METHODS]
            .to_str()
            .unwrap()
            .contains("DELETE"));
        assert!(response.headers()[header::ACCESS_CONTROL_ALLOW_HEADERS]
            .to_str()
            .unwrap()
            .contains("Authorization"));
    });
}

#[test]
fn reading_json_has_the_shared_error_envelope_and_body_limit() {
    let app = build_router(tiny_store().into_ports(Environment::Staging));
    block_on(async {
        for path in ["/v1/readings/intake", "/v1/readings"] {
            for (body, expected, code) in [
                ("{".to_owned(), StatusCode::BAD_REQUEST, "BAD_REQUEST"),
                (
                    "x".repeat(32 * 1024 + 1),
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "PAYLOAD_TOO_LARGE",
                ),
            ] {
                let request = Request::post(path)
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(body))
                    .unwrap();
                let response = app.clone().oneshot(request).await.unwrap();
                assert_eq!(response.status(), expected, "{path}");
                assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
                assert_eq!(body_json(response).await["code"], code);
            }
        }
    });
}

#[test]
fn saved_routes_return_uniform_inaccessible_envelopes() {
    let app = build_router(tiny_store().into_ports(Environment::Staging));
    block_on(async {
        for (method, suffix) in [
            (Method::GET, ""),
            (Method::POST, "/expansion"),
            (Method::DELETE, ""),
        ] {
            for capture in ["a", "%FF", "AAAAAAAAAAAAAAAAAAAAAA"] {
                let origin = "https://staging.maemorkratai.com";
                let req = Request::builder()
                    .method(method.clone())
                    .uri(format!("/v1/readings/{capture}{suffix}"))
                    .header(header::ORIGIN, origin)
                    .header("x-request-id", "untrusted-marker")
                    .body(Body::empty())
                    .unwrap();
                let res = app.clone().oneshot(req).await.unwrap();
                assert_eq!(res.status(), StatusCode::NOT_FOUND);
                assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
                assert_eq!(res.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN], origin);
                let id = res.headers()["x-request-id"].to_str().unwrap().to_owned();
                assert!(uuid::Uuid::parse_str(&id).is_ok());
                assert_eq!(
                    body_json(res).await,
                    serde_json::json!({
                        "code": "NOT_FOUND", "message": "ไม่พบคำอ่านนี้", "request_id": id
                    })
                );
            }
        }
    });
}
