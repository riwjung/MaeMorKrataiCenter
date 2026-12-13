---
model: sonnet
effort: medium
reason: "Complete handler module, router line and test binary supplied; HTTP wiring over p3's port."
---

# Task 03: The 10 release routes, router merge, access and surface tests

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution, and run its Preflight.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. Never revert, stash, clean or reformat files outside this task's list.

Paths are relative to `backend/`. Use the lean cargo environment from task 01.

## 1. Action Items
- [ ] New test binary `admin/tests/spec_003c_releases/` (`main.rs`, `common.rs`, `access.rs`, `surface.rs`).
- [ ] Red: the routes do not exist yet.
- [ ] New `admin/src/knowledge/release_routes.rs`; `pub mod release_routes;` in the knowledge module file; one `.merge(..)` line in `admin/src/lib.rs`.
- [ ] Green, standards check.

## 2. Harness

### File: `admin/tests/spec_003c_releases/main.rs`
```rust
//! SPEC-003c release routes through `build_router` on the memory adapters (plan p4).
//! Owner-only reading routes are tested by plan p5 in its own binary.

mod access;
mod common;
mod surface;
```

### File: `admin/tests/spec_003c_releases/common.rs`
```rust
//! Helpers of the SPEC-003c release-route binary: a router on `MemoryStore` with a real
//! ES256 key, owner, admin and user tokens minted directly, raw-byte requests and the
//! minimal valid release body.

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use backend_admin::adapters::memory::MemoryStore;
use backend_admin::auth::jwt::{generate_es256_keypair, sign_es256_jwt, AccessClaims, Role};
use backend_admin::build_router;
use backend_admin::config::Environment;
use backend_admin::ports::{JwksKeyRecord, UserRecord};
use serde_json::Value;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
use tower::ServiceExt;

/// In `MemoryStore`'s `allowed_origins`.
pub const ORIGIN: &str = "https://admin.maemorkratai.test";
const ISSUER: &str = "https://admin-api.maemorkratai.test";
const AUDIENCE: &str = "maemorkratai-admin";
/// `MemoryStore` clock.
const NOW: u64 = 1_700_000_000;
pub const RELEASES: &str = "/v1/admin/knowledge/releases";

fn block_on<F: Future>(fut: F) -> F::Output {
    fn noop(_: *const ()) {}
    fn clone(ptr: *const ()) -> RawWaker {
        RawWaker::new(ptr, &VTABLE)
    }
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut pinned = pin!(fut);
    loop {
        match pinned.as_mut().poll(&mut cx) {
            Poll::Ready(val) => return val,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// `Value::Null` for an empty or non-JSON body.
    pub json: Value,
}

pub struct TestApp {
    router: Router,
    kid: String,
    pkcs8: Vec<u8>,
}

fn user(id: &str, role: Role) -> UserRecord {
    UserRecord {
        id: id.to_string(),
        email: format!("{id}@maemorkratai.test"),
        password_hash: "unused-in-scenario-tests".to_string(),
        role,
        is_active: true,
    }
}

/// A router on a fresh `MemoryStore` (no release, no active release) with users
/// `u-owner`, `u-admin` and `u-user`.
pub fn app() -> TestApp {
    let store = MemoryStore::new("pepper-for-tests", "a2VrLWZvci10ZXN0cw==");
    let keypair = generate_es256_keypair().unwrap();
    store.jwks_keys.lock().unwrap().push(JwksKeyRecord {
        kid: keypair.kid.clone(),
        alg: keypair.alg.clone(),
        public_jwk_json: serde_json::to_string(&keypair.public_jwk).unwrap(),
        encrypted_private_key: "unused-in-scenario-tests".to_string(),
        status: "active".to_string(),
        created_at: NOW,
    });
    {
        let mut users = store.users.lock().unwrap();
        for record in [
            user("u-owner", Role::Owner),
            user("u-admin", Role::Admin),
            user("u-user", Role::User),
        ] {
            users.insert(record.id.clone(), record);
        }
    }
    TestApp {
        router: build_router(store.into_ports(Environment::Staging)),
        kid: keypair.kid,
        pkcs8: keypair.pkcs8_private_der.to_vec(),
    }
}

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

    pub fn owner(&self) -> String {
        self.token("u-owner", Role::Owner)
    }

    pub fn admin(&self) -> String {
        self.token("u-admin", Role::Admin)
    }

    pub fn user(&self) -> String {
        self.token("u-user", Role::User)
    }

    /// One request with a raw body (sent as `application/json`) and an optional `Origin`.
    pub fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Vec<u8>>,
        origin: Option<&str>,
    ) -> Reply {
        let mut builder = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        if let Some(origin) = origin {
            builder = builder.header(header::ORIGIN, origin);
        }
        let body = match body {
            Some(bytes) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(bytes)
            }
            None => Body::empty(),
        };
        block_on(async {
            let res = self
                .router
                .clone()
                .oneshot(builder.body(body).unwrap())
                .await
                .unwrap();
            let status = res.status();
            let headers = res.headers().clone();
            let bytes = axum::body::to_bytes(res.into_body(), 8 << 20)
                .await
                .unwrap();
            let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            Reply {
                status,
                headers,
                json,
            }
        })
    }

    /// An authenticated request with an optional JSON body.
    pub fn call(&self, method: Method, path: &str, token: &str, body: Option<Value>) -> Reply {
        self.send(
            method,
            path,
            Some(token),
            body.map(|v| serde_json::to_vec(&v).unwrap()),
            None,
        )
    }

    /// `PUT /v1/admin/knowledge/releases/{id}{query}` with a raw body.
    pub fn upload(&self, token: &str, id: &str, query: &str, body: Vec<u8>) -> Reply {
        self.send(
            Method::PUT,
            &format!("{RELEASES}/{id}{query}"),
            Some(token),
            Some(body),
            None,
        )
    }

    /// `GET /v1/admin/knowledge/releases` as the admin.
    pub fn list(&self) -> Value {
        let reply = self.call(Method::GET, RELEASES, &self.admin(), None);
        assert_eq!(reply.status, StatusCode::OK);
        reply.json
    }
}

/// The smallest release the validator accepts.
pub fn minimal_release(id: &str) -> Vec<u8> {
    format!(r#"{{"schema_version":1,"release_id":"{id}"}}"#).into_bytes()
}

/// `minimal_release(id)` followed by spaces up to exactly `len` bytes (still valid JSON).
pub fn padded_release(id: &str, len: usize) -> Vec<u8> {
    let mut body = minimal_release(id);
    assert!(body.len() <= len);
    body.resize(len, b' ');
    body
}

pub fn assert_no_store(reply: &Reply) {
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
}

pub fn assert_error(reply: &Reply, status: StatusCode, code: &str) {
    assert_eq!(reply.status, status, "{}", reply.json);
    assert_eq!(reply.json["code"], code, "{}", reply.json);
    assert_no_store(reply);
}
```

## 3. Tests

### File: `admin/tests/spec_003c_releases/access.rs`
```rust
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
    assert_eq!(after["active"], json!({"release_id": null, "generation": 0}));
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
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-o"), &app.admin(), None);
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
    for path in [format!("{RELEASES}/nope"), format!("{RELEASES}/nope/content")] {
        let reply = app.call(Method::GET, &path, &admin, None);
        assert_error(&reply, StatusCode::NOT_FOUND, "NOT_FOUND");
    }
    assert_eq!(app.list(), empty_list());
}
```

### File: `admin/tests/spec_003c_releases/surface.rs`
```rust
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
    let reply = app.upload(&app.admin(), "rel-big", "", padded_release("rel-big", CAP + 1));
    assert_error(&reply, StatusCode::PAYLOAD_TOO_LARGE, "PAYLOAD_TOO_LARGE");
    assert_eq!(app.list()["releases"], json!([]));
    let read = app.call(Method::GET, &format!("{RELEASES}/rel-big"), &app.admin(), None);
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
        (Method::POST, format!("{RELEASES}/rel-a/submit"), body(r#""revision":1,"#), admin.clone()),
        (Method::POST, format!("{RELEASES}/rel-a/reopen"), body(r#""revision":1,"#), admin.clone()),
        (Method::POST, format!("{RELEASES}/rel-a/confirmations"), body(r#""revision":1,"#), admin.clone()),
        (Method::POST, format!("{RELEASES}/rel-a/publish"), body(r#""revision":1,"#), app.owner()),
        (Method::POST, format!("{RELEASES}/rel-a/rollback"), body(""), app.owner()),
        (Method::POST, "/v1/admin/categories".to_string(), body(""), admin.clone()),
        (Method::PUT, "/v1/admin/cards/the-fool".to_string(), body(""), admin.clone()),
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
    assert!(methods.contains("PUT") && methods.contains("DELETE"), "{methods}");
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
    let content = app.call(Method::GET, &format!("{RELEASES}/rel-a/content"), &admin, None);
    assert_eq!(content.json["release_id"], "rel-a");
    assert_eq!(content.json["state"], "draft");
    assert_eq!(content.json["revision"], 1);
    assert_eq!(content.json["release"]["release_id"], "rel-a");
}

#[test]
fn upload_query_rules_are_validation_failed_and_change_nothing() {
    let app = app();
    let admin = app.admin();
    for query in ["?revision=1&source=rel-s", "?foo=1", "?revision=0", "?source=BAD"] {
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
```

## 4. Red

```bash
cd backend && cargo test -p backend-admin --test spec_003c_releases --locked 2>&1 | grep -E "^test |test result" | head -30
```

Expected: the binary compiles and tests FAIL, because no release route exists yet: requests reach the fallback, so `scenario_1_...` fails with `left: 404` / `right: 401`, `scenario_5_...` with `left: 404` (no 2 MiB route) or a 413 for the cap test `upload_of_exactly_2097152_bytes_is_accepted` (task 01 gives the cap, but the route is missing: 404). `preflight_on_release_routes_allows_put_and_delete` may already pass (the middleware answers preflights for any path); every other test fails.

## 5. Implementation

### File: `admin/src/knowledge/release_routes.rs` (new, full content)
```rust
//! `/v1/admin/knowledge/releases` (SPEC-003c, Shared Contract 3.2). Every handler takes the
//! role extractor first, so 401 and 403 come before path, query and body checks. Publish and
//! rollback require `owner`; the other eight operations accept `admin` and `owner`. Handlers
//! never set `Cache-Control`: the security middleware adds `no-store`. The upload body cap
//! (2 MiB) and the 64 KiB cap of the other routes run in that middleware before parsing.

use crate::error::AppError;
use crate::knowledge::dto::{
    parse_delete_query, parse_release_id, parse_upload_query, ActiveResponse, ConfirmInput,
    ConfirmOutput, PublishInput, ReleaseContentOutput, ReleaseListOutput, ReleaseReadOutput,
    ReleaseRefOutput, RevisionInput, RollbackInput,
};
use crate::master_data::extract::MasterJson;
use crate::master_data::routes::{respond, respond_no_content, write_ctx};
use crate::middleware::auth::{RequireAdmin, RequireOwner};
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};

const RELEASES: &str = "/v1/admin/knowledge/releases";

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route(RELEASES, get(list_releases))
        .route(
            "/v1/admin/knowledge/releases/{release_id}",
            get(read_release).put(upload_release).delete(delete_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/content",
            get(download_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/submit",
            post(submit_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/reopen",
            post(reopen_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/confirmations",
            post(confirm_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/publish",
            post(publish_release),
        )
        .route(
            "/v1/admin/knowledge/releases/{release_id}/rollback",
            post(rollback_release),
        )
}

async fn list_releases(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
) -> Response {
    let result = ports
        .knowledge
        .list_releases()
        .await
        .map(ReleaseListOutput::from)
        .map_err(AppError::from);
    respond(StatusCode::OK, result, &request_id)
}

async fn read_release(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let view = ports.knowledge.read_release(&id).await?;
        Ok::<_, AppError>(ReleaseReadOutput::from(view))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn download_release(
    RequireAdmin(_caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let content = ports.knowledge.read_content(&id).await?;
        ReleaseContentOutput::try_from(content)
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

/// 201 for a new draft at revision 1, 200 for a replaced draft. The raw body goes to the
/// store unchanged; the store validates the whole release before any write.
async fn upload_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    uri: Uri,
    body: Bytes,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let params = parse_upload_query(&uri)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let outcome = ports
            .knowledge
            .upload(
                &ctx,
                &id,
                body.to_vec(),
                params.expected_revision,
                params.source,
            )
            .await?;
        Ok::<_, AppError>(outcome)
    }
    .await;
    match result {
        Ok(outcome) => {
            let status = if outcome.created {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            };
            (status, Json(ReleaseRefOutput::from(outcome.release))).into_response()
        }
        Err(err) => err.into_response_with_request_id(&request_id.0),
    }
}

async fn delete_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    uri: Uri,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let revision = parse_delete_query(&uri)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        ports.knowledge.delete_draft(&ctx, &id, revision).await?;
        Ok::<_, AppError>(())
    }
    .await;
    respond_no_content(result, &request_id)
}

async fn submit_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<RevisionInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let release = ports.knowledge.submit(&ctx, &id, input.revision).await?;
        Ok::<_, AppError>(ReleaseRefOutput::from(release))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn reopen_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<RevisionInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let release = ports.knowledge.reopen(&ctx, &id, input.revision).await?;
        Ok::<_, AppError>(ReleaseRefOutput::from(release))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

/// Actor and time come from the verified token and the `Clock` port through `WriteCtx`,
/// never from the body (`ConfirmInput` denies unknown members).
async fn confirm_release(
    RequireAdmin(caller): RequireAdmin,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<ConfirmInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let selections = input.selections();
        let outcome = ports
            .knowledge
            .confirm(&ctx, &id, input.revision, selections, input.review_ref)
            .await?;
        Ok::<_, AppError>(ConfirmOutput::from(outcome))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn publish_release(
    RequireOwner(caller): RequireOwner,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<PublishInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let expected = input.active.to_active()?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let active = ports
            .knowledge
            .publish(&ctx, &id, input.revision, expected)
            .await?;
        Ok::<_, AppError>(ActiveResponse::from(active))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}

async fn rollback_release(
    RequireOwner(caller): RequireOwner,
    State(ports): State<AppPorts>,
    Extension(request_id): Extension<RequestId>,
    Path(raw_id): Path<String>,
    MasterJson(input): MasterJson<RollbackInput>,
) -> Response {
    let result = async {
        let id = parse_release_id(&raw_id)?;
        let expected = input.active.to_active()?;
        let ctx = write_ctx(&ports, &caller, &request_id);
        let active = ports.knowledge.rollback(&ctx, &id, expected).await?;
        Ok::<_, AppError>(ActiveResponse::from(active))
    }
    .await;
    respond(StatusCode::OK, result, &request_id)
}
```

The `?` on a `KnowledgeError` converts through task 01's `impl From<KnowledgeError> for AppError`. `RequireAdmin` admits `admin` and `owner` (`Role` order `User < Admin < Owner`, repo `middleware/auth.rs`).

### Knowledge module file
Insert directly after `pub mod reading_model;` and before `pub mod rules;` (sorted order, as rustfmt requires; p5 later adds `reading_routes` and `reading_sql` between `reading_model` and this line):

```rust
pub mod release_routes;
```

### `admin/src/lib.rs`
Replace

```rust
        .merge(crate::master_data::routes::routes())
```

with

```rust
        .merge(crate::master_data::routes::routes())
        .merge(crate::knowledge::release_routes::routes())
```

Leave every other line of `lib.rs` as p3 left it (p3 owns the module list; p5 adds its own merge line after this one).

## 6. Green + Standards Check

```bash
cd backend && cargo test -p backend-admin --test spec_003c_releases --locked 2>&1 | grep -E "^test |test result"
cargo test -p backend-admin --locked 2>&1 | grep -E "^test result|FAILED|panicked" | head -40
cargo fmt --all && cargo fmt --all --check
cargo clippy -p backend-admin --all-targets --locked -- -D warnings
cargo clippy -p backend-admin --target wasm32-unknown-unknown --locked -- -D warnings
make check
```

Expected: `spec_003c_releases` runs 14 tests (`access`: 5, `surface`: 9) and all pass; the full admin suite stays green (the SPEC-002b `surface.rs` route table lists contract v0.3.0 paths only and is not affected by new routes; plan p5 updates it with OpenAPI 0.4.0). Formatting, both clippy runs and `make check` are clean.

If a store-behavior assertion fails (for example `in_review` state after submit, or the list shape), the defect is in p3's memory adapter or in a port shape that differs from `00_OVERVIEW.md` R2: stop and report; do not change the test.
