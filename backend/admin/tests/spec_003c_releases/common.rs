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
