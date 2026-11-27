---
model: sonnet
effort: medium
reason: "Complete host test binary (helpers and scenario tests) for behavior delivered by tasks 02 to 06; red is shown by reverting one line."
---

# Task 07: SPEC-002b host scenario binary: helpers and scenarios 8, 9, 10, 13, B1 and read round trips

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.
  4. A compile, clippy or rustfmt error in the supplied code is a plan defect: stop and report it. Never add `#[allow]`, never improvise a fix.

Lean environment for every command (from `backend/`):
```bash
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
```

## 1. Action Items
- [ ] Create `admin/tests/spec_002b/main.rs`, `common.rs`, `foundation.rs`, and the doc-only `taxonomy.rs`, `cards.rs`, `daily.rs`
- [ ] Red (revert one line, see section 4), restore, green, standards check

Every helper in `common.rs` is used by `foundation.rs`, so the binary needs no `dead_code` allowance (one binary, code-standards section 3). p2, p3 and p4 append tests to their own module file and call these helpers.

## 2. Harness

### File: `admin/tests/spec_002b/main.rs`
```rust
//! SPEC-002b scenario tests on the memory adapters through `build_router`. One binary;
//! each plan owns one module (p1 `foundation`, p2 `taxonomy`, p3 `cards`, p4 `daily`).

mod cards;
mod common;
mod daily;
mod foundation;
mod taxonomy;
```

### Files: `admin/tests/spec_002b/taxonomy.rs`, `cards.rs`, `daily.rs`
One line each:
- `taxonomy.rs`: `//! Scenarios 15, 16, 18, 21, 22 (SPEC-002b-p2).`
- `cards.rs`: `//! Scenarios 7, 11, 12, 14 (art, situation, meanings), 17, 19, 20, 23, 25, 29 (SPEC-002b-p3).`
- `daily.rs`: `//! Scenarios 14 (daily entry), 24, 26 (SPEC-002b-p4).`

### File: `admin/tests/spec_002b/common.rs`
```rust
//! Helpers of the SPEC-002b scenario binary: a router on `MemoryStore` with a real ES256
//! signing key, tokens minted directly (no PBKDF2 login), one-call requests, and snapshots
//! of the master data and the audit list for "D1 unchanged" assertions.

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use backend_admin::adapters::memory::MemoryStore;
use backend_admin::adapters::memory_master_data::MasterState;
use backend_admin::auth::jwt::{generate_es256_keypair, sign_es256_jwt, AccessClaims, Role};
use backend_admin::build_router;
use backend_admin::config::Environment;
use backend_admin::ports::{JwksKeyRecord, UserRecord};
use serde_json::Value;
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
use tower::ServiceExt;

pub const ORIGIN: &str = "https://admin.maemorkratai.test";
const ISSUER: &str = "https://admin-api.maemorkratai.test";
const AUDIENCE: &str = "maemorkratai-admin";
/// `MemoryStore` clock: 2023-11-14T22:13:20Z.
const NOW: u64 = 1_700_000_000;

/// Every master-data write of contract v0.3.0 (25 operations), with a path key that exists
/// in the memory fixture.
pub const WRITE_OPERATIONS: [(Method, &str); 25] = [
    (Method::POST, "/v1/admin/cards"),
    (Method::PUT, "/v1/admin/cards/the-fool"),
    (Method::DELETE, "/v1/admin/cards/the-fool"),
    (Method::POST, "/v1/admin/daily-cards"),
    (Method::PUT, "/v1/admin/daily-cards/the-fool"),
    (Method::DELETE, "/v1/admin/daily-cards/the-fool"),
    (Method::PUT, "/v1/admin/daily-metadata"),
    (Method::POST, "/v1/admin/card-art"),
    (Method::PUT, "/v1/admin/card-art/the-fool"),
    (Method::DELETE, "/v1/admin/card-art/the-fool"),
    (Method::POST, "/v1/admin/categories"),
    (Method::PUT, "/v1/admin/categories/work"),
    (Method::DELETE, "/v1/admin/categories/work"),
    (Method::POST, "/v1/admin/situations"),
    (Method::PUT, "/v1/admin/situations/current_job"),
    (Method::DELETE, "/v1/admin/situations/current_job"),
    (Method::POST, "/v1/admin/suggestions"),
    (Method::PUT, "/v1/admin/suggestions/work-1"),
    (Method::DELETE, "/v1/admin/suggestions/work-1"),
    (Method::POST, "/v1/admin/positions"),
    (Method::PUT, "/v1/admin/positions/past"),
    (Method::DELETE, "/v1/admin/positions/past"),
    (Method::POST, "/v1/admin/love-statuses"),
    (Method::PUT, "/v1/admin/love-statuses/single"),
    (Method::DELETE, "/v1/admin/love-statuses/single"),
];

pub fn block_on<F: Future>(fut: F) -> F::Output {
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

pub struct TestApp {
    pub store: Arc<MemoryStore>,
    pub router: Router,
    kid: String,
    pkcs8: Vec<u8>,
}

fn user(id: &str, role: Role, is_active: bool) -> UserRecord {
    UserRecord {
        id: id.to_string(),
        email: format!("{id}@maemorkratai.test"),
        password_hash: "unused-in-scenario-tests".to_string(),
        role,
        is_active,
    }
}

/// A router on a fresh `MemoryStore` (master data: `memory_master_data::fixture`) with an
/// active ES256 key and the users `u-admin` (admin), `u-user` (user) and `u-inactive`
/// (inactive admin).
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
            user("u-admin", Role::Admin, true),
            user("u-user", Role::User, true),
            user("u-inactive", Role::Admin, false),
        ] {
            users.insert(record.id.clone(), record);
        }
    }
    let router = build_router(store.into_ports(Environment::Staging));
    TestApp {
        store,
        router,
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

    pub fn admin_token(&self) -> String {
        self.token("u-admin", Role::Admin)
    }

    pub fn user_token(&self) -> String {
        self.token("u-user", Role::User)
    }

    pub fn inactive_admin_token(&self) -> String {
        self.token("u-inactive", Role::Admin)
    }

    /// One request; `body` is sent as `application/json`. Returns status, headers and the
    /// JSON body (`Value::Null` for an empty or non-JSON body).
    pub fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<String>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut builder = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        let body = match body {
            Some(json) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(json)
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
            let bytes = axum::body::to_bytes(res.into_body(), 4 << 20).await.unwrap();
            let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            (status, headers, json)
        })
    }

    pub fn master_snapshot(&self) -> MasterState {
        self.store.master_data.snapshot()
    }

    /// `event_type` of every audit row, SPEC-001 and SPEC-002b alike, in insertion order.
    pub fn audit_types(&self) -> Vec<String> {
        self.store
            .audit_events
            .lock()
            .unwrap()
            .iter()
            .map(|event| event.event_type.clone())
            .collect()
    }
}

pub fn assert_no_store(headers: &HeaderMap) {
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
}
```

## 3. Tests

### File: `admin/tests/spec_002b/foundation.rs`
```rust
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
        serde_json::json!(["content.love_by_status.crush", "content.love_by_status.complicated"])
    );

    let (_, _, body) = app.send(Method::GET, "/v1/admin/card-art", Some(&token), None);
    let art: Vec<CardArtWrite> = serde_json::from_value(body.clone()).unwrap();
    assert_eq!(art.len(), 1);
    assert_eq!(body[0]["renderedWidth"], 600);

    let (_, _, body) = app.send(Method::GET, "/v1/admin/reading-config", Some(&token), None);
    let config: AdminReadingConfig = serde_json::from_value(body.clone()).unwrap();
    assert!(config
        .situations
        .iter()
        .any(|s| s.key == "side_project" && s.category.is_none()));
    assert!(config.suggestions.iter().any(|s| s.id == "loose-1"));
    assert!(config.situations.iter().all(|s| s.category.as_deref() != Some("love")));
    assert!(app.audit_types().is_empty());
}

/// The three bad callers of scenarios 8, 9 and 10: no token (401), a `user` role (403) and an
/// inactive admin (403).
fn bad_caller(app: &TestApp, index: usize) -> (Option<String>, StatusCode, &'static str) {
    match index {
        0 => (None, StatusCode::UNAUTHORIZED, "UNAUTHORIZED"),
        1 => (Some(app.user_token()), StatusCode::FORBIDDEN, "FORBIDDEN"),
        _ => (Some(app.inactive_admin_token()), StatusCode::FORBIDDEN, "FORBIDDEN"),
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
        let (got, headers, body) =
            app.send(method.clone(), path, token.as_deref(), Some("{}".to_string()));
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
    let (status, headers, json) = app.send(Method::POST, "/v1/admin/cards", Some(&token), Some(body));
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
```

## 4. Red
The behavior exists after tasks 02 to 06, so prove the tests can fail: in `admin/src/lib.rs` comment out the line `.merge(crate::master_data::routes::routes())`, then:
```bash
cargo test -p backend-admin --test spec_002b
```
Expected: `test result: FAILED. 2 passed; 6 failed; 3 ignored`. Failing: `admin_gets_return_write_shapes_with_no_store`, `scenario_8_reads_without_a_token_are_401`, `scenario_9_reads_with_a_user_token_are_403`, `scenario_10_reads_with_an_inactive_admin_are_403`, `scenario_b1_wrong_method_is_405_and_unknown_path_is_404` (each sees 404 instead of 200/401/405), `unavailable_store_is_503_with_no_store`. Passing: `scenario_13_oversized_write_is_413_and_changes_nothing` and `preflight_on_master_data_paths_allows_put_and_delete` (both answered by the middleware before routing). Restore the line.

## 5. Implementation
None beyond the files above (tasks 02 to 06 implemented the behavior).

## 6. Green + standards check
```bash
cargo test -p backend-admin --test spec_002b
cargo test -p backend-admin
cargo fmt --all && cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```
Expected: `test result: ok. 8 passed; 0 failed; 3 ignored` for `spec_002b`; all other admin tests pass; fmt and clippy clean. Running the three ignored tests now (`-- --ignored`) fails with 404/405 because the write routes do not exist yet; p5 removes the `#[ignore]`.
