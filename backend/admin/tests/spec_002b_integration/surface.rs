//! Full-surface check of the admin Worker (SPEC-002b, D15): every contract path answers as documented.

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use backend_admin::adapters::memory::MemoryStore;
use backend_admin::auth::jwt::Role;
use backend_admin::auth::password::hash_password;
use backend_admin::build_router;
use backend_admin::config::Environment;
use backend_admin::ports::UserRecord;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use tower::ServiceExt;

fn block_on<F: Future>(fut: F) -> F::Output {
    let mut cx = Context::from_waker(Waker::noop());
    let mut pinned = pin!(fut);
    loop {
        if let Poll::Ready(value) = pinned.as_mut().poll(&mut cx) {
            return value;
        }
        std::thread::yield_now();
    }
}

struct Route {
    path: &'static str,
    methods: &'static [&'static str],
    public: bool,
}

/// Every path and method of `docs/api/admin/openapi.yaml` v0.6.0. `public` marks routes without a bearer token.
const ROUTES: &[Route] = &[
    Route {
        path: "/health",
        methods: &["GET"],
        public: true,
    },
    Route {
        path: "/.well-known/jwks.json",
        methods: &["GET"],
        public: true,
    },
    Route {
        path: "/v1/auth/login",
        methods: &["POST"],
        public: true,
    },
    Route {
        path: "/v1/auth/refresh",
        methods: &["POST"],
        public: true,
    },
    Route {
        path: "/v1/auth/logout",
        methods: &["POST"],
        public: true,
    },
    Route {
        path: "/v1/me",
        methods: &["GET"],
        public: false,
    },
    Route {
        path: "/v1/admin/auth/keys/rotate",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/ai-quota",
        methods: &["GET"],
        public: false,
    },
    Route {
        path: "/v1/admin/cards",
        methods: &["GET", "POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/cards/{card_id}",
        methods: &["DELETE", "PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/daily-cards",
        methods: &["GET", "POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/daily-cards/{card_id}",
        methods: &["DELETE", "PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/daily-metadata",
        methods: &["PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/card-art",
        methods: &["GET", "POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/card-art/{card_id}",
        methods: &["DELETE", "PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/reading-config",
        methods: &["GET"],
        public: false,
    },
    Route {
        path: "/v1/admin/categories",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/categories/{key}",
        methods: &["DELETE", "PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/situations",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/situations/{key}",
        methods: &["DELETE", "PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/suggestions",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/suggestions/{id}",
        methods: &["DELETE", "PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/positions",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/positions/{key}",
        methods: &["DELETE", "PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/love-statuses",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/love-statuses/{key}",
        methods: &["DELETE", "PUT"],
        public: false,
    },
    // SPEC-003c (contract v0.4.0): knowledge releases and the owner reading trace view.
    Route {
        path: "/v1/admin/knowledge/releases",
        methods: &["GET"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/releases/{id}",
        methods: &["DELETE", "GET", "PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/releases/{id}/content",
        methods: &["GET"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/releases/{id}/submit",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/releases/{id}/reopen",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/releases/{id}/confirmations",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/releases/{id}/publish",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/releases/{id}/rollback",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/readings",
        methods: &["GET"],
        public: false,
    },
    Route {
        path: "/v1/admin/readings/{id}",
        methods: &["GET"],
        public: false,
    },
    // SPEC-003d resumable knowledge uploads (contract v0.5.0).
    Route {
        path: "/v1/admin/knowledge/uploads",
        methods: &["GET", "POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/uploads/{upload_id}",
        methods: &["GET", "DELETE"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/uploads/{upload_id}/parts/{index}",
        methods: &["PUT"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/uploads/{upload_id}/seal",
        methods: &["POST"],
        public: false,
    },
    Route {
        path: "/v1/admin/knowledge/uploads/{upload_id}/advance",
        methods: &["POST"],
        public: false,
    },
];

/// SPEC-003c paths: counted apart from the SPEC-002b master-data operations.
fn is_spec_003c(path: &str) -> bool {
    path.starts_with("/v1/admin/knowledge/releases") || path.starts_with("/v1/admin/readings")
}

fn is_spec_003d(path: &str) -> bool {
    path.starts_with("/v1/admin/knowledge/uploads")
}

const ALL_METHODS: [&str; 5] = ["GET", "POST", "PUT", "DELETE", "PATCH"];

fn concrete(path: &str) -> String {
    path.replace("{card_id}", "zz-none")
        .replace("{key}", "zz_none")
        .replace("{id}", "zz-none")
        .replace("{upload_id}", "12345678-1234-4123-8123-123456789012")
        .replace("{index}", "0")
}

fn denied_methods(route: &Route) -> Vec<&'static str> {
    ALL_METHODS
        .iter()
        .copied()
        .filter(|m| !route.methods.contains(m))
        .collect()
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

struct Harness {
    app: axum::Router,
    token: String,
    store: Arc<MemoryStore>,
}

async fn harness() -> Harness {
    let kek_b64 = STANDARD.encode([17u8; 32]);
    let store = MemoryStore::new("pepper-for-tests", kek_b64);
    let hash = hash_password("admin-pass-12345", "pepper-for-tests")
        .await
        .unwrap();
    store.users.lock().unwrap().insert(
        "u-admin".to_string(),
        UserRecord {
            id: "u-admin".to_string(),
            email: "admin@maemorkratai.test".to_string(),
            password_hash: hash,
            role: Role::Admin,
            is_active: true,
        },
    );
    let app = build_router(store.into_ports(Environment::Staging));
    let login = Request::builder()
        .method(Method::POST)
        .uri("/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ORIGIN, "https://admin.maemorkratai.test")
        .header("cf-connecting-ip", "203.0.113.10")
        .body(Body::from(
            json!({ "email": "admin@maemorkratai.test", "password": "admin-pass-12345" })
                .to_string(),
        ))
        .unwrap();
    let res = app.clone().oneshot(login).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK, "login must succeed");
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    let token = body["access_token"]
        .as_str()
        .expect("access_token in login response")
        .to_string();
    Harness { app, token, store }
}

async fn send(
    app: &axum::Router,
    method: &Method,
    path: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> Reply {
    let mut builder = Request::builder()
        .method(method.clone())
        .uri(path)
        .header("cf-connecting-ip", "203.0.113.10");
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let payload = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let res = app
        .clone()
        .oneshot(builder.body(payload).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = axum::body::to_bytes(res.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    let body = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    Reply {
        status,
        headers,
        body,
    }
}

fn assert_no_store(reply: &Reply, what: &str) {
    let value = reply
        .headers
        .get(header::CACHE_CONTROL)
        .map(|v| v.to_str().unwrap());
    assert_eq!(value, Some("no-store"), "{what}: Cache-Control");
}

fn assert_envelope(reply: &Reply, status: StatusCode, code: &str, what: &str) {
    assert_eq!(
        reply.status, status,
        "{what}: status, body {:?}",
        reply.body
    );
    assert_eq!(reply.body["code"], code, "{what}: code");
    assert!(reply.body["request_id"].is_string(), "{what}: request_id");
    assert!(reply.body["message"].is_string(), "{what}: message");
    assert_no_store(reply, what);
}

/// Authenticated call that must answer `want` and `no-store`.
async fn call(
    h: &Harness,
    method: Method,
    path: &str,
    body: Option<Value>,
    want: StatusCode,
) -> Reply {
    let reply = send(&h.app, &method, path, Some(&h.token), body.as_ref()).await;
    assert_eq!(reply.status, want, "{method} {path}: body {:?}", reply.body);
    assert_no_store(&reply, &format!("{method} {path}"));
    reply
}

fn contract_routes(yaml: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut routes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut in_paths = false;
    let mut current: Option<String> = None;
    for line in yaml.lines() {
        if line == "paths:" {
            in_paths = true;
            continue;
        }
        if !in_paths {
            continue;
        }
        if !line.is_empty() && !line.starts_with(' ') {
            break;
        }
        if let Some(path) = line.strip_prefix("  /").and_then(|r| r.strip_suffix(':')) {
            let path = format!("/{path}");
            routes.insert(path.clone(), BTreeSet::new());
            current = Some(path);
        } else if let Some(method) = line.strip_prefix("    ").and_then(|r| r.strip_suffix(':')) {
            if matches!(method, "get" | "post" | "put" | "delete" | "patch") {
                if let Some(path) = &current {
                    if let Some(methods) = routes.get_mut(path) {
                        methods.insert(method.to_ascii_uppercase());
                    }
                }
            }
        }
    }
    routes
}

#[test]
fn route_table_matches_contract_v0_5_0() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/api/admin/openapi.yaml"
    );
    let Ok(yaml) = std::fs::read_to_string(path) else {
        eprintln!("skipped: {path} is not present in this checkout");
        return;
    };
    assert!(
        yaml.contains("version: 0.6.0"),
        "the contract version changed: update ROUTES and this check"
    );
    let from_table: BTreeMap<String, BTreeSet<String>> = ROUTES
        .iter()
        .map(|r| {
            (
                r.path.to_string(),
                r.methods.iter().copied().map(str::to_string).collect(),
            )
        })
        .collect();
    assert_eq!(contract_routes(&yaml), from_table);
}

#[test]
fn route_table_has_29_master_data_operations() {
    let count: usize = ROUTES
        .iter()
        .filter(|r| {
            r.path.starts_with("/v1/admin/")
                && r.path != "/v1/admin/auth/keys/rotate"
                && r.path != "/v1/admin/ai-quota"
                && !is_spec_003c(r.path)
                && !is_spec_003d(r.path)
        })
        .map(|r| r.methods.len())
        .sum();
    assert_eq!(count, 29);
}

#[test]
fn scenario_40_route_table_has_12_spec_003c_operations() {
    let count: usize = ROUTES
        .iter()
        .filter(|r| is_spec_003c(r.path))
        .map(|r| r.methods.len())
        .sum();
    assert_eq!(count, 12);
}

#[test]
fn route_table_has_7_resumable_upload_operations() {
    let count: usize = ROUTES
        .iter()
        .filter(|route| is_spec_003d(route.path))
        .map(|route| route.methods.len())
        .sum();
    assert_eq!(count, 7);
}

#[test]
fn upload_routes_validate_input_and_keep_the_job_private() {
    block_on(async {
        let h = harness().await;
        let uploads = "/v1/admin/knowledge/uploads";
        let id = "12345678-1234-4123-8123-123456789012";
        let invalid = json!({
            "idempotency_key": "contains spaces",
            "release_id": "synthetic",
            "payload_bytes": 2,
            "sha256": "0".repeat(64)
        });
        let reply = call(
            &h,
            Method::POST,
            uploads,
            Some(invalid),
            StatusCode::BAD_REQUEST,
        )
        .await;
        assert_envelope(
            &reply,
            StatusCode::BAD_REQUEST,
            "VALIDATION_FAILED",
            "upload intent",
        );
        let reply = call(
            &h,
            Method::GET,
            &format!("{uploads}/missing"),
            None,
            StatusCode::NOT_FOUND,
        )
        .await;
        assert_envelope(
            &reply,
            StatusCode::NOT_FOUND,
            "NOT_FOUND",
            "malformed upload ID",
        );
        assert_eq!(reply.body["message"], "Upload job not found.");

        let part_path = format!("{uploads}/{id}/parts/0");
        let reply = call(
            &h,
            Method::PUT,
            &part_path,
            Some(json!({})),
            StatusCode::BAD_REQUEST,
        )
        .await;
        assert_envelope(
            &reply,
            StatusCode::BAD_REQUEST,
            "VALIDATION_FAILED",
            "part media type",
        );
        let reply = call(
            &h,
            Method::PUT,
            &part_path,
            Some(json!("x".repeat(8193))),
            StatusCode::PAYLOAD_TOO_LARGE,
        )
        .await;
        assert_envelope(
            &reply,
            StatusCode::PAYLOAD_TOO_LARGE,
            "PAYLOAD_TOO_LARGE",
            "part cap",
        );

        let reply = call(
            &h,
            Method::POST,
            &format!("{uploads}/{id}/advance"),
            Some(json!({"checkpoint": 9_007_199_254_740_992u64})),
            StatusCode::BAD_REQUEST,
        )
        .await;
        assert_envelope(
            &reply,
            StatusCode::BAD_REQUEST,
            "VALIDATION_FAILED",
            "checkpoint range",
        );
    });
}

#[test]
fn every_known_path_answers_405_with_allow_for_other_methods() {
    block_on(async {
        let h = harness().await;
        for route in ROUTES {
            let path = concrete(route.path);
            let denied = denied_methods(route);
            for name in &denied {
                let method = Method::from_bytes(name.as_bytes()).unwrap();
                let reply = send(&h.app, &method, &path, None, None).await;
                let what = format!("{name} {}", route.path);
                assert_envelope(
                    &reply,
                    StatusCode::METHOD_NOT_ALLOWED,
                    "METHOD_NOT_ALLOWED",
                    &what,
                );
                let allow = reply
                    .headers
                    .get(header::ALLOW)
                    .unwrap_or_else(|| panic!("{what}: Allow header"))
                    .to_str()
                    .unwrap()
                    .to_string();
                for allowed in route.methods {
                    assert!(
                        allow.contains(allowed),
                        "{what}: Allow '{allow}' lacks {allowed}"
                    );
                }
                for other in &denied {
                    assert!(
                        !allow.contains(other),
                        "{what}: Allow '{allow}' lists {other}"
                    );
                }
            }
        }
    });
}

#[test]
fn every_protected_operation_answers_401_without_a_token() {
    block_on(async {
        let h = harness().await;
        let empty = json!({});
        for route in ROUTES.iter().filter(|r| !r.public) {
            let path = concrete(route.path);
            for name in route.methods {
                let method = Method::from_bytes(name.as_bytes()).unwrap();
                let body = (*name == "POST" || *name == "PUT").then_some(&empty);
                let reply = send(&h.app, &method, &path, None, body).await;
                let what = format!("{name} {} without a token", route.path);
                assert_envelope(&reply, StatusCode::UNAUTHORIZED, "UNAUTHORIZED", &what);
            }
        }
    });
}

#[test]
fn unknown_paths_answer_404_for_every_method() {
    block_on(async {
        let h = harness().await;
        let paths = [
            "/v1/admin/nope",
            "/v1/admin/cards/zz-none/extra",
            "/v1/nope",
            "/nope",
        ];
        for path in paths {
            for name in ALL_METHODS {
                let method = Method::from_bytes(name.as_bytes()).unwrap();
                let anonymous = send(&h.app, &method, path, None, None).await;
                assert_envelope(
                    &anonymous,
                    StatusCode::NOT_FOUND,
                    "NOT_FOUND",
                    &format!("{name} {path}"),
                );
                let signed_in = send(&h.app, &method, path, Some(&h.token), None).await;
                assert_envelope(
                    &signed_in,
                    StatusCode::NOT_FOUND,
                    "NOT_FOUND",
                    &format!("{name} {path} with a token"),
                );
            }
        }
    });
}

#[test]
fn admin_reads_answer_200_no_store_in_write_shapes() {
    block_on(async {
        let h = harness().await;
        let cards = call(&h, Method::GET, "/v1/admin/cards", None, StatusCode::OK).await;
        assert!(cards.body.is_array(), "cards body is an array");
        let daily = call(
            &h,
            Method::GET,
            "/v1/admin/daily-cards",
            None,
            StatusCode::OK,
        )
        .await;
        assert!(daily.body["cards"].is_array(), "daily document has cards");
        assert!(
            daily.body["version"].is_string(),
            "daily document has version"
        );
        let art = call(&h, Method::GET, "/v1/admin/card-art", None, StatusCode::OK).await;
        assert!(art.body["cards"].is_array(), "card art manifest has cards");
        let config = call(
            &h,
            Method::GET,
            "/v1/admin/reading-config",
            None,
            StatusCode::OK,
        )
        .await;
        for key in [
            "categories",
            "situations",
            "suggestions",
            "positions",
            "love_statuses",
        ] {
            assert!(config.body[key].is_array(), "reading config has {key}");
        }
    });
}

/// A valid PUT body for a record that does not exist, keyed by `key`.
fn valid_put_body(collection: &str, key: &str) -> Value {
    match collection {
        "cards" => {
            json!({"id": key, "name": "N", "keyword": "K", "art": null, "meanings": {}, "details": {}, "sort_order": 1})
        }
        "categories" => {
            json!({"key": key, "label": "L", "icon": "I", "hint": "H", "sort_order": 1})
        }
        "situations" => json!({"key": key, "category": null, "label": "L", "sort_order": 1}),
        "suggestions" => json!({"id": key, "category": null, "text": "T", "sort_order": 1}),
        "positions" => json!({"key": key, "label": "L", "sort_order": 1}),
        "love-statuses" => {
            json!({"key": key, "daily_label": "D", "reading_label": "R", "daily_sort_order": 1, "reading_sort_order": 1})
        }
        other => panic!("no body for {other}"),
    }
}

#[test]
fn writes_are_wired_to_handlers_and_adapters() {
    block_on(async {
        let h = harness().await;
        let empty = json!({});
        let creates = [
            "cards",
            "daily-cards",
            "card-art",
            "categories",
            "situations",
            "suggestions",
            "positions",
            "love-statuses",
        ];
        for collection in creates {
            let path = format!("/v1/admin/{collection}");
            let reply = send(&h.app, &Method::POST, &path, Some(&h.token), Some(&empty)).await;
            assert_envelope(
                &reply,
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                &format!("POST {path} with {{}}"),
            );
            let key = if matches!(
                collection,
                "categories" | "situations" | "positions" | "love-statuses"
            ) {
                "zz_none"
            } else {
                "zz-none"
            };
            let item = format!("{path}/{key}");
            let put = send(&h.app, &Method::PUT, &item, Some(&h.token), Some(&empty)).await;
            assert_envelope(
                &put,
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                &format!("PUT {item} with {{}}"),
            );
            let delete = send(&h.app, &Method::DELETE, &item, Some(&h.token), None).await;
            assert_envelope(
                &delete,
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                &format!("DELETE {item}"),
            );
        }
        let metadata = send(
            &h.app,
            &Method::PUT,
            "/v1/admin/daily-metadata",
            Some(&h.token),
            Some(&empty),
        )
        .await;
        assert_envelope(
            &metadata,
            StatusCode::BAD_REQUEST,
            "VALIDATION_FAILED",
            "PUT daily-metadata with {}",
        );

        let keyed = [
            ("cards", "zz-none"),
            ("categories", "zz_none"),
            ("situations", "zz_none"),
            ("suggestions", "zz-none"),
            ("positions", "zz_none"),
            ("love-statuses", "zz_none"),
        ];
        for (collection, key) in keyed {
            let path = format!("/v1/admin/{collection}/{key}");
            let valid = valid_put_body(collection, key);
            let missing = send(&h.app, &Method::PUT, &path, Some(&h.token), Some(&valid)).await;
            assert_envelope(
                &missing,
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                &format!("PUT {path} of a missing record"),
            );
            let other_key = key.replace("none", "other");
            let mismatched = valid_put_body(collection, &other_key);
            let reply = send(
                &h.app,
                &Method::PUT,
                &path,
                Some(&h.token),
                Some(&mismatched),
            )
            .await;
            assert_envelope(
                &reply,
                StatusCode::BAD_REQUEST,
                "VALIDATION_FAILED",
                &format!("PUT {path} with another key in the body"),
            );
        }
    });
}

fn audit_counts(store: &MemoryStore) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for event in store.audit_events.lock().unwrap().iter() {
        if event.event_type.starts_with("master_data.") {
            *counts.entry(event.event_type.clone()).or_insert(0) += 1;
        }
    }
    counts
}

fn list_len(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

struct Sizes {
    cards: usize,
    daily: usize,
    art: usize,
    config: [usize; 5],
}

async fn sizes(h: &Harness) -> Sizes {
    let cards = call(h, Method::GET, "/v1/admin/cards", None, StatusCode::OK).await;
    let daily = call(
        h,
        Method::GET,
        "/v1/admin/daily-cards",
        None,
        StatusCode::OK,
    )
    .await;
    let art = call(h, Method::GET, "/v1/admin/card-art", None, StatusCode::OK).await;
    let config = call(
        h,
        Method::GET,
        "/v1/admin/reading-config",
        None,
        StatusCode::OK,
    )
    .await;
    Sizes {
        cards: list_len(&cards.body),
        daily: list_len(&daily.body["cards"]),
        art: list_len(&art.body["cards"]),
        config: [
            list_len(&config.body["categories"]),
            list_len(&config.body["situations"]),
            list_len(&config.body["suggestions"]),
            list_len(&config.body["positions"]),
            list_len(&config.body["love_statuses"]),
        ],
    }
}

fn card_body(keyword: &str) -> Value {
    json!({
        "id": "zz-card", "name": "Surface card", "keyword": keyword,
        "art": "/cards/v3/zz-card.webp",
        "meanings": {"zz_love": "m"}, "details": {"zz_love": "d"},
        "sort_order": 9000
    })
}

fn art_body(bytes: u64) -> Value {
    json!({
        "id": "zz-card", "art": "/cards/v3/zz-card.webp",
        "width": 600, "height": 900, "renderedWidth": 600, "renderedHeight": 900,
        "sha256": "a".repeat(64), "bytes": bytes
    })
}

fn daily_body(theme: &str) -> Value {
    json!({
        "card_id": "zz-card", "name": "Surface card", "arcana": "major",
        "reading_mode": "daily_single", "time_horizon": "today",
        "orientation": "upright_only", "content_status": "draft",
        "approved_for_web": false,
        "variants": {"summary_theme": null, "overview_theme": null},
        "content": {
            "theme": theme, "overview": "overview", "work": "work", "money": "money",
            "love_by_status": {"zz_love": "love text"},
            "rabbit_message": "message", "colors": "colors", "affirmation": "affirmation"
        },
        "sort_order": 9000
    })
}

#[test]
fn all_25_write_operations_succeed_once_and_leave_no_residue() {
    block_on(async {
        let h = harness().await;
        let before = sizes(&h).await;
        let ok = StatusCode::OK;
        let created = StatusCode::CREATED;
        let gone = StatusCode::NO_CONTENT;

        call(&h, Method::POST, "/v1/admin/categories", Some(json!({"key": "zz_cat", "label": "Cat", "icon": "i", "hint": "h", "sort_order": 900})), created).await;
        call(&h, Method::PUT, "/v1/admin/categories/zz_cat", Some(json!({"key": "zz_cat", "label": "Cat 2", "icon": "i", "hint": "h", "sort_order": 900})), ok).await;

        call(
            &h,
            Method::POST,
            "/v1/admin/situations",
            Some(json!({"key": "zz_sit", "category": "zz_cat", "label": "Sit", "sort_order": 900})),
            created,
        )
        .await;
        call(
            &h,
            Method::PUT,
            "/v1/admin/situations/zz_sit",
            Some(
                json!({"key": "zz_sit", "category": "zz_cat", "label": "Sit 2", "sort_order": 900}),
            ),
            ok,
        )
        .await;

        let suggestion = call(
            &h,
            Method::POST,
            "/v1/admin/suggestions",
            Some(json!({"category": "zz_cat", "text": "Question?", "sort_order": 900})),
            created,
        )
        .await;
        let suggestion_id = suggestion.body["id"]
            .as_str()
            .expect("suggestion id")
            .to_string();
        assert_eq!(suggestion_id.len(), 36, "server-generated UUID");
        let suggestion_path = format!("/v1/admin/suggestions/{suggestion_id}");
        call(&h, Method::PUT, &suggestion_path, Some(json!({"id": suggestion_id, "category": "zz_cat", "text": "Question 2?", "sort_order": 900})), ok).await;

        call(
            &h,
            Method::POST,
            "/v1/admin/positions",
            Some(json!({"key": "zz_pos", "label": "Pos", "sort_order": 900})),
            created,
        )
        .await;
        call(
            &h,
            Method::PUT,
            "/v1/admin/positions/zz_pos",
            Some(json!({"key": "zz_pos", "label": "Pos 2", "sort_order": 900})),
            ok,
        )
        .await;

        let love = json!({"key": "zz_love", "daily_label": "Daily", "reading_label": "Reading", "daily_sort_order": 900, "reading_sort_order": 900});
        call(
            &h,
            Method::POST,
            "/v1/admin/love-statuses",
            Some(love),
            created,
        )
        .await;
        call(&h, Method::PUT, "/v1/admin/love-statuses/zz_love", Some(json!({"key": "zz_love", "daily_label": "Daily 2", "reading_label": "Reading", "daily_sort_order": 900, "reading_sort_order": 900})), ok).await;

        call(
            &h,
            Method::POST,
            "/v1/admin/cards",
            Some(card_body("k1")),
            created,
        )
        .await;
        call(
            &h,
            Method::PUT,
            "/v1/admin/cards/zz-card",
            Some(card_body("k2")),
            ok,
        )
        .await;
        call(
            &h,
            Method::POST,
            "/v1/admin/card-art",
            Some(art_body(1000)),
            created,
        )
        .await;
        call(
            &h,
            Method::PUT,
            "/v1/admin/card-art/zz-card",
            Some(art_body(2000)),
            ok,
        )
        .await;
        call(
            &h,
            Method::POST,
            "/v1/admin/daily-cards",
            Some(daily_body("t1")),
            created,
        )
        .await;
        call(
            &h,
            Method::PUT,
            "/v1/admin/daily-cards/zz-card",
            Some(daily_body("t2")),
            ok,
        )
        .await;
        call(&h, Method::PUT, "/v1/admin/daily-metadata", Some(json!({"schema_version": 1, "status": "draft", "scope": "scope", "auto_fallback_to_general_or_spread": false})), ok).await;

        let cards = call(&h, Method::GET, "/v1/admin/cards", None, ok).await;
        let stored = cards
            .body
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == "zz-card")
            .expect("zz-card is listed");
        assert_eq!(stored["keyword"], "k2");
        assert_eq!(stored["meanings"]["zz_love"], "m");

        call(
            &h,
            Method::DELETE,
            "/v1/admin/daily-cards/zz-card",
            None,
            gone,
        )
        .await;
        call(&h, Method::DELETE, "/v1/admin/card-art/zz-card", None, gone).await;
        call(&h, Method::DELETE, "/v1/admin/cards/zz-card", None, gone).await;
        call(
            &h,
            Method::DELETE,
            "/v1/admin/love-statuses/zz_love",
            None,
            gone,
        )
        .await;
        call(&h, Method::DELETE, "/v1/admin/positions/zz_pos", None, gone).await;
        call(&h, Method::DELETE, &suggestion_path, None, gone).await;
        call(
            &h,
            Method::DELETE,
            "/v1/admin/situations/zz_sit",
            None,
            gone,
        )
        .await;
        call(
            &h,
            Method::DELETE,
            "/v1/admin/categories/zz_cat",
            None,
            gone,
        )
        .await;

        let after = sizes(&h).await;
        assert_eq!(after.cards, before.cards, "cards");
        assert_eq!(after.daily, before.daily, "daily entries");
        assert_eq!(after.art, before.art, "art entries");
        assert_eq!(after.config, before.config, "reading config lists");

        let mut expected: BTreeMap<String, usize> = BTreeMap::new();
        for entity in [
            "card",
            "daily_card",
            "card_art",
            "category",
            "situation",
            "suggestion",
            "position",
            "love_status",
        ] {
            for action in ["create", "update", "delete"] {
                expected.insert(format!("master_data.{entity}.{action}"), 1);
            }
        }
        expected.insert("master_data.daily_metadata.update".to_string(), 1);
        assert_eq!(
            audit_counts(&h.store),
            expected,
            "one audit row per successful write, none for reads"
        );
    });
}
