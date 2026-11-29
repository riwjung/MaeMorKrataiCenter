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
        self.token_until(sub, role, NOW + 900)
    }

    fn token_until(&self, sub: &str, role: Role, exp: u64) -> String {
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
                exp,
                nbf: None,
            },
        )
        .unwrap()
    }

    pub fn admin_token(&self) -> String {
        self.token("u-admin", Role::Admin)
    }

    /// An admin token that stays valid until `exp` (seconds), for tests that move the
    /// `MemoryStore` clock far past `NOW`.
    pub fn admin_token_until(&self, exp: u64) -> String {
        self.token_until("u-admin", Role::Admin, exp)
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
            let bytes = axum::body::to_bytes(res.into_body(), 4 << 20)
                .await
                .unwrap();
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
