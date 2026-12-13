---
model: sonnet
effort: medium
reason: "Two routes, an in-memory adapter and 14 host tests with complete code; compiled and passed in a scratch copy."
---

# Task 04: Owner reading routes and memory adapter

- **Executor / Coder Rule**:
  1. ALWAYS read [00_OVERVIEW.md](./00_OVERVIEW.md) first before starting execution.
  2. Execute ONLY this single task. When done and verified, terminate so a fresh Executor / Coder agent handles the next task.
  3. Apply exact code below without assumption or improvisation. Order: harness, tests, red, implementation, green, standards check.

Needs Tasks 02 and 03, p3 task 06 (`MemoryStore.readings`, `AppPorts.readings`, `readings_stub.rs`) and p4 task 01 (`knowledge::release_routes` merged in `build_router`). If p4 has not landed its merge line yet, add the p5 merge line directly after the master-data merge and say so in the run report.

Routes (Shared Contract 3.3 and 3.4):

| Method and path | Guard | Success | Errors |
|---|---|---|---|
| `GET /v1/admin/readings?needs_owner=true&cursor=…` | `RequireOwner` | `200 {"readings":[…≤50], "next_cursor"?: string}` | `400 VALIDATION_FAILED` (bad query or cursor), `401`, `403`, `503` |
| `GET /v1/admin/readings/{reading_id}` | `RequireOwner` | `200 ReadingTrace` | `404 NOT_FOUND` "Reading not found." (missing, expired, deleted or malformed ID), `401`, `403`, `503` (audit not written, nothing returned) |

The query is parsed by hand from `RawQuery`: only `needs_owner` (`true` or `false`) and `cursor`, each at most once; anything else is `400`. A malformed path ID never reaches the store. The list writes no audit event; the trace read writes exactly one `knowledge.reading.trace_read` event in the same batch that reads the rows (Task 02).

`MemoryReadings` is the host-test twin of `D1Readings`: it shares `MemoryStore.audit_events`, filters on the stored baseline or expansion state, pages with the same cursor rule, and fails the trace read with `503` and no audit when `set_audit_failure(true)`. Its list clock is its own `now_secs` (set by tests), because the port's `list_readings` has no clock parameter (p3 signature); the trace uses `ctx.now_secs`.

## 1. Action Items
- [ ] Create `admin/tests/spec_003c_readings.rs`; run red.
- [ ] Create `admin/src/adapters/memory_readings.rs`; in `admin/src/adapters/mod.rs` replace `pub mod readings_stub;` with `pub mod memory_readings;`; delete `admin/src/adapters/readings_stub.rs`.
- [ ] Edit `admin/src/adapters/memory.rs`.
- [ ] Create `admin/src/knowledge/reading_routes.rs`; add `pub mod reading_routes;` to `admin/src/knowledge/mod.rs` after `pub mod reading_model;`.
- [ ] Add the merge line to `build_router` in `admin/src/lib.rs`.
- [ ] Green and standards.

## 2. Harness

The test file carries its own harness (`app()`, `block_on`, token signing, `reading(n, …)` builder), the same pattern as `admin/tests/spec_002b/common.rs`. Reading IDs are `format!("{n:0>21}A")`, valid 22-character URL-safe base64.

## 3. Tests

### File: `admin/tests/spec_003c_readings.rs` (new)
```rust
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
```

## 4. Red
```bash
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked -p backend-admin --test spec_003c_readings
```
Expected: FAIL to compile, `error[E0432]: unresolved import `backend_admin::adapters::memory_readings``, then `no method named `set_now` found for struct `Arc<EmptyReadings>``.

## 5. Implementation

### File: `admin/src/adapters/memory_readings.rs` (new)
```rust
//! In-memory adapter of the owner reading port for host tests (SPEC-003c p5). It applies the
//! same expiry, order, filter and page rules as the D1 statements, and records the trace-read
//! audit row in the audit list shared with `MemoryStore`. Its list clock is its own
//! (`set_now`, starting at 0, so nothing expires until a test sets it); the trace uses the
//! request time in `WriteCtx`, like the D1 adapter.

use crate::error::AppError;
use crate::knowledge::reading_model::{
    Cursor, ReadingFilter, ReadingId, ReadingPage, ReadingSummary, ReadingTrace, READING_PAGE_SIZE,
};
use crate::knowledge::reading_sql::{
    build_trace, page_from, trace_audit_event, READING_NOT_FOUND, READING_TTL_SECS,
};
use crate::knowledge::store::ReadingAdminStore;
use crate::master_data::write::{new_audit_id, WriteCtx};
use crate::ports::AuditEventInput;
use async_trait::async_trait;
use backend_engine_a::knowledge::ReleaseId;
use backend_engine_a::reading_records::{
    BaselineRecord, ExpansionRecord, Selection, StageText, TraceRecord,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// One saved reading as the client Worker stores it, without intake ID or verifier.
#[derive(Debug, Clone)]
pub struct MemoryReading {
    pub id: ReadingId,
    pub release_id: ReleaseId,
    pub selection: Selection,
    pub started_at: u64,
    pub baseline: BaselineRecord,
    pub baseline_trace: TraceRecord,
    pub expansion: Option<(ExpansionRecord, TraceRecord)>,
}

impl MemoryReading {
    fn expires_at(&self) -> u64 {
        self.started_at.saturating_add(READING_TTL_SECS)
    }

    fn needs_owner(&self) -> bool {
        self.baseline.result == StageText::NeedsOwner
            || self
                .expansion
                .as_ref()
                .is_some_and(|(record, _)| record.result == StageText::NeedsOwner)
    }

    fn summary(&self) -> ReadingSummary {
        ReadingSummary {
            reading_id: self.id.clone(),
            started_at: self.started_at,
            release_id: self.release_id.clone(),
            category: self.selection.category,
            question_type: self.selection.question_type,
            fourth_card_drawn: self.expansion.is_some(),
            needs_owner: self.needs_owner(),
        }
    }
}

#[derive(Default)]
pub struct MemoryReadings {
    readings: Mutex<Vec<MemoryReading>>,
    audit: Arc<Mutex<Vec<AuditEventInput>>>,
    fail_audit: AtomicBool,
    now_secs: AtomicU64,
}

impl MemoryReadings {
    pub fn with_audit(audit: Arc<Mutex<Vec<AuditEventInput>>>) -> Self {
        Self {
            audit,
            ..Self::default()
        }
    }

    pub fn insert(&self, reading: MemoryReading) {
        let mut readings = self.readings.lock().unwrap_or_else(|e| e.into_inner());
        readings.retain(|stored| stored.id != reading.id);
        readings.push(reading);
    }

    /// Customer deletion: the reading and its trace are gone, no tombstone is kept.
    pub fn remove(&self, id: &str) {
        self.readings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|stored| stored.id != id);
    }

    /// The list clock (seconds).
    pub fn set_now(&self, now_secs: u64) {
        self.now_secs.store(now_secs, Ordering::SeqCst);
    }

    /// Makes every later trace read fail before its audit row is stored (503, no audit row).
    pub fn set_audit_failure(&self, fail: bool) {
        self.fail_audit.store(fail, Ordering::SeqCst);
    }
}

#[async_trait]
impl ReadingAdminStore for MemoryReadings {
    async fn list_readings(
        &self,
        filter: ReadingFilter,
        cursor: Option<Cursor>,
    ) -> Result<ReadingPage, AppError> {
        let now = self.now_secs.load(Ordering::SeqCst);
        let readings = self.readings.lock().unwrap_or_else(|e| e.into_inner());
        let mut matching: Vec<&MemoryReading> = readings
            .iter()
            .filter(|reading| reading.expires_at() > now)
            .filter(|reading| !filter.needs_owner_only || reading.needs_owner())
            .filter(|reading| {
                cursor.as_ref().is_none_or(|cursor| {
                    (reading.started_at, reading.id.as_str())
                        < (cursor.started_at, cursor.reading_id.as_str())
                })
            })
            .collect();
        matching.sort_by(|a, b| (b.started_at, b.id.as_str()).cmp(&(a.started_at, a.id.as_str())));
        Ok(page_from(
            matching
                .into_iter()
                .take(READING_PAGE_SIZE + 1)
                .map(MemoryReading::summary)
                .collect(),
        ))
    }

    async fn open_reading_trace(
        &self,
        ctx: &WriteCtx,
        id: &ReadingId,
    ) -> Result<ReadingTrace, AppError> {
        let reading = self
            .readings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|reading| &reading.id == id && reading.expires_at() > ctx.now_secs)
            .cloned()
            .ok_or_else(|| AppError::not_found(READING_NOT_FOUND))?;
        if self.fail_audit.load(Ordering::SeqCst) {
            return Err(AppError::service_unavailable("forced audit failure"));
        }
        self.audit
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(trace_audit_event(ctx, id, &new_audit_id()));
        Ok(build_trace(
            reading.id,
            reading.release_id,
            reading.selection,
            reading.baseline,
            reading.baseline_trace,
            reading.expansion,
        ))
    }
}
```

### Edit: `admin/src/adapters/mod.rs`

Replace the line `pub mod readings_stub;` with `pub mod memory_readings;`. Then delete `admin/src/adapters/readings_stub.rs` (Task 02 already removed its use in `worker_env.rs`):
```bash
cd backend && rm -f admin/src/adapters/readings_stub.rs
```

### Edit: `admin/src/adapters/memory.rs`

1. Replace `use crate::adapters::readings_stub::EmptyReadings;` with:
```rust
use crate::adapters::memory_readings::MemoryReadings;
```
2. In `pub struct MemoryStore`, replace `    pub readings: Arc<EmptyReadings>,` with:
```rust
    /// Owner reading port (SPEC-003c p5); shares `audit_events`.
    pub readings: Arc<MemoryReadings>,
```
3. In `MemoryStore::new`, directly after the line `            knowledge: Arc::new(MemoryKnowledge::new(Arc::clone(&audit_events))),` add:
```rust
            readings: Arc::new(MemoryReadings::with_audit(Arc::clone(&audit_events))),
```
`into_ports` already has `readings: self.readings.clone(),` (p3) and needs no change: `Arc<MemoryReadings>` coerces to `Arc<dyn ReadingAdminStore>`.

### File: `admin/src/knowledge/reading_routes.rs` (new)
```rust
//! Owner routes over saved customer readings (SPEC-003c p5): the recent-readings list and the
//! single-reading trace view. Both take `RequireOwner` first, so 401 and 403 come before query
//! parsing and the store. The security middleware adds `Cache-Control: no-store`.

use crate::error::AppError;
use crate::knowledge::cursor::{decode_cursor, encode_cursor};
use crate::knowledge::reading_model::{valid_reading_id, ReadingFilter, ReadingSummary};
use crate::knowledge::reading_sql::READING_NOT_FOUND;
use crate::master_data::routes::{respond, write_ctx};
use crate::middleware::auth::RequireOwner;
use crate::middleware::security::RequestId;
use crate::ports::AppPorts;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use serde::Serialize;

pub fn routes() -> Router<AppPorts> {
    Router::new()
        .route("/v1/admin/readings", get(list_readings))
        .route("/v1/admin/readings/{id}", get(open_reading))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListQuery {
    pub filter: ReadingFilter,
    pub cursor: Option<String>,
}

/// Parses `needs_owner=true|false` and `cursor=<token>`, each at most once. Any other name,
/// a repeated name, an empty cursor or another `needs_owner` value is `400 VALIDATION_FAILED`.
pub fn parse_list_query(raw: Option<&str>) -> Result<ListQuery, AppError> {
    let mut needs_owner = None;
    let mut cursor = None;
    for pair in raw.unwrap_or("").split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        match name {
            "needs_owner" if needs_owner.is_none() => {
                needs_owner = Some(match value {
                    "true" => true,
                    "false" => false,
                    _ => {
                        return Err(AppError::validation_failed(
                            "Query parameter needs_owner must be true or false.",
                        ))
                    }
                });
            }
            "cursor" if cursor.is_none() && !value.is_empty() => {
                cursor = Some(value.to_string());
            }
            _ => {
                return Err(AppError::validation_failed(
                    "Query parameters allowed: needs_owner and cursor, each once.",
                ))
            }
        }
    }
    Ok(ListQuery {
        filter: ReadingFilter {
            needs_owner_only: needs_owner.unwrap_or(false),
        },
        cursor,
    })
}

#[derive(Debug, Serialize)]
pub struct ReadingListBody {
    pub readings: Vec<ReadingSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

async fn list_body(ports: &AppPorts, raw: Option<&str>) -> Result<ReadingListBody, AppError> {
    let query = parse_list_query(raw)?;
    let secret = ports.secrets.key_encryption_key()?;
    let cursor = query
        .cursor
        .as_deref()
        .map(|token| decode_cursor(&secret, query.filter, token))
        .transpose()?;
    let page = ports.readings.list_readings(query.filter, cursor).await?;
    let next_cursor = page
        .next
        .as_ref()
        .map(|next| encode_cursor(&secret, query.filter, next))
        .transpose()?;
    Ok(ReadingListBody {
        readings: page.readings,
        next_cursor,
    })
}

async fn list_readings(
    RequireOwner(_caller): RequireOwner,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    RawQuery(raw): RawQuery,
) -> Response {
    respond(
        StatusCode::OK,
        list_body(&ports, raw.as_deref()).await,
        &req_id,
    )
}

async fn open_reading(
    RequireOwner(caller): RequireOwner,
    State(ports): State<AppPorts>,
    Extension(req_id): Extension<RequestId>,
    Path(id): Path<String>,
) -> Response {
    if !valid_reading_id(&id) {
        return AppError::not_found(READING_NOT_FOUND).into_response_with_request_id(&req_id.0);
    }
    let ctx = write_ctx(&ports, &caller, &req_id);
    respond(
        StatusCode::OK,
        ports.readings.open_reading_trace(&ctx, &id).await,
        &req_id,
    )
}
```

### Edit: `admin/src/knowledge/mod.rs`

Add `pub mod reading_routes;` directly after `pub mod reading_model;`.

### Edit: `admin/src/lib.rs`

In `build_router`, directly after p4's line `.merge(crate::knowledge::release_routes::routes())`, add:
```rust
        .merge(crate::knowledge::reading_routes::routes())
```

## 6. Green + Standards Check
```bash
cd backend
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=4 PATH="$HOME/.cargo/bin:$PATH"
cargo test --locked -p backend-admin --test spec_003c_readings
cargo test --locked -p backend-admin
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --exclude create-user --exclude seed-build --exclude d1-local --exclude knowledge-local --target wasm32-unknown-unknown --locked -- -D warnings
test ! -e admin/src/adapters/readings_stub.rs && ! grep -rn "EmptyReadings\|readings_stub" admin/src admin/tests
```
Expected: 14 `spec_003c_readings` tests pass; the full admin suite stays green, including p3's `memory_ports_share_one_audit_list_and_start_empty` (an empty `MemoryReadings` lists nothing and gives `404` for `"x"`); fmt, both clippy runs and the last grep are clean.
