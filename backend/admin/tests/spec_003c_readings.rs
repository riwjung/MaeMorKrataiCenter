//! SPEC-003c owner reading list and trace view over HTTP on `MemoryStore` (plan p5).
//! Scenario numbers follow SPEC-003c section 5 (Access 1-3, Reading list and trace 30-37).

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use backend_admin::adapters::memory::MemoryStore;
use backend_admin::adapters::memory_readings::MemoryReading;
use backend_admin::auth::jwt::{generate_es256_keypair, sign_es256_jwt, AccessClaims, Role};
use backend_admin::build_router;
use backend_admin::config::Environment;
use backend_admin::ports::{JwksKeyRecord, UserRecord};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::pin;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use tower::ServiceExt;

const NOW: u64 = 1_700_000_000;
const TTL: u64 = 30 * 24 * 60 * 60;
const BASELINE_READY: &str = r#"{"cards":[{"card_key":"fool","position":"past","display_name":"The Fool"},{"card_key":"magician","position":"present","display_name":"The Magician"},{"card_key":"star","position":"future","display_name":"The Star"}],"result":{"state":"ready","blocks":["one","two","three"]}}"#;
const BASELINE_NEEDS_OWNER: &str = r#"{"cards":[{"card_key":"fool","position":"past","display_name":"The Fool"},{"card_key":"magician","position":"present","display_name":"The Magician"},{"card_key":"star","position":"future","display_name":"The Star"}],"result":{"state":"needs_owner"}}"#;
const EXPANSION_READY: &str = r#"{"card":{"card_key":"moon","position":"expansion","display_name":"The Moon"},"result":{"state":"ready","blocks":["four"]},"advice_target":"future"}"#;
const EXPANSION_NEEDS_OWNER: &str = r#"{"card":{"card_key":"moon","position":"expansion","display_name":"The Moon"},"result":{"state":"needs_owner"},"advice_target":null}"#;
const TRACE: &str = r#"{"scores":[3,2,4],"row_keys":["base_rows/fool/work","base_rows/magician/work","base_rows/star/work"],"role":null,"weights":{"numerators":[1,1,1],"denominator":3},"verdict":{"total_numerator":9,"total_denominator":3,"rounded_hundredths":300,"level":3,"level_before_turn":null},"diagnostics":[]}"#;
const EXPANSION_TRACE: &str = r#"{"scores":[2],"row_keys":["base_rows/moon/work"],"role":"confirm","weights":{"numerators":[1,1,1,1],"denominator":4},"verdict":null,"diagnostics":[]}"#;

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

type Reply = (StatusCode, HeaderMap, Value);

struct App {
    store: Arc<MemoryStore>,
    router: Router,
    kid: String,
    pkcs8: Vec<u8>,
}

fn app() -> App {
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
    for (id, role) in [
        ("u-owner", Role::Owner),
        ("u-admin", Role::Admin),
        ("u-user", Role::User),
    ] {
        store.users.lock().unwrap().insert(
            id.to_string(),
            UserRecord {
                id: id.to_string(),
                email: format!("{id}@maemorkratai.test"),
                password_hash: "unused-in-scenario-tests".to_string(),
                role,
                is_active: true,
            },
        );
    }
    store.readings.set_now(NOW);
    let router = build_router(store.into_ports(Environment::Staging));
    App {
        store,
        router,
        kid: keypair.kid,
        pkcs8: keypair.pkcs8_private_der.to_vec(),
    }
}

impl App {
    fn token(&self, sub: &str, role: Role) -> String {
        sign_es256_jwt(
            &self.kid,
            &self.pkcs8,
            &AccessClaims {
                iss: "https://admin-api.maemorkratai.test".to_string(),
                aud: "maemorkratai-admin".to_string(),
                sub: sub.to_string(),
                role,
                jti: format!("jti-{sub}"),
                iat: NOW,
                // Valid past the reading TTL, for the tests that move the clock beyond it.
                exp: NOW + 2 * TTL,
                nbf: None,
            },
        )
        .unwrap()
    }

    fn owner(&self) -> String {
        self.token("u-owner", Role::Owner)
    }

    fn get(&self, path: &str, token: Option<&str>) -> Reply {
        let mut builder = Request::builder().method(Method::GET).uri(path);
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        block_on(async {
            let res = self
                .router
                .clone()
                .oneshot(builder.body(Body::empty()).unwrap())
                .await
                .unwrap();
            let status = res.status();
            let headers = res.headers().clone();
            let bytes = axum::body::to_bytes(res.into_body(), 4 << 20)
                .await
                .unwrap();
            (
                status,
                headers,
                serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            )
        })
    }

    /// Moves both the request clock and the memory list clock.
    fn set_now(&self, now: u64) {
        self.store.now_secs.store(now, Ordering::SeqCst);
        self.store.readings.set_now(now);
    }

    fn audit_count(&self) -> usize {
        self.store.audit_events.lock().unwrap().len()
    }

    fn add(&self, n: u64, baseline: &str, expansion: Option<&str>) -> String {
        let reading = reading(n, baseline, expansion);
        let id = reading.id.clone();
        self.store.readings.insert(reading);
        id
    }
}

fn reading_id(n: u64) -> String {
    let mut bytes = [0u8; 16];
    bytes[8..].copy_from_slice(&n.to_be_bytes());
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Reading `n` started `n` seconds after `NOW - 1000`, so a larger `n` is newer.
fn reading(n: u64, baseline: &str, expansion: Option<&str>) -> MemoryReading {
    MemoryReading {
        id: reading_id(n),
        release_id: "rel-a".parse().unwrap(),
        selection: serde_json::from_str(
            r#"{"category":"work","question_type":"outcome","relationship_status":null}"#,
        )
        .unwrap(),
        started_at: NOW - 1000 + n,
        baseline: serde_json::from_str(baseline).unwrap(),
        baseline_trace: serde_json::from_str(TRACE).unwrap(),
        expansion: expansion.map(|record| {
            (
                serde_json::from_str(record).unwrap(),
                serde_json::from_str(EXPANSION_TRACE).unwrap(),
            )
        }),
    }
}

fn assert_error(reply: &Reply, status: StatusCode, code: &str) {
    assert_eq!(reply.0, status, "{}", reply.2);
    assert_eq!(reply.2["code"], code);
    assert_eq!(reply.1[header::CACHE_CONTROL], "no-store");
}

fn paths(id: &str) -> [String; 2] {
    [
        "/v1/admin/readings".to_string(),
        format!("/v1/admin/readings/{id}"),
    ]
}

#[test]
fn scenario_1_reading_routes_need_a_token() {
    let app = app();
    let id = app.add(1, BASELINE_READY, None);
    for path in paths(&id) {
        assert_error(
            &app.get(&path, None),
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
        );
    }
}

#[test]
fn scenario_2_admin_gets_403_and_nothing_is_audited() {
    let app = app();
    let id = app.add(1, BASELINE_READY, None);
    let token = app.token("u-admin", Role::Admin);
    for path in paths(&id) {
        assert_error(
            &app.get(&path, Some(&token)),
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
        );
    }
    assert_eq!(app.audit_count(), 0);
}

#[test]
fn scenario_3_user_gets_403() {
    let app = app();
    let id = app.add(1, BASELINE_READY, None);
    let token = app.token("u-user", Role::User);
    for path in paths(&id) {
        assert_error(
            &app.get(&path, Some(&token)),
            StatusCode::FORBIDDEN,
            "FORBIDDEN",
        );
    }
}

#[test]
fn scenario_30_pages_of_50_50_20_newest_first() {
    let app = app();
    for n in 1..=120 {
        app.add(n, BASELINE_READY, None);
    }
    let owner = app.owner();
    let mut path = "/v1/admin/readings".to_string();
    let mut sizes = Vec::new();
    let mut cursors = Vec::new();
    let mut seen: Vec<u64> = Vec::new();
    loop {
        let (status, headers, body) = app.get(&path, Some(&owner));
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        let page = body["readings"].as_array().unwrap();
        sizes.push(page.len());
        seen.extend(
            page.iter()
                .map(|entry| entry["started_at"].as_u64().unwrap()),
        );
        let next = body.get("next_cursor").and_then(Value::as_str);
        cursors.push(next.is_some());
        match next {
            Some(cursor) => path = format!("/v1/admin/readings?cursor={cursor}"),
            None => break,
        }
    }
    assert_eq!(sizes, vec![50, 50, 20]);
    assert_eq!(cursors, vec![true, true, false]);
    let expected: Vec<u64> = (1..=120).rev().map(|n| NOW - 1000 + n).collect();
    assert_eq!(seen, expected);
}

#[test]
fn scenario_31_needs_owner_filter_returns_exactly_those_readings() {
    let app = app();
    for n in 1..=30 {
        app.add(n, BASELINE_READY, Some(EXPANSION_READY));
    }
    let first = app.add(31, BASELINE_NEEDS_OWNER, None);
    let second = app.add(32, BASELINE_READY, Some(EXPANSION_NEEDS_OWNER));
    let (status, _, body) = app.get("/v1/admin/readings?needs_owner=true", Some(&app.owner()));
    assert_eq!(status, StatusCode::OK, "{body}");
    let ids: Vec<&str> = body["readings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["reading_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![second.as_str(), first.as_str()]);
    assert!(body.get("next_cursor").is_none());
    let (_, _, all) = app.get("/v1/admin/readings?needs_owner=false", Some(&app.owner()));
    assert_eq!(all["readings"].as_array().unwrap().len(), 32);
}

#[test]
fn scenario_32_list_entry_holds_only_the_seven_fields() {
    let app = app();
    let id = app.add(1, BASELINE_NEEDS_OWNER, None);
    let (_, _, body) = app.get("/v1/admin/readings", Some(&app.owner()));
    assert_eq!(
        body["readings"][0],
        json!({
            "reading_id": id,
            "started_at": NOW - 999,
            "release_id": "rel-a",
            "category": "work",
            "question_type": "outcome",
            "fourth_card_drawn": false,
            "needs_owner": true,
        })
    );
}

#[test]
fn scenario_33_tampered_or_foreign_cursor_is_rejected() {
    let app = app();
    for n in 1..=51 {
        app.add(n, BASELINE_READY, None);
    }
    let owner = app.owner();
    let (_, _, body) = app.get("/v1/admin/readings", Some(&owner));
    let cursor = body["next_cursor"].as_str().unwrap().to_string();
    let flipped = format!(
        "{}{}",
        if cursor.starts_with('A') { "B" } else { "A" },
        &cursor[1..]
    );
    for path in [
        format!("/v1/admin/readings?cursor={flipped}"),
        format!("/v1/admin/readings?needs_owner=true&cursor={cursor}"),
        "/v1/admin/readings?cursor=not-a-cursor".to_string(),
    ] {
        assert_error(
            &app.get(&path, Some(&owner)),
            StatusCode::BAD_REQUEST,
            "VALIDATION_FAILED",
        );
    }
    let ok = app.get(&format!("/v1/admin/readings?cursor={cursor}"), Some(&owner));
    assert_eq!(ok.0, StatusCode::OK);
    assert_eq!(ok.2["readings"].as_array().unwrap().len(), 1);
}

#[test]
fn list_query_rejects_unknown_repeated_and_invalid_parameters() {
    let app = app();
    let owner = app.owner();
    for query in [
        "needs_owner=yes",
        "needs_owner=true&needs_owner=false",
        "cursor=",
        "page=2",
    ] {
        assert_error(
            &app.get(&format!("/v1/admin/readings?{query}"), Some(&owner)),
            StatusCode::BAD_REQUEST,
            "VALIDATION_FAILED",
        );
    }
}

#[test]
fn scenario_34_trace_returns_both_stages_and_one_audit_event() {
    let app = app();
    let id = app.add(1, BASELINE_READY, Some(EXPANSION_NEEDS_OWNER));
    let (status, headers, body) = app.get(&format!("/v1/admin/readings/{id}"), Some(&app.owner()));
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(body["reading_id"], id.as_str());
    assert_eq!(body["release_id"], "rel-a");
    assert_eq!(body["cards"].as_array().unwrap().len(), 4);
    let stages = body["stages"].as_array().unwrap();
    assert_eq!(stages.len(), 2);
    assert_eq!(stages[0]["stage"], 1);
    assert_eq!(
        stages[0]["trace"],
        serde_json::from_str::<Value>(TRACE).unwrap()
    );
    assert_eq!(
        stages[1]["trace"],
        serde_json::from_str::<Value>(EXPANSION_TRACE).unwrap()
    );
    assert_eq!(stages[1]["result"], json!({"state": "needs_owner"}));
    let audit = app.store.audit_events.lock().unwrap().clone();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].event_type, "knowledge.reading.trace_read");
    assert_eq!(audit[0].actor_user_id.as_deref(), Some("u-owner"));
    assert_eq!(audit[0].target_id.as_deref(), Some(id.as_str()));
    assert_eq!(
        audit[0].metadata_json,
        json!({ "reading_id": id }).to_string()
    );
    assert_eq!(audit[0].created_at, NOW);
}

#[test]
fn scenario_35_responses_hold_no_session_secret_or_question() {
    let app = app();
    let id = app.add(1, BASELINE_READY, Some(EXPANSION_READY));
    let owner = app.owner();
    let (_, _, list) = app.get("/v1/admin/readings", Some(&owner));
    let (_, _, trace) = app.get(&format!("/v1/admin/readings/{id}"), Some(&owner));
    for body in [list.to_string(), trace.to_string()] {
        for forbidden in ["intake", "verifier", "question\"", "bearer"] {
            assert!(!body.contains(forbidden), "{forbidden} in {body}");
        }
    }
}

#[test]
fn scenario_36_missing_expired_deleted_and_malformed_ids_are_the_same_404() {
    let app = app();
    let expired = app.add(1, BASELINE_READY, None);
    let deleted = app.add(2, BASELINE_READY, None);
    app.store.readings.remove(&deleted);
    app.set_now(NOW - 1000 + 1 + TTL);
    let owner = app.owner();
    let never = reading_id(99);
    let mut bodies = Vec::new();
    for id in [
        never.as_str(),
        expired.as_str(),
        deleted.as_str(),
        "not-an-id",
    ] {
        let reply = app.get(&format!("/v1/admin/readings/{id}"), Some(&owner));
        assert_error(&reply, StatusCode::NOT_FOUND, "NOT_FOUND");
        let mut body = reply.2;
        body.as_object_mut().unwrap().remove("request_id");
        bodies.push(body);
    }
    assert!(
        bodies.windows(2).all(|pair| pair[0] == pair[1]),
        "{bodies:?}"
    );
    assert_eq!(app.audit_count(), 0);
}

#[test]
fn scenario_37_listing_writes_no_audit_event() {
    let app = app();
    for n in 1..=3 {
        app.add(n, BASELINE_NEEDS_OWNER, None);
    }
    let owner = app.owner();
    assert_eq!(
        app.get("/v1/admin/readings", Some(&owner)).0,
        StatusCode::OK
    );
    assert_eq!(
        app.get("/v1/admin/readings?needs_owner=true", Some(&owner))
            .0,
        StatusCode::OK
    );
    assert_eq!(app.audit_count(), 0);
}

#[test]
fn expired_readings_are_not_listed() {
    let app = app();
    app.add(1, BASELINE_READY, None);
    let newer = app.add(500, BASELINE_READY, None);
    app.set_now(NOW - 1000 + 1 + TTL);
    let (_, _, body) = app.get("/v1/admin/readings", Some(&app.owner()));
    let ids: Vec<&str> = body["readings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["reading_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec![newer.as_str()]);
}

#[test]
fn trace_read_that_cannot_record_its_audit_returns_nothing() {
    let app = app();
    let id = app.add(1, BASELINE_READY, None);
    app.store.readings.set_audit_failure(true);
    let reply = app.get(&format!("/v1/admin/readings/{id}"), Some(&app.owner()));
    assert_error(
        &reply,
        StatusCode::SERVICE_UNAVAILABLE,
        "SERVICE_UNAVAILABLE",
    );
    assert!(reply.2.get("stages").is_none());
    assert_eq!(app.audit_count(), 0);
}

#[test]
fn quota_is_private_owner_only_and_read_only() {
    let app = app();
    let path = "/v1/admin/ai-quota";
    assert_error(
        &app.get(path, None),
        StatusCode::UNAUTHORIZED,
        "UNAUTHORIZED",
    );
    assert_error(
        &app.get(path, Some(&app.token("u-admin", Role::Admin))),
        StatusCode::FORBIDDEN,
        "FORBIDDEN",
    );
    let (status, headers, body) = app.get(path, Some(&app.owner()));
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(body["limit"], 8000);
    assert_eq!(body["remaining"], 8000);
    assert_eq!(body["calls_available"], 0);
    assert!(body["policy"].is_null());
    assert_eq!(body["summary"]["limit"], 1500);
    assert_eq!(body["summary"]["per_call"], 120);
    assert_eq!(body["summary"]["remaining"], 1500);
    assert_eq!(body["summary"]["calls_available"], 0);
    assert_eq!(app.audit_count(), 0);
}
